/* What hwenc.c's two ways in share: the encoder, the settings every one of
 * them takes, and submitting a frame. hwenc_d3d11.c opens NVENC on a
 * Direct3D 11 device, to read pictures that stay on the card. */
#ifndef ICEBREAK_HWENC_H
#define ICEBREAK_HWENC_H

#include <stddef.h>

#include "libavcodec/avcodec.h"
#include "libavutil/hwcontext.h"

/* The codecs, as Rust numbers them. */
enum { CODEC_H264, CODEC_HEVC, CODEC_AV1 };

struct icebreak_hwenc {
    AVCodecContext* codec;
    /* VA-API's or Direct3D's device, and the frame VA-API's encoder reads, on
     * the GPU. */
    AVBufferRef* device;
    AVFrame* surface;
    /* The frame handed over: in memory, I420 for NVENC and NV12 for VA-API,
     * or wrapping a Direct3D texture. */
    AVFrame* frame;
    AVPacket* packet;
    int64_t index;
    /* AMF hands a frame back a little after taking it, and is polled for it. */
    int poll;
    /* The access unit the last frame produced, kept until Rust copies it into
     * the buffer it holds: encoding the picture again to get it into a larger
     * buffer would send a frame referencing one the receiver never got. A frame
     * is one packet, which is held by its own reference, so the unit is copied
     * once, straight into what is sent; only a frame that came out as several
     * packets is gathered into `staged`, which then holds one frame's worth. */
    AVPacket* held;
    int holding;
    unsigned char* staged;
    size_t staged_capacity;
    size_t staged_size;
};

/* Keeps FFmpeg's errors on this thread from here on, for the report. */
void icebreak_hwenc_keep_errors(void);

/* Why the last open failed: FFmpeg's error, or `code`'s name. */
void icebreak_hwenc_why(int code, char* report, size_t size);

/* The settings every codec and encoder takes: size, rate, BT.601's limited
 * range, no B-frames and a keyframe at least every 3 s. */
void icebreak_hwenc_settings(AVCodecContext* codec, unsigned codec_id, unsigned width, unsigned height, unsigned fps,
                             unsigned kbps);

/* NVENC's options, as measured on screen recordings and games. */
void icebreak_hwenc_nvenc_options(AVCodecContext* codec, unsigned codec_id, unsigned high_quality);

/* The packets the encoder's output passes through; 0, or FFmpeg's error. */
int icebreak_hwenc_packets(struct icebreak_hwenc* h);

/* Sends `frame` (a keyframe when asked) and holds what comes back; returns its
 * size, 0 when the encoder gave no frame, or a negative number. */
long icebreak_hwenc_submit(struct icebreak_hwenc* h, AVFrame* frame, int keyframe, int* is_key);

/* The stage of an encode, for icebreak_hwenc_error. */
void icebreak_hwenc_stage(const char* stage);

void icebreak_hwenc_free(struct icebreak_hwenc* h);

#endif /* ICEBREAK_HWENC_H */
