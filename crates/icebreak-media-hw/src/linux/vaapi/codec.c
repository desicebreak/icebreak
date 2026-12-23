/* A borrowed VADisplay keeps FFmpeg's pictures on the device used by
 * Icebreak's capture converter. The Rust owner outlives every frame. */
#include <libavcodec/avcodec.h>
#include <libavutil/hwcontext_vaapi.h>
#include <libavutil/mastering_display_metadata.h>
#include <libavutil/opt.h>
#include <libavutil/pixdesc.h>
#include <limits.h>
#include <stdint.h>
#include <string.h>

typedef struct {
    AVCodecContext* ctx;
    AVPacket* packet;
    AVFrame* picture;
    AVBufferRef* generation;
    int64_t pts;
    /* The pixel format of the last decode's stream, if this GPU can't make a
     * picture of it the window shows. */
    const char* refused;
} IceCodec;

/* What a decoded picture's stream says of its colours, in the H.273 codes
 * FFmpeg keeps, and its HDR metadata in cd/m2, 0 where it has none. */
typedef struct {
    int transfer, primaries, matrix, range, max_cll, mastering_peak, ten_bit;
} IceSignal;

void ice_va_close(IceCodec* c) {
    if (!c)
        return;
    av_frame_free(&c->picture);
    av_packet_free(&c->packet);
    av_buffer_unref(&c->generation);
    avcodec_free_context(&c->ctx);
    av_free(c);
}

/* 4:2:0 at 8 and 10 bits: what comes out as NV12 or P010. */
static int shows(enum AVPixelFormat format) {
    return format == AV_PIX_FMT_YUV420P || format == AV_PIX_FMT_YUVJ420P || format == AV_PIX_FMT_YUV420P10 ||
           format == AV_PIX_FMT_NV12 || format == AV_PIX_FMT_P010;
}

/* FFmpeg leaves VA-API out of `formats` for a stream the driver has no
 * profile for, and nothing decodes on the CPU instead. */
static enum AVPixelFormat choose(AVCodecContext* ctx, const enum AVPixelFormat* formats) {
    IceCodec* c = ctx->opaque;
    if (shows(ctx->sw_pix_fmt))
        for (; *formats != AV_PIX_FMT_NONE; ++formats)
            if (*formats == AV_PIX_FMT_VAAPI)
                return *formats;
    c->refused = av_get_pix_fmt_name(ctx->sw_pix_fmt);
    return AV_PIX_FMT_NONE;
}

const char* ice_va_refused(const IceCodec* c) {
    return c->refused;
}

/* The most surfaces a video file's pictures are held in beyond what the
 * stream itself keeps: the player's queue, the window's and the one in hand. */
enum { FILE_EXTRA_FRAMES = 12 };
/* The widest or tallest picture a video file may decode into. */
enum { FILE_MAX_SIDE = 8192 };

/* With `parameters`, a video file's decoder: its container sets it up, its
 * packets carry their times, and every picture comes out, in display order. */
static int init(IceCodec* c, VADisplay display, const char* name, int w, int h, int fps, int kbps,
                const AVCodecParameters* parameters) {
    const AVCodec* codec = w ? avcodec_find_encoder_by_name(name) : avcodec_find_decoder_by_name(name);
    if (!codec)
        return AVERROR(ENOSYS);
    AVCodecContext* ctx = c->ctx = avcodec_alloc_context3(codec);
    c->packet = av_packet_alloc();
    c->picture = av_frame_alloc();
    if (!ctx || !c->packet || !c->picture)
        return AVERROR(ENOMEM);
    if (parameters) {
        int err = avcodec_parameters_to_context(ctx, parameters);
        if (err < 0)
            return err;
        ctx->max_pixels = (int64_t)FILE_MAX_SIDE * FILE_MAX_SIDE;
    }
    ctx->hw_device_ctx = av_hwdevice_ctx_alloc(AV_HWDEVICE_TYPE_VAAPI);
    if (!ctx->hw_device_ctx)
        return AVERROR(ENOMEM);
    AVHWDeviceContext* device = (void*)ctx->hw_device_ctx->data;
    ((AVVAAPIDeviceContext*)device->hwctx)->display = display;
    int err = av_hwdevice_ctx_init(ctx->hw_device_ctx);
    if (err < 0)
        return err;
    ctx->thread_count = 1;
    /* A file's pictures may come in another order than its packets. */
    if (!parameters)
        ctx->flags |= AV_CODEC_FLAG_LOW_DELAY;
    if (!w) {
        ctx->get_format = choose;
        ctx->opaque = c;
        ctx->extra_hw_frames = parameters ? FILE_EXTRA_FRAMES : 5;
    } else {
        ctx->hw_frames_ctx = av_hwframe_ctx_alloc(ctx->hw_device_ctx);
        if (!ctx->hw_frames_ctx)
            return AVERROR(ENOMEM);
        AVHWFramesContext* pool = (void*)ctx->hw_frames_ctx->data;
        pool->format = ctx->pix_fmt = AV_PIX_FMT_VAAPI;
        pool->sw_format = AV_PIX_FMT_NV12;
        pool->width = FFALIGN(w, 16);
        pool->height = FFALIGN(h, 16);
        pool->initial_pool_size = 6;
        if ((err = av_hwframe_ctx_init(ctx->hw_frames_ctx)) < 0)
            return err;
        ctx->width = w;
        ctx->height = h;
        ctx->framerate = (AVRational){fps, 1};
        ctx->time_base = (AVRational){1, fps};
        /* Keyframes are asked for; this is for a request that got lost. */
        ctx->gop_size = fps * 30;
        ctx->max_b_frames = 0;
        ctx->bit_rate = ctx->rc_max_rate = (int64_t)kbps * 1000;
        ctx->rc_buffer_size = kbps * 1000;
        ctx->profile = AV_PROFILE_H264_MAIN;
        if ((err = av_opt_set_int(ctx->priv_data, "async_depth", 1, 0)) < 0)
            return err;
    }
    return avcodec_open2(ctx, codec, NULL);
}

int ice_va_open(IceCodec** out, VADisplay display, const char* name, int w, int h, int fps, int kbps,
                const AVCodecParameters* parameters) {
    IceCodec* c = av_mallocz(sizeof(*c));
    if (!c)
        return AVERROR(ENOMEM);
    int err = init(c, display, name, w, h, fps, kbps, parameters);
    if (err < 0)
        ice_va_close(c);
    else
        *out = c;
    return err;
}

void ice_va_release(AVFrame* frame) {
    av_frame_free(&frame);
}

static void signal_of(const AVFrame* frame, IceSignal* signal) {
    signal->transfer = frame->color_trc;
    signal->primaries = frame->color_primaries;
    signal->matrix = frame->colorspace;
    signal->range = frame->color_range;
    signal->max_cll = signal->mastering_peak = 0;
    const AVFrameSideData* light = av_frame_get_side_data(frame, AV_FRAME_DATA_CONTENT_LIGHT_LEVEL);
    if (light)
        signal->max_cll = FFMIN(((const AVContentLightMetadata*)light->data)->MaxCLL, 10000);
    const AVFrameSideData* screen = av_frame_get_side_data(frame, AV_FRAME_DATA_MASTERING_DISPLAY_METADATA);
    if (screen) {
        const AVMasteringDisplayMetadata* mastering = (const AVMasteringDisplayMetadata*)screen->data;
        if (mastering->has_luminance && mastering->max_luminance.den > 0)
            signal->mastering_peak = av_clip(av_q2d(mastering->max_luminance), 0, 10000);
    }
}

/* Gives the caller the decoded `frame`, if it is a picture the window can
 * show, and frees it otherwise. */
static int hand_out(IceCodec* c, AVFrame* last, AVFrame** out, uint32_t* surface, uint32_t* dims, int* changed,
                    IceSignal* signal) {
    AVHWFramesContext* pool = last->hw_frames_ctx ? (void*)last->hw_frames_ctx->data : NULL;
    if (pool && pool->sw_format != AV_PIX_FMT_NV12 && pool->sw_format != AV_PIX_FMT_P010)
        c->refused = av_get_pix_fmt_name(pool->sw_format);
    if (!pool || c->refused || last->format != AV_PIX_FMT_VAAPI || last->width <= 0 || last->height <= 0 ||
        last->width > pool->width || last->height > pool->height) {
        av_frame_free(&last);
        return AVERROR(ENOTSUP);
    }
    *changed = !c->generation || c->generation->data != last->hw_frames_ctx->data;
    if (*changed) {
        av_buffer_unref(&c->generation);
        c->generation = av_buffer_ref(last->hw_frames_ctx);
        if (!c->generation) {
            av_frame_free(&last);
            return AVERROR(ENOMEM);
        }
    }
    signal_of(last, signal);
    signal->ten_bit = pool->sw_format == AV_PIX_FMT_P010;
    *surface = (uintptr_t)last->data[3];
    dims[0] = last->width;
    dims[1] = last->height;
    dims[2] = pool->width;
    dims[3] = pool->height;
    *out = last;
    return 1;
}

/* One complete RTP access unit. FFmpeg needs zero padding beyond the
 * packet and may retain a reference after this call returns. */
int ice_va_decode(IceCodec* c, const uint8_t* bytes, int len, AVFrame** out, uint32_t* surface, uint32_t* dims,
                  int* changed, IceSignal* signal) {
    c->refused = NULL;
    AVPacket* pkt = c->packet;
    if (len <= 0)
        return AVERROR(EINVAL);
    int err = av_new_packet(pkt, len);
    if (err < 0)
        return err;
    memcpy(pkt->data, bytes, len);
    err = avcodec_send_packet(c->ctx, pkt);
    av_packet_unref(pkt);
    if (err < 0)
        return err;
    AVFrame* last = NULL;
    for (;;) {
        err = avcodec_receive_frame(c->ctx, c->picture);
        if (err == AVERROR(EAGAIN))
            break;
        if (err < 0) {
            av_frame_free(&last);
            return err;
        }
        if (!last)
            last = av_frame_alloc();
        if (!last)
            return AVERROR(ENOMEM);
        av_frame_unref(last);
        av_frame_move_ref(last, c->picture);
    }
    if (!last)
        return c->refused ? AVERROR(ENOTSUP) : 0;
    return hand_out(c, last, out, surface, dims, changed, signal);
}

int ice_va_input(IceCodec* c, uint32_t* surface) {
    av_frame_unref(c->picture);
    int err = av_hwframe_get_buffer(c->ctx->hw_frames_ctx, c->picture, 0);
    if (err < 0)
        return err;
    *surface = (uintptr_t)c->picture->data[3];
    return 0;
}

void ice_va_rate(IceCodec* c, int kbps) {
    c->ctx->bit_rate = c->ctx->rc_max_rate = (int64_t)kbps * 1000;
    c->ctx->rc_buffer_size = kbps * 1000;
}

int ice_va_encode(IceCodec* c, int key, const uint8_t** data) {
    AVFrame* f = c->picture;
    f->pts = c->pts++;
    f->width = c->ctx->width;
    f->height = c->ctx->height;
    f->pict_type = key ? AV_PICTURE_TYPE_I : AV_PICTURE_TYPE_NONE;
    int err = avcodec_send_frame(c->ctx, f);
    av_frame_unref(f);
    if (err < 0)
        return err;
    av_packet_unref(c->packet);
    err = avcodec_receive_packet(c->ctx, c->packet);
    if (err < 0)
        return err;
    *data = c->packet->data;
    return c->packet->size;
}

/* A video file's next packet, or none to drain the decoder at its end. A
 * damaged packet is skipped, as the CPU's decoder skips one. */
int ice_va_send(IceCodec* c, const AVPacket* packet) {
    c->refused = NULL;
    int err = avcodec_send_packet(c->ctx, packet);
    if (c->refused)
        return AVERROR(ENOTSUP);
    return err == AVERROR_INVALIDDATA ? 0 : err;
}

/* The next picture of a video file, with its time in the packets' units: 1
 * with one, 0 when the decoder wants a packet, 2 once drained. */
int ice_va_receive(IceCodec* c, AVFrame** out, uint32_t* surface, uint32_t* dims, int* changed, IceSignal* signal,
                   int64_t* pts) {
    c->refused = NULL;
    av_frame_unref(c->picture);
    int err = avcodec_receive_frame(c->ctx, c->picture);
    if (c->refused)
        return AVERROR(ENOTSUP);
    if (err == AVERROR(EAGAIN) || err == AVERROR_INVALIDDATA)
        return 0;
    if (err == AVERROR_EOF)
        return 2;
    if (err < 0)
        return err;
    AVFrame* frame = av_frame_alloc();
    if (!frame)
        return AVERROR(ENOMEM);
    av_frame_move_ref(frame, c->picture);
    *pts = frame->best_effort_timestamp;
    return hand_out(c, frame, out, surface, dims, changed, signal);
}

void ice_va_flush(IceCodec* c) {
    avcodec_flush_buffers(c->ctx);
}
