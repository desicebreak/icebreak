/* What decode.c and video.c give where libwebrtc's archive has no FFmpeg, as
 * Android's and iOS's have none: the same functions, with nothing to decode or
 * read. icebreak_decoder_new and icebreak_video_open fail, so the rest is never
 * reached with a decoder or a video. iOS builds decode.c too, for VP8, and
 * takes only the video functions from here (ICEBREAK_VPX_DECODER). */
#include <stddef.h>
#include <stdint.h>

struct icebreak_video;
struct icebreak_video_info;
typedef int (*icebreak_read)(void *, unsigned char *, int);
typedef int64_t (*icebreak_seek)(void *, int64_t, int);

#ifndef ICEBREAK_VPX_DECODER
struct icebreak_decoder;
struct icebreak_picture;

struct icebreak_decoder *icebreak_decoder_new(int codec, unsigned threads) {
  (void)codec;
  (void)threads;
  return NULL;
}

int icebreak_decoder_decode(struct icebreak_decoder *decoder, const unsigned char *data,
                           size_t size, struct icebreak_picture *picture) {
  (void)decoder;
  (void)data;
  (void)size;
  (void)picture;
  return -1;
}

void icebreak_decoder_free(struct icebreak_decoder *decoder) { (void)decoder; }
#endif

struct icebreak_video *icebreak_video_open(void *source, icebreak_read read, icebreak_seek seek_to,
                                         unsigned threads, int sound,
                                         struct icebreak_video_info *info) {
  (void)source;
  (void)read;
  (void)seek_to;
  (void)threads;
  (void)sound;
  (void)info;
  return NULL;
}

int icebreak_video_next(struct icebreak_video *video, int64_t *time_ms, int pictures) {
  (void)video;
  (void)time_ms;
  (void)pictures;
  return -1;
}

int icebreak_video_next_time(struct icebreak_video *video, int64_t *time_ms) {
  (void)video;
  (void)time_ms;
  return -1;
}

int icebreak_video_picture(struct icebreak_video *video, unsigned char *rgba, int width,
                          int height) {
  (void)video;
  (void)rgba;
  (void)width;
  (void)height;
  return -1;
}

const float *icebreak_video_sound(const struct icebreak_video *video, int *frames, int *rate,
                                 int *channels) {
  (void)video;
  *frames = 0;
  *rate = 0;
  *channels = 0;
  return NULL;
}

int icebreak_video_seek(struct icebreak_video *video, int64_t time_ms) {
  (void)video;
  (void)time_ms;
  return -1;
}

void icebreak_video_free(struct icebreak_video *video) { (void)video; }
