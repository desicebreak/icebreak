/* CPU fallback for Go Live and cameras. FFmpeg owns the libx264 encoder,
 * including its compressed packet until Rust drains it. */
#include <libavcodec/avcodec.h>
#include <libavutil/opt.h>
#include <limits.h>
#include <stdlib.h>
#include <string.h>

struct icebreak_h264 {
  AVCodecContext *context;
  AVFrame *picture;
  AVPacket *packet;
};

void icebreak_h264_free(struct icebreak_h264 *encoder) {
  if (!encoder) return;
  av_packet_free(&encoder->packet);
  av_frame_free(&encoder->picture);
  avcodec_free_context(&encoder->context);
  free(encoder);
}

int icebreak_h264_set_bitrate(struct icebreak_h264 *encoder, unsigned kbps) {
  if (!kbps || kbps > INT_MAX / 1000) return -1;
  AVCodecContext *ctx = encoder->context;
  ctx->bit_rate = ctx->rc_max_rate = (int64_t)kbps * 1000;
  ctx->rc_buffer_size = kbps > 1 ? (int)(kbps / 2) * 1000 : 1000;
  return 0;
}

struct icebreak_h264 *icebreak_h264_new(unsigned width, unsigned height, unsigned fps,
                                        unsigned kbps, unsigned threads, unsigned effort) {
  const AVCodec *codec = avcodec_find_encoder_by_name("libx264");
  if (!codec || !fps || fps > INT_MAX / 3 || width > INT_MAX || height > INT_MAX) return NULL;
  struct icebreak_h264 *encoder = calloc(1, sizeof *encoder);
  if (!encoder) return NULL;
  AVCodecContext *ctx = encoder->context = avcodec_alloc_context3(codec);
  encoder->picture = av_frame_alloc();
  encoder->packet = av_packet_alloc();
  if (!ctx || !encoder->picture || !encoder->packet) goto fail;
  ctx->width = (int)width;
  ctx->height = (int)height;
  ctx->pix_fmt = AV_PIX_FMT_YUV420P;
  ctx->time_base = (AVRational){1, 90000};
  ctx->framerate = (AVRational){(int)fps, 1};
  ctx->thread_count = (int)threads;
  ctx->gop_size = (int)fps * 30;
  ctx->max_b_frames = 0;
  ctx->color_range = AVCOL_RANGE_MPEG;
  ctx->color_primaries = AVCOL_PRI_SMPTE170M;
  ctx->color_trc = AVCOL_TRC_SMPTE170M;
  ctx->colorspace = AVCOL_SPC_SMPTE170M;
  if (icebreak_h264_set_bitrate(encoder, kbps) ||
      av_opt_set(ctx->priv_data, "preset", effort ? "faster" : "superfast", 0) < 0 ||
      av_opt_set(ctx->priv_data, "tune", "zerolatency", 0) < 0 ||
      av_opt_set(ctx->priv_data, "profile", "main", 0) < 0 ||
      av_opt_set(ctx->priv_data, "forced-idr", "1", 0) < 0 ||
      av_opt_set(ctx->priv_data, "x264-params", "aq-mode=0:scenecut=0:repeat-headers=1:annexb=1:force-cfr=1", 0) < 0 ||
      avcodec_open2(ctx, codec, NULL) < 0) goto fail;
  return encoder;
fail:
  icebreak_h264_free(encoder);
  return NULL;
}

long icebreak_h264_encode(struct icebreak_h264 *encoder, const unsigned char *y,
                          int ys, const unsigned char *u, int us, const unsigned char *v,
                          int vs, long long pts, unsigned long duration, int key, int *is_key) {
  AVFrame *f = encoder->picture;
  AVPacket *pkt = encoder->packet;
  av_packet_unref(pkt);
  f->format = AV_PIX_FMT_YUV420P;
  f->width = encoder->context->width;
  f->height = encoder->context->height;
  f->pts = pts;
  f->duration = (int64_t)duration;
  f->pict_type = key ? AV_PICTURE_TYPE_I : AV_PICTURE_TYPE_NONE;
  f->data[0] = (uint8_t *)y;
  f->data[1] = (uint8_t *)u;
  f->data[2] = (uint8_t *)v;
  f->linesize[0] = ys;
  f->linesize[1] = us;
  f->linesize[2] = vs;
  int result = avcodec_send_frame(encoder->context, f);
  av_frame_unref(f);
  if (result < 0) return -1;
  result = avcodec_receive_packet(encoder->context, pkt);
  if (result == AVERROR(EAGAIN)) return 0;
  if (result < 0) return -1;
  *is_key = !!(pkt->flags & AV_PKT_FLAG_KEY);
  return pkt->size;
}

long icebreak_h264_drain(struct icebreak_h264 *encoder, unsigned char *out, size_t capacity) {
  AVPacket *pkt = encoder->packet;
  int size = pkt->size;
  if (size <= 0 || (size_t)size > capacity) return -1;
  memcpy(out, pkt->data, (size_t)size);
  av_packet_unref(pkt);
  return size;
}
