/* NVENC on the Direct3D 11 device a screen is captured with: the NV12 textures
 * the shaders draw are encoded where they are, with no copy to the
 * processor's memory. The settings, the access units and the bitrate changes
 * are hwenc.c's. */
#define COBJMACROS
#include <stdio.h>
#include <string.h>

#include "libavcodec/avcodec.h"
#include "libavutil/hwcontext.h"
#include "libavutil/hwcontext_d3d11va.h"

#include "hwenc.h"

/* A Direct3D 11 device for FFmpeg, and the description of the textures the
 * encoder reads: NVENC registers each one it's given. */
static int open_frames(struct icebreak_hwenc* h, ID3D11Device* device) {
    h->device = av_hwdevice_ctx_alloc(AV_HWDEVICE_TYPE_D3D11VA);
    if (!h->device)
        return AVERROR(ENOMEM);
    AVD3D11VADeviceContext* d3d11 = ((AVHWDeviceContext*)h->device->data)->hwctx;
    ID3D11Device_AddRef(device);
    d3d11->device = device;
    int ret = av_hwdevice_ctx_init(h->device);
    if (ret < 0)
        return ret;
    AVBufferRef* frames = av_hwframe_ctx_alloc(h->device);
    if (!frames)
        return AVERROR(ENOMEM);
    AVHWFramesContext* textures = (AVHWFramesContext*)frames->data;
    textures->format = AV_PIX_FMT_D3D11;
    textures->sw_format = AV_PIX_FMT_NV12;
    textures->width = h->codec->width;
    textures->height = h->codec->height;
    ret = av_hwframe_ctx_init(frames);
    if (ret >= 0) {
        h->codec->hw_frames_ctx = frames;
        return 0;
    }
    av_buffer_unref(&frames);
    return ret;
}

static int open_d3d11(struct icebreak_hwenc* h, const AVCodec* found, ID3D11Device* device, unsigned codec_id,
                      unsigned width, unsigned height, unsigned fps, unsigned kbps, unsigned high_quality) {
    AVCodecContext* codec = h->codec = avcodec_alloc_context3(found);
    if (!codec)
        return AVERROR(ENOMEM);
    icebreak_hwenc_settings(codec, codec_id, width, height, fps, kbps);
    codec->pix_fmt = AV_PIX_FMT_D3D11;
    int ret = open_frames(h, device);
    if (ret < 0)
        return ret;
    icebreak_hwenc_nvenc_options(codec, codec_id, high_quality);
    ret = avcodec_open2(codec, found, NULL);
    if (ret < 0)
        return ret;
    h->frame = av_frame_alloc();
    if (!h->frame)
        return AVERROR(ENOMEM);
    return icebreak_hwenc_packets(h);
}

/* Opens NVENC for `codec_id` on `device`, and writes its name to `report`, or
 * why it didn't open. */
struct icebreak_hwenc* icebreak_hwenc_d3d11_new(unsigned codec_id, ID3D11Device* device, unsigned width,
                                               unsigned height, unsigned fps, unsigned kbps, unsigned high_quality,
                                               char* report, size_t report_size) {
    static const char* const NAMES[] = {
        [CODEC_H264] = "h264_nvenc",
        [CODEC_HEVC] = "hevc_nvenc",
        [CODEC_AV1] = "av1_nvenc",
    };
    if (report_size)
        report[0] = 0;
    if (codec_id > CODEC_AV1 || !device)
        return NULL;
    const AVCodec* found = avcodec_find_encoder_by_name(NAMES[codec_id]);
    if (!found)
        return NULL;
    int ret = AVERROR(ENOMEM);
    for (unsigned quality = high_quality ? 1 : 0;; quality = 0) {
        struct icebreak_hwenc* h = av_mallocz(sizeof *h);
        if (!h)
            break;
        icebreak_hwenc_keep_errors();
        ret = open_d3d11(h, found, device, codec_id, width, height, fps, kbps, quality);
        if (ret >= 0) {
            snprintf(report, report_size, "%s", NAMES[codec_id]);
            return h;
        }
        icebreak_hwenc_free(h);
        if (!quality)
            break;
    }
    icebreak_hwenc_why(ret, report, report_size);
    return NULL;
}

static void release_texture(void* opaque, uint8_t* data) {
    (void)opaque;
    ID3D11Texture2D_Release((ID3D11Texture2D*)data);
}

/* Encodes `texture`, NV12 and of the encoder's size on its device, as
 * icebreak_hwenc_encode encodes a picture in memory. FFmpeg keeps a reference
 * to the texture for as long as NVENC reads it. */
long icebreak_hwenc_d3d11_encode(struct icebreak_hwenc* h, ID3D11Texture2D* texture, int keyframe, int* is_key) {
    icebreak_hwenc_stage("wrap the texture");
    AVFrame* frame = h->frame;
    av_frame_unref(frame);
    frame->format = AV_PIX_FMT_D3D11;
    frame->width = h->codec->width;
    frame->height = h->codec->height;
    frame->hw_frames_ctx = av_buffer_ref(h->codec->hw_frames_ctx);
    if (!frame->hw_frames_ctx)
        return AVERROR(ENOMEM);
    ID3D11Texture2D_AddRef(texture);
    frame->buf[0] = av_buffer_create((uint8_t*)texture, sizeof texture, release_texture, NULL, 0);
    if (!frame->buf[0]) {
        ID3D11Texture2D_Release(texture);
        return AVERROR(ENOMEM);
    }
    frame->data[0] = (uint8_t*)texture;
    frame->data[1] = 0;
    long size = icebreak_hwenc_submit(h, frame, keyframe, is_key);
    av_frame_unref(frame);
    return size;
}
