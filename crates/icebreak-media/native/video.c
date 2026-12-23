/* Video files: demuxed by FFmpeg's libavformat; pictures decoded by
 * libavcodec (H264), the separate HEVC shim, libvpx (VP8, VP9) or dav1d
 * (AV1), or handed to the caller as packets to decode on the GPU
 * (video_packets.c), and scaled and converted to RGBA by libyuv
 * (video_picture.c); sound decoded by libavcodec (AAC, Opus, MP3, Vorbis,
 * FLAC, PCM; video_sound.c). The caller supplies the file through two
 * functions, so it can arrive while it plays. Pictures show in 4:2:0, 4:2:2
 * or 4:4:4 at 8 or 10 bits, or in 4:2:0 at 12, as far as libyuv goes. */
#include <stddef.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "dav1d/dav1d.h"
#include "libavcodec/avcodec.h"
#include "libavformat/avformat.h"
#include "libavutil/intreadwrite.h"
#include "libavutil/pixdesc.h"
#include "vpx/vp8dx.h"
#include "vpx/vpx_decoder.h"

#include "video_internal.h"

static int read_packet(void *opaque, uint8_t *buffer, int size) {
  struct icebreak_video *video = opaque;
  int got = video->read(video->source, buffer, size);
  if (got == 0) return AVERROR_EOF;
  return got < 0 ? AVERROR_EXIT : got;
}

static int64_t seek(void *opaque, int64_t offset, int whence) {
  struct icebreak_video *video = opaque;
  return video->seek(video->source, offset, whence & ~AVSEEK_FORCE);
}

void icebreak_video_drop_held(struct icebreak_video *video) {
  for (int index = 0; index < video->held_count; index++) {
    av_packet_free(&video->held[(video->held_first + index) % HELD_PACKETS]);
  }
  video->held_first = 0;
  video->held_count = 0;
  video->held_bytes = 0;
}

void icebreak_video_close_decoder(struct icebreak_video *video) {
  avcodec_free_context(&video->context);
  av_frame_free(&video->frame);
#ifdef ICEBREAK_FILE_HEVC
  icebreak_file_hevc_free(video->hevc);
  video->hevc = NULL;
#endif
  if (video->vpx_ready) vpx_codec_destroy(&video->vpx);
  if (video->vpx_alpha_ready) vpx_codec_destroy(&video->vpx_alpha);
  video->vpx_ready = video->vpx_alpha_ready = 0;
  video->vpx_iter = NULL;
  if (video->dav1d) {
    if (video->dav1d_holds) dav1d_picture_unref(&video->dav1d_picture);
    dav1d_data_unref(&video->dav1d_pending);
    dav1d_close(&video->dav1d);
    video->dav1d_holds = 0;
  }
  video->planes = (struct planes){0};
  icebreak_video_free_picture_buffers(video);
}

void icebreak_video_free(struct icebreak_video *video) {
  if (!video) return;
  icebreak_video_drop_held(video);
  avformat_close_input(&video->format);
  if (video->io) av_freep(&video->io->buffer);
  avio_context_free(&video->io);
  av_packet_free(&video->packet);
  av_packet_free(&video->keyframe);
  icebreak_video_close_decoder(video);
  avcodec_free_context(&video->sound_context);
  av_frame_free(&video->sound_frame);
  free(video->samples);
  free(video);
}

int icebreak_video_open_decoder(struct icebreak_video *video, const AVCodecParameters *parameters,
                                unsigned threads) {
  switch (parameters->codec_id) {
#ifdef ICEBREAK_FILE_HEVC
    case AV_CODEC_ID_HEVC:
      video->decoder = DECODER_HEVC;
      video->hevc = icebreak_file_hevc_new(threads, parameters->extradata, parameters->extradata_size);
      return video->hevc ? 0 : FAILED;
#endif
    case AV_CODEC_ID_H264: {
      const AVCodec *codec = avcodec_find_decoder(parameters->codec_id);
      video->decoder = DECODER_AVCODEC;
      video->context = codec ? avcodec_alloc_context3(codec) : NULL;
      video->frame = av_frame_alloc();
      if (!video->context || !video->frame) return FAILED;
      if (avcodec_parameters_to_context(video->context, parameters) < 0) return FAILED;
      video->context->thread_count = (int)threads;
      video->context->max_pixels = (int64_t)MAX_SIDE * MAX_SIDE;
      return avcodec_open2(video->context, codec, NULL) < 0 ? FAILED : 0;
    }
    case AV_CODEC_ID_VP8:
    case AV_CODEC_ID_VP9: {
      vpx_codec_dec_cfg_t config = {.threads = threads};
      vpx_codec_iface_t *codec =
          parameters->codec_id == AV_CODEC_ID_VP8 ? vpx_codec_vp8_dx() : vpx_codec_vp9_dx();
      video->decoder = DECODER_VPX;
      video->vpx_codec = codec;
      if (vpx_codec_dec_init(&video->vpx, codec, &config, 0)) return FAILED;
      video->vpx_ready = 1;
      return 0;
    }
    case AV_CODEC_ID_AV1: {
      Dav1dSettings settings;
      dav1d_default_settings(&settings);
      settings.n_threads = (int)threads;
      settings.frame_size_limit = (unsigned)MAX_SIDE * MAX_SIDE;
      video->decoder = DECODER_DAV1D;
      return dav1d_open(&video->dav1d, &settings) < 0 ? FAILED : 0;
    }
    default:
      return UNSUPPORTED;
  }
}

/* What icebreak_video_open's `sound` asks for: the video alone, its sound
 * too, or only the sound of a file that may have no pictures, such as an MP3
 * or an Ogg file. With MAY_PACKET, the caller can take packets, so a video in
 * a codec nothing here decodes opens too. */
enum { PICTURES_ONLY = 0, WITH_SOUND = 1, SOUND_ONLY = 2, MAY_PACKET = 4 };

/* Opens the first video in the file `source`, or returns NULL. With
 * `sound`, its sound comes too, or with SOUND_ONLY, only its sound, which
 * icebreak_video_next gives without pictures. What it is goes in `info`. */
struct icebreak_video *icebreak_video_open(void *source, icebreak_read read, icebreak_seek seek_to,
                                   unsigned threads, int sound, struct icebreak_video_info *info) {
  /* FFmpeg writes to the standard error; Icebreak reports what fails itself. */
  av_log_set_level(AV_LOG_QUIET);
  struct icebreak_video *video = calloc(1, sizeof *video);
  if (!video) return NULL;
  video->source = source;
  video->read = read;
  video->seek = seek_to;
  video->sound_stream = -1;
  video->threads = threads;
  const int may_packet = sound & MAY_PACKET;
  sound &= ~MAY_PACKET;
  const int buffer_size = 1 << 16;
  unsigned char *buffer = av_malloc(buffer_size);
  video->io =
      buffer ? avio_alloc_context(buffer, buffer_size, 0, video, read_packet, NULL, seek) : NULL;
  video->format = avformat_alloc_context();
  video->packet = av_packet_alloc();
  video->keyframe = av_packet_alloc();
  if (!video->io) av_free(buffer);
  if (!video->io || !video->format || !video->packet || !video->keyframe) {
    icebreak_video_free(video);
    return NULL;
  }
  video->format->pb = video->io;
  video->format->flags |= AVFMT_FLAG_CUSTOM_IO;
  /* It frees the context when it fails. */
  if (avformat_open_input(&video->format, NULL, NULL, NULL) < 0) {
    video->format = NULL;
    icebreak_video_free(video);
    return NULL;
  }
  if (sound == SOUND_ONLY) {
    video->stream = -1;
    /* An MP3's rate and channels are in its frames, not in a header. */
    if (avformat_find_stream_info(video->format, NULL) < 0) {
      icebreak_video_free(video);
      return NULL;
    }
    icebreak_video_open_sound(video);
    if (video->sound_stream < 0) {
      icebreak_video_free(video);
      return NULL;
    }
    for (unsigned index = 0; index < video->format->nb_streams; index++) {
      if ((int)index != video->sound_stream) video->format->streams[index]->discard = AVDISCARD_ALL;
    }
    video->start = video->format->start_time == AV_NOPTS_VALUE ? 0 : video->format->start_time;
    info->duration_ms = video->format->duration != AV_NOPTS_VALUE
                            ? video->format->duration / (AV_TIME_BASE / 1000)
                            : -1;
    info->sample_rate = video->sample_rate;
    info->channels = video->channels;
    return video;
  }
  video->stream = av_find_best_stream(video->format, AVMEDIA_TYPE_VIDEO, -1, -1, NULL, 0);
  if (video->stream < 0) {
    icebreak_video_free(video);
    return NULL;
  }
  const AVStream *stream = video->format->streams[video->stream];
  const AVCodecParameters *parameters = stream->codecpar;
  if (parameters->width <= 0 || parameters->height <= 0 || parameters->width > MAX_SIDE ||
      parameters->height > MAX_SIDE) {
    icebreak_video_free(video);
    return NULL;
  }
  int opened = icebreak_video_open_decoder(video, parameters, threads);
  if (opened == UNSUPPORTED && may_packet) {
    video->decoder = DECODER_NONE;
    video->packets = 1;
  } else if (opened < 0) {
    icebreak_video_free(video);
    return NULL;
  }
  if (sound) icebreak_video_open_sound(video);
  for (unsigned index = 0; index < video->format->nb_streams; index++) {
    if ((int)index != video->stream && (int)index != video->sound_stream) {
      video->format->streams[index]->discard = AVDISCARD_ALL;
    }
  }
  video->start = video->format->start_time == AV_NOPTS_VALUE ? 0 : video->format->start_time;
  icebreak_video_orientation(video, parameters);
  info->width = video->xy ? parameters->height : parameters->width;
  info->height = video->xy ? parameters->width : parameters->height;
  if (video->format->duration != AV_NOPTS_VALUE) {
    info->duration_ms = video->format->duration / (AV_TIME_BASE / 1000);
  } else if (stream->duration != AV_NOPTS_VALUE) {
    info->duration_ms = av_rescale_q(stream->duration, stream->time_base, (AVRational){1, 1000});
  } else {
    info->duration_ms = -1;
  }
  info->sample_rate = video->sample_rate;
  info->channels = video->channels;
  return video;
}

/* Whether colours are BT.709 rather than BT.601, when the file says; HD
 * pictures are, when it doesn't. */
static int bt709(int said, int height) {
  return said < 0 ? height >= 720 : said;
}

/* A time in `stream`'s units as milliseconds from the start, or -1. Sound
 * an encoder primed with starts a little before; it counts as the start. */
int64_t icebreak_video_milliseconds(const struct icebreak_video *video, int stream, int64_t pts) {
  if (pts == AV_NOPTS_VALUE) return -1;
  int64_t time = av_rescale_q(pts, video->format->streams[stream]->time_base, AV_TIME_BASE_Q);
  return FFMAX(time - video->start, 0) / (AV_TIME_BASE / 1000);
}

/* The layout whose colour planes are halved `x_shift` times across and
 * `y_shift` times down, or -1. */
static int layout(unsigned x_shift, unsigned y_shift) {
  if (x_shift == 0) return y_shift == 0 ? LAYOUT_444 : -1;
  if (x_shift == 1) return y_shift == 1 ? LAYOUT_420 : y_shift == 0 ? LAYOUT_422 : -1;
  return -1;
}

/* Whether libyuv can draw the picture: it has no 12-bit 4:2:2 or 4:4:4. */
static int drawable(const struct planes *planes) {
  if (planes->layout < 0) return 0;
  return planes->depth == 8 || planes->depth == 10 ||
         (planes->depth == 12 && planes->layout == LAYOUT_420);
}

/* Takes the picture decoder's next picture: 1 with one, 0 when it wants data. */
static int receive_picture(struct icebreak_video *video, int64_t *time_ms) {
  struct planes *planes = &video->planes;
  /* Until a new picture comes, there's none: the last may be freed. */
  *planes = (struct planes){0};
  switch (video->decoder) {
#ifdef ICEBREAK_FILE_HEVC
    case DECODER_HEVC: {
      struct icebreak_hevc_frame frame;
      int received = icebreak_file_hevc_receive(video->hevc, &frame);
      if (received <= 0) return received;
      *planes = (struct planes){
          .width = frame.width, .height = frame.height, .depth = frame.depth,
          .layout = layout(frame.x_shift, frame.y_shift),
          .bt709 = bt709(frame.bt709, frame.height), .full_range = frame.full_range,
      };
      for (int plane = 0; plane < 3; plane++) {
        planes->data[plane] = frame.data[plane];
        planes->stride[plane] = frame.stride[plane];
      }
      *time_ms = icebreak_video_milliseconds(video, video->stream, frame.timestamp);
      return 1;
    }
#endif
    case DECODER_AVCODEC: {
      AVFrame *frame = video->frame;
      av_frame_unref(frame);
      int received = avcodec_receive_frame(video->context, frame);
      if (received == AVERROR(EAGAIN) || received == AVERROR_EOF) return 0;
      if (received < 0) return FAILED;
      /* Three planes, in this machine's byte order. */
      const AVPixFmtDescriptor *format = av_pix_fmt_desc_get(frame->format);
      if (!format || format->nb_components != 3 || !(format->flags & AV_PIX_FMT_FLAG_PLANAR) ||
          (format->flags & (AV_PIX_FMT_FLAG_RGB | AV_PIX_FMT_FLAG_BE | AV_PIX_FMT_FLAG_FLOAT))) {
        return UNSUPPORTED;
      }
      int jpeg = frame->format == AV_PIX_FMT_YUVJ420P || frame->format == AV_PIX_FMT_YUVJ422P ||
                 frame->format == AV_PIX_FMT_YUVJ444P;
      *planes = (struct planes){
          .width = frame->width,
          .height = frame->height,
          .depth = format->comp[0].depth,
          .layout = layout(format->log2_chroma_w, format->log2_chroma_h),
          .bt709 = bt709(frame->colorspace == AVCOL_SPC_UNSPECIFIED
                             ? -1
                             : frame->colorspace == AVCOL_SPC_BT709,
                         frame->height),
          .full_range = frame->color_range == AVCOL_RANGE_JPEG || jpeg,
      };
      for (int plane = 0; plane < 3; plane++) {
        planes->data[plane] = frame->data[plane];
        planes->stride[plane] = frame->linesize[plane];
      }
      *time_ms = icebreak_video_milliseconds(video, video->stream, frame->best_effort_timestamp);
      return 1;
    }
    case DECODER_VPX: {
      vpx_image_t *image = vpx_codec_get_frame(&video->vpx, &video->vpx_iter);
      if (!image) return 0;
      *planes = (struct planes){
          .width = (int)image->d_w,
          .height = (int)image->d_h,
          .depth = image->fmt & VPX_IMG_FMT_HIGHBITDEPTH ? (int)image->bit_depth : 8,
          .layout = layout(image->x_chroma_shift, image->y_chroma_shift),
          .bt709 = bt709(image->cs == VPX_CS_UNKNOWN ? -1 : image->cs == VPX_CS_BT_709,
                         (int)image->d_h),
          .full_range = image->range == VPX_CR_FULL_RANGE,
      };
      for (int plane = 0; plane < 3; plane++) {
        planes->data[plane] = image->planes[plane];
        planes->stride[plane] = image->stride[plane];
      }
      if (video->vpx_alpha_fresh) {
        vpx_image_t *alpha = vpx_codec_get_frame(&video->vpx_alpha, &video->vpx_alpha_iter);
        if (alpha && alpha->d_w == image->d_w && alpha->d_h == image->d_h &&
            !(alpha->fmt & VPX_IMG_FMT_HIGHBITDEPTH)) {
          planes->alpha = alpha->planes[0];
          planes->alpha_stride = alpha->stride[0];
        }
      }
      *time_ms = icebreak_video_milliseconds(video, video->stream, video->vpx_pts);
      return 1;
    }
    default: {
      if (video->dav1d_holds) {
        dav1d_picture_unref(&video->dav1d_picture);
        video->dav1d_holds = 0;
      }
      if (video->dav1d_pending.sz > 0) {
        int sent = dav1d_send_data(video->dav1d, &video->dav1d_pending);
        if (sent < 0 && sent != DAV1D_ERR(EAGAIN)) return FAILED;
      }
      Dav1dPicture *picture = &video->dav1d_picture;
      int got = dav1d_get_picture(video->dav1d, picture);
      if (got == DAV1D_ERR(EAGAIN)) return 0;
      if (got < 0) return FAILED;
      video->dav1d_holds = 1;
      const Dav1dSequenceHeader *sequence = picture->seq_hdr;
      *planes = (struct planes){
          .width = picture->p.w,
          .height = picture->p.h,
          .depth = picture->p.bpc,
          .layout = picture->p.layout == DAV1D_PIXEL_LAYOUT_I420   ? LAYOUT_420
                    : picture->p.layout == DAV1D_PIXEL_LAYOUT_I422 ? LAYOUT_422
                    : picture->p.layout == DAV1D_PIXEL_LAYOUT_I444 ? LAYOUT_444
                                                                   : -1,
          .bt709 = bt709(sequence->mtrx == DAV1D_MC_UNKNOWN ? -1 : sequence->mtrx == DAV1D_MC_BT709,
                         picture->p.h),
          .full_range = sequence->color_range,
      };
      planes->data[0] = picture->data[0];
      planes->data[1] = picture->data[1];
      planes->data[2] = picture->data[2];
      planes->stride[0] = (int)picture->stride[0];
      planes->stride[1] = (int)picture->stride[1];
      planes->stride[2] = (int)picture->stride[1];
      *time_ms = icebreak_video_milliseconds(video, video->stream, picture->m.timestamp);
      return 1;
    }
  }
}

int icebreak_video_demux(struct icebreak_video *video, AVPacket *packet) {
  for (;;) {
    int read = av_read_frame(video->format, packet);
    if (read == AVERROR_EXIT) return FAILED;
    /* A damaged file shows what came before the damage. */
    if (read < 0) {
      video->read_all = 1;
      if (video->sound_context) avcodec_send_packet(video->sound_context, NULL);
      return 0;
    }
    if (packet->stream_index == video->stream) {
      video->since_key = packet->flags & AV_PKT_FLAG_KEY ? 1 : video->since_key + 1;
      return 1;
    }
    if (packet->stream_index == video->sound_stream) {
      /* Damaged sound is left out. */
      avcodec_send_packet(video->sound_context, packet);
      av_packet_unref(packet);
      return 0;
    }
    av_packet_unref(packet);
  }
}

/* Decodes a packet's transparency, when it has some. Without it, or if it
 * fails, the picture simply shows solid. */
static void feed_alpha(struct icebreak_video *video, const AVPacket *packet) {
  /* The packet's BlockAdditional: an 8-byte id, 1 for alpha, then its video. */
  size_t size = 0;
  const uint8_t *data =
      av_packet_get_side_data(packet, AV_PKT_DATA_MATROSKA_BLOCKADDITIONAL, &size);
  video->vpx_alpha_fresh = 0;
  if (!data || size <= 8 || AV_RB64(data) != 1) return;
  if (!video->vpx_alpha_ready) {
    /* A picture's alpha takes little, and most videos have none. */
    vpx_codec_dec_cfg_t config = {.threads = 1};
    if (vpx_codec_dec_init(&video->vpx_alpha, video->vpx_codec, &config, 0)) return;
    video->vpx_alpha_ready = 1;
  }
  video->vpx_alpha_iter = NULL;
  video->vpx_alpha_fresh =
      vpx_codec_decode(&video->vpx_alpha, data + 8, (unsigned)(size - 8), NULL, 0) == VPX_CODEC_OK;
}

int icebreak_video_take_held(struct icebreak_video *video, AVPacket *packet) {
  if (video->held_count == 0) return 0;
  AVPacket **held = &video->held[video->held_first];
  video->held_bytes -= (size_t)(*held)->size;
  av_packet_move_ref(packet, *held);
  av_packet_free(held);
  video->held_first = (video->held_first + 1) % HELD_PACKETS;
  video->held_count--;
  return 1;
}

/* Hands the picture decoder its next packet, held back or read from the
 * file, or tells it the file ended. */
static int feed(struct icebreak_video *video) {
  /* dav1d refused data yet had no picture to give back. */
  if (video->decoder == DECODER_DAV1D && video->dav1d_pending.sz > 0) return FAILED;
  AVPacket *packet = video->packet;
  if (icebreak_video_take_held(video, packet)) {
  } else if (video->read_all) {
    video->sent_all = 1;
    if (video->decoder == DECODER_AVCODEC) avcodec_send_packet(video->context, NULL);
#ifdef ICEBREAK_FILE_HEVC
    if (video->hevc) return icebreak_file_hevc_send(video->hevc, NULL, 0, 0, 0, 0);
#endif
    return 0;
  } else {
    int read = icebreak_video_demux(video, packet);
    if (read <= 0) return read;
  }
  if (video->switching && icebreak_video_switch_at(video, packet)) return 0;
  int result = 0;
  switch (video->decoder) {
#ifdef ICEBREAK_FILE_HEVC
    case DECODER_HEVC:
      result = icebreak_file_hevc_send(video->hevc, packet->data, packet->size,
                                      packet->pts, packet->dts, packet->duration);
      break;
#endif
    case DECODER_AVCODEC: {
      int sent = avcodec_send_packet(video->context, packet);
      /* A damaged packet is skipped. */
      if (sent < 0 && sent != AVERROR_INVALIDDATA) result = FAILED;
      break;
    }
    case DECODER_VPX:
      video->vpx_iter = NULL;
      video->vpx_pts = packet->pts;
      vpx_codec_decode(&video->vpx, packet->data, (unsigned)packet->size, NULL, 0);
      feed_alpha(video, packet);
      break;
    default: {
      /* dav1d takes no empty data. */
      if (packet->size <= 0) break;
      uint8_t *data = dav1d_data_create(&video->dav1d_pending, (size_t)packet->size);
      if (!data) {
        result = FAILED;
        break;
      }
      memcpy(data, packet->data, (size_t)packet->size);
      video->dav1d_pending.m.timestamp = packet->pts;
      break;
    }
  }
  av_packet_unref(packet);
  return result;
}

/* Reads on towards the sound, holding back the pictures' packets: 0 after a
 * packet, HELD when no more can be held or the sound ended, or FAILED. */
static int feed_sound(struct icebreak_video *video) {
  if (!video->sound_context || video->read_all || video->held_count == HELD_PACKETS ||
      video->held_bytes >= HELD_BYTES) {
    return HELD;
  }
  AVPacket *packet = video->packet;
  int read = icebreak_video_demux(video, packet);
  if (read <= 0) return read;
  AVPacket *held = av_packet_alloc();
  if (!held) {
    av_packet_unref(packet);
    return FAILED;
  }
  av_packet_move_ref(held, packet);
  video->held[(video->held_first + video->held_count) % HELD_PACKETS] = held;
  video->held_count++;
  video->held_bytes += (size_t)held->size;
  return 0;
}

/* Decodes up to the next picture or sound, in the order the file has them,
 * with when it plays in milliseconds from the start, or -1 when the file
 * doesn't say. Returns PICTURE or SOUND, which stay until the next call; END;
 * or a negative number when the video can't play. Without `pictures`, only
 * sound comes, the pictures' packets held back for later calls, or HELD. */
int icebreak_video_next(struct icebreak_video *video, int64_t *time_ms, int pictures) {
  for (;;) {
    if (pictures && !video->packets) {
      int got = receive_picture(video, time_ms);
      if (got < 0) return got;
      if (got) {
        video->drain_tries = 0;
        if (!drawable(&video->planes)) return UNSUPPORTED;
        if (video->planes.width <= 0 || video->planes.height <= 0 ||
            video->planes.width > MAX_SIDE || video->planes.height > MAX_SIDE) {
          return FAILED;
        }
        return PICTURE;
      }
      if (video->draining) {
        /* dav1d gives its last pictures only when asked again. */
        if (++video->drain_tries < 2) continue;
        icebreak_video_switched(video);
      }
    }
    int got = icebreak_video_receive_sound(video, time_ms);
    if (got < 0) return got;
    if (got) return SOUND;
    if (!pictures) {
      int fed = feed_sound(video);
      if (fed != 0) return fed;
      continue;
    }
    if (video->packets) {
      int packet = icebreak_video_next_packet(video);
      if (packet != AGAIN) return packet;
      continue;
    }
    if (video->sent_all) return END;
    int fed = feed(video);
    if (fed < 0) return fed;
  }
}

/* The sound icebreak_video_next gave last: frames of interleaved floats, one
 * a channel, and their rate and channels. */
const float *icebreak_video_sound(const struct icebreak_video *video, int *frames, int *rate,
                              int *channels) {
  *frames = video->sample_frames;
  *rate = video->sample_rate;
  *channels = video->channels;
  return video->samples;
}

/* Moves to the last keyframe at or before `time_ms`; what comes before the
 * time is the caller's to skip. */
int icebreak_video_seek(struct icebreak_video *video, int64_t time_ms) {
  int64_t target = video->start + time_ms * (AV_TIME_BASE / 1000);
  if (avformat_seek_file(video->format, -1, INT64_MIN, target, target, 0) < 0) return FAILED;
  video->since_key = 0;
  if (video->context) avcodec_flush_buffers(video->context);
#ifdef ICEBREAK_FILE_HEVC
  if (video->hevc) icebreak_file_hevc_flush(video->hevc);
#endif
  if (video->sound_context) avcodec_flush_buffers(video->sound_context);
  video->vpx_iter = NULL;
  if (video->dav1d) {
    dav1d_data_unref(&video->dav1d_pending);
    if (video->dav1d_holds) {
      dav1d_picture_unref(&video->dav1d_picture);
      video->dav1d_holds = 0;
    }
    dav1d_flush(video->dav1d);
  }
  video->planes = (struct planes){0};
  icebreak_video_drop_held(video);
  icebreak_video_drop_keyframe(video);
  video->read_all = 0;
  video->sent_all = 0;
  return 0;
}
