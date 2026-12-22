/* FFmpeg's H.264, HEVC and AV1 decoders through Direct3D 11, on a device
 * Icebreak made on the window's adapter, for watched streams. Pictures stay
 * in the decoder's texture array; the caller copies the one it shows. */
#define COBJMACROS
#include <libavcodec/avcodec.h>
#include <libavutil/hwcontext.h>
#include <libavutil/hwcontext_d3d11va.h>
#include <libavutil/mastering_display_metadata.h>
#include <libavutil/pixdesc.h>
#include <stdint.h>
#include <string.h>

typedef struct {
    AVCodecContext* ctx;
    AVPacket* packet;
    AVFrame* picture;
    /* The pixel format of the last decode's stream, if this GPU can't make a
     * picture of it the window shows. */
    const char* refused;
} IceD3d11;

/* What a decoded picture's stream says of its colours, in the H.273 codes
 * FFmpeg keeps, and its HDR metadata in cd/m2, 0 where it has none. */
typedef struct {
    int transfer, primaries, matrix, range, max_cll, mastering_peak, ten_bit;
} IceSignal;

void ice_d3d11_close(IceD3d11* c) {
    if (!c)
        return;
    av_frame_free(&c->picture);
    av_packet_free(&c->packet);
    avcodec_free_context(&c->ctx);
    av_free(c);
}

/* 4:2:0 at 8 and 10 bits: what comes out as NV12 or P010. */
static int shows(enum AVPixelFormat format) {
    return format == AV_PIX_FMT_YUV420P || format == AV_PIX_FMT_YUVJ420P || format == AV_PIX_FMT_YUV420P10 ||
           format == AV_PIX_FMT_NV12 || format == AV_PIX_FMT_P010;
}

/* FFmpeg leaves Direct3D 11 out of `formats` for a stream the driver has no
 * profile for, and nothing decodes on the CPU instead. */
static enum AVPixelFormat choose(AVCodecContext* ctx, const enum AVPixelFormat* formats) {
    IceD3d11* c = ctx->opaque;
    if (shows(ctx->sw_pix_fmt))
        for (; *formats != AV_PIX_FMT_NONE; ++formats)
            if (*formats == AV_PIX_FMT_D3D11)
                return *formats;
    c->refused = av_get_pix_fmt_name(ctx->sw_pix_fmt);
    return AV_PIX_FMT_NONE;
}

const char* ice_d3d11_refused(const IceD3d11* c) {
    return c->refused;
}

static int init(IceD3d11* c, ID3D11Device* device, const char* name) {
    const AVCodec* codec = avcodec_find_decoder_by_name(name);
    if (!codec)
        return AVERROR(ENOSYS);
    AVCodecContext* ctx = c->ctx = avcodec_alloc_context3(codec);
    c->packet = av_packet_alloc();
    c->picture = av_frame_alloc();
    if (!ctx || !c->packet || !c->picture)
        return AVERROR(ENOMEM);
    ctx->hw_device_ctx = av_hwdevice_ctx_alloc(AV_HWDEVICE_TYPE_D3D11VA);
    if (!ctx->hw_device_ctx)
        return AVERROR(ENOMEM);
    AVHWDeviceContext* hardware = (void*)ctx->hw_device_ctx->data;
    /* FFmpeg releases the device it holds. */
    ID3D11Device_AddRef(device);
    ((AVD3D11VADeviceContext*)hardware->hwctx)->device = device;
    int err = av_hwdevice_ctx_init(ctx->hw_device_ctx);
    if (err < 0)
        return err;
    ctx->thread_count = 1;
    ctx->flags |= AV_CODEC_FLAG_LOW_DELAY;
    ctx->get_format = choose;
    ctx->opaque = c;
    /* The picture handed out, while the next frame decodes. */
    ctx->extra_hw_frames = 3;
    return avcodec_open2(ctx, codec, NULL);
}

int ice_d3d11_open(IceD3d11** out, ID3D11Device* device, const char* name) {
    IceD3d11* c = av_mallocz(sizeof(*c));
    if (!c)
        return AVERROR(ENOMEM);
    int err = init(c, device, name);
    if (err < 0)
        ice_d3d11_close(c);
    else
        *out = c;
    return err;
}

void ice_d3d11_release(AVFrame* frame) {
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

/* One complete RTP access unit: 1 and the newest picture it finished, 0 for
 * none. FFmpeg needs zero padding beyond the packet and may keep a reference
 * after this call returns. */
int ice_d3d11_decode(IceD3d11* c, const uint8_t* bytes, int len, AVFrame** out, ID3D11Texture2D** texture,
                     uint32_t* slice, uint32_t* dims, IceSignal* signal) {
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
        return c->refused ? AVERROR(ENOTSUP) : err;
    AVFrame* last = NULL;
    for (;;) {
        err = avcodec_receive_frame(c->ctx, c->picture);
        if (err == AVERROR(EAGAIN))
            break;
        if (err < 0) {
            av_frame_free(&last);
            return c->refused ? AVERROR(ENOTSUP) : err;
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
    AVHWFramesContext* pool = last->hw_frames_ctx ? (void*)last->hw_frames_ctx->data : NULL;
    if (pool && pool->sw_format != AV_PIX_FMT_NV12 && pool->sw_format != AV_PIX_FMT_P010)
        c->refused = av_get_pix_fmt_name(pool->sw_format);
    if (!pool || c->refused || last->format != AV_PIX_FMT_D3D11 || last->width <= 1 || last->height <= 1) {
        av_frame_free(&last);
        return AVERROR(ENOTSUP);
    }
    signal_of(last, signal);
    signal->ten_bit = pool->sw_format == AV_PIX_FMT_P010;
    *texture = (ID3D11Texture2D*)last->data[0];
    *slice = (uint32_t)(intptr_t)last->data[1];
    dims[0] = last->width;
    dims[1] = last->height;
    *out = last;
    return 1;
}
