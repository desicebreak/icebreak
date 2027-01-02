/* A video file's pictures handed to the caller as packets, to decode on the
 * GPU, while the demuxing, the moves and the sound stay video.c's. The CPU's
 * decoder hands over at a keyframe, after giving out what it holds, or at
 * once before a move, and takes over again where the GPU can't. */
#include <string.h>

#include "libavutil/dict.h"

#include "video_internal.h"

/* The codecs a GPU may decode, as icebreak_video_gpu numbers them. */
enum { GPU_H264, GPU_H265, GPU_AV1, GPU_VP9, GPU_VP8 };

/* A keyframe's packet waits while the CPU's decoder gives out the pictures
 * before it. */
int icebreak_video_switch_at(struct icebreak_video *video, AVPacket *packet) {
  if (!(packet->flags & AV_PKT_FLAG_KEY)) return 0;
  av_packet_unref(video->keyframe);
  av_packet_move_ref(video->keyframe, packet);
  video->has_keyframe = 1;
  video->draining = 1;
  video->drain_tries = 0;
  if (video->decoder == DECODER_AVCODEC) avcodec_send_packet(video->context, NULL);
  return 1;
}

void icebreak_video_drop_keyframe(struct icebreak_video *video) {
  if (video->has_keyframe) av_packet_unref(video->keyframe);
  video->has_keyframe = 0;
  video->draining = 0;
}

/* Lets the CPU's decoder, and the memory its pictures take, go: the
 * caller decodes from here on. */
void icebreak_video_switched(struct icebreak_video *video) {
  video->draining = 0;
  video->switching = 0;
  video->packets = 1;
  icebreak_video_close_decoder(video);
}

int icebreak_video_next_packet(struct icebreak_video *video) {
  AVPacket *packet = video->packet;
  av_packet_unref(packet);
  if (video->has_keyframe) {
    av_packet_move_ref(packet, video->keyframe);
    video->has_keyframe = 0;
    return PACKET;
  }
  if (icebreak_video_take_held(video, packet)) return PACKET;
  if (video->read_all) return END;
  int read = icebreak_video_demux(video, packet);
  return read < 0 ? read : read ? PACKET : AGAIN;
}

/* Whether the GPU could decode the video, which codec it is in and how many
 * bits its pictures have, 0 before the CPU has decoded one. A GPU gives
 * 4:2:0 at 8 or 10 bits, with no transparency. */
int icebreak_video_gpu(const struct icebreak_video *video, int *codec, int *depth) {
  if (video->stream < 0) return 0;
  const AVStream *stream = video->format->streams[video->stream];
  switch (stream->codecpar->codec_id) {
    case AV_CODEC_ID_H264:
      *codec = GPU_H264;
      break;
    case AV_CODEC_ID_HEVC:
      *codec = GPU_H265;
      break;
    case AV_CODEC_ID_AV1:
      *codec = GPU_AV1;
      break;
    case AV_CODEC_ID_VP9:
      *codec = GPU_VP9;
      break;
    case AV_CODEC_ID_VP8:
      *codec = GPU_VP8;
      break;
    default:
      return 0;
  }
  /* A WebM's transparency is a second video the GPU's picture would drop. */
  if (av_dict_get(stream->metadata, "alpha_mode", NULL, 0) || video->vpx_alpha_ready) return 0;
  *depth = 0;
  if (video->planes.data[0]) {
    if (video->planes.layout != LAYOUT_420 || video->planes.depth > 10) return 0;
    *depth = video->planes.depth;
  }
  return 1;
}

/* Has the caller decode, from the next keyframe's packet on, or with `now`
 * from the next packet: for a move that follows. */
void icebreak_video_hardware(struct icebreak_video *video, int now) {
  if (video->packets) return;
  if (now) {
    icebreak_video_drop_keyframe(video);
    icebreak_video_switched(video);
  } else {
    video->switching = 1;
  }
}

/* Has the CPU decode again, from a move that follows. Fails for a codec
 * nothing here decodes. */
int icebreak_video_software(struct icebreak_video *video) {
  video->switching = 0;
  icebreak_video_drop_keyframe(video);
  if (!video->packets) return 0;
  if (video->decoder == DECODER_NONE) return FAILED;
  const AVCodecParameters *parameters = video->format->streams[video->stream]->codecpar;
  if (icebreak_video_open_decoder(video, parameters, video->threads) < 0) return FAILED;
  video->packets = 0;
  video->sent_all = 0;
  return 0;
}

/* Reads the pictures, or leaves them out of the demuxer's packets while
 * nothing shows them. */
void icebreak_video_pictures(struct icebreak_video *video, int on) {
  if (video->stream < 0) return;
  video->format->streams[video->stream]->discard = on ? AVDISCARD_DEFAULT : AVDISCARD_ALL;
  if (!on) {
    icebreak_video_drop_held(video);
    icebreak_video_drop_keyframe(video);
  }
}

/* Whether a VP9 frame is one to show: its header's first bits say. */
static int vp9_shown(const uint8_t *data, size_t size) {
  if (size == 0) return 0;
  /* Two bits of marker, two of profile, and one more in profile 3. */
  const int at = (data[0] & 0x30) == 0x30 ? 2 : 3;
  const int again = data[0] >> at & 1, shown = data[0] >> (at - 2) & 1;
  return again || shown;
}

/* Whether the decoder gives a picture for the packet: VP8 and VP9 have
 * frames that only others are made from, and VP9 may pack those with one
 * that shows, listed at the packet's end. */
static int shows(enum AVCodecID codec, const AVPacket *packet) {
  const uint8_t *data = packet->data;
  const size_t size = packet->size > 0 ? (size_t)packet->size : 0;
  if (size == 0) return 0;
  switch (codec) {
    case AV_CODEC_ID_H264:
      return !(packet->flags & AV_PKT_FLAG_DISCARD);
    case AV_CODEC_ID_VP8:
      return data[0] >> 4 & 1;
    case AV_CODEC_ID_VP9: {
      const uint8_t last = data[size - 1];
      const size_t frames = (last & 7) + 1, bytes = (last >> 3 & 3) + 1;
      const size_t list = 2 + frames * bytes;
      if ((last & 0xe0) != 0xc0 || size < list || data[size - list] != last) {
        return vp9_shown(data, size);
      }
      size_t from = 0;
      for (size_t frame = 0; frame < frames; frame++) {
        size_t length = 0;
        for (size_t byte = 0; byte < bytes; byte++) {
          length |= (size_t)data[size - list + 1 + frame * bytes + byte] << (8 * byte);
        }
        if (length > size - list - from) return 0;
        if (vp9_shown(data + from, length)) return 1;
        from += length;
      }
      return 0;
    }
    default:
      return 1;
  }
}

/* When the file's next picture shows, in the order the file has them, in
 * milliseconds from the start, without decoding it: 1 with one, 0 at the
 * file's end, or a negative number when it doesn't say. */
int icebreak_video_next_time(struct icebreak_video *video, int64_t *time_ms) {
  const enum AVCodecID codec = video->format->streams[video->stream]->codecpar->codec_id;
  AVPacket *packet = video->packet;
  while (!video->read_all) {
    int read = icebreak_video_demux(video, packet);
    if (read < 0) return read;
    if (read == 0) continue;
    const int shown = shows(codec, packet);
    *time_ms = icebreak_video_milliseconds(video, video->stream, packet->pts);
    av_packet_unref(packet);
    if (!shown) continue;
    return *time_ms < 0 ? UNSUPPORTED : 1;
  }
  return 0;
}

/* The video's AVCodecParameters, which live as long as the video. */
const void *icebreak_video_parameters(const struct icebreak_video *video) {
  return video->stream < 0 ? NULL : video->format->streams[video->stream]->codecpar;
}

/* The AVPacket icebreak_video_next gave last as PACKET, until the next call. */
const void *icebreak_video_packet(const struct icebreak_video *video) { return video->packet; }

/* A picture's time in the video's own units as milliseconds, or -1. */
int64_t icebreak_video_time(const struct icebreak_video *video, int64_t pts) {
  return icebreak_video_milliseconds(video, video->stream, pts);
}

/* How many pictures' packets from the last keyframe on were read. */
int icebreak_video_since_key(const struct icebreak_video *video) { return video->since_key; }

/* How a picture is turned: quarter turns clockwise, then mirrored left to
 * right. */
void icebreak_video_turns(const struct icebreak_video *video, int *turns, int *flip) {
  const int xx = video->xx, xy = video->xy, yx = video->yx, yy = video->yy;
  if (xy == 0 && yx == 0) {
    *turns = yy < 0 ? 2 : 0;
    *flip = xx != yy;
  } else {
    /* One quarter turn sends the top down the right side. */
    *turns = yx > 0 ? 1 : 3;
    *flip = xy == yx;
  }
}
