/* What video.c, video_picture.c, video_sound.c and video_packets.c share. */
#ifndef ICEBREAK_VIDEO_INTERNAL_H
#define ICEBREAK_VIDEO_INTERNAL_H
#include <stddef.h>
#include <stdint.h>

#include "dav1d/dav1d.h"
#include "libavcodec/avcodec.h"
#include "libavformat/avformat.h"
#include "vpx/vp8dx.h"
#include "vpx/vpx_decoder.h"

#include "video_hevc.h"

/* NONE: a codec with no decoder here, whose packets go to the caller. */
enum { DECODER_NONE = -1, DECODER_AVCODEC, DECODER_VPX, DECODER_DAV1D, DECODER_HEVC };

/* The widest or tallest picture Icebreak decodes. A file can claim any size,
 * and each picture would take that much memory. */
enum { MAX_SIDE = 8192 };

/* What icebreak_video_next returns. */
enum { END = 0, PICTURE = 1, SOUND = 2, HELD = 3, PACKET = 4, AGAIN = 5, FAILED = -1, UNSUPPORTED = -2 };

/* The most pictures' packets, and bytes of them, held back while reading on
 * to the sound: in a file, sound can trail its pictures by a second or so. */
enum { HELD_PACKETS = 256, HELD_BYTES = 4 << 20 };

/* Reads up to `size` bytes: how many, 0 at the end of the file, or a
 * negative number to give up. */
typedef int (*icebreak_read)(void *source, uint8_t *buffer, int size);
/* Moves to `offset` as fseek does, returning the new position; with
 * AVSEEK_SIZE, returns the file's size. -1 when it can't. */
typedef int64_t (*icebreak_seek)(void *source, int64_t offset, int whence);

struct icebreak_video_info {
  int width;
  int height;
  /* -1 when the file doesn't say. */
  int64_t duration_ms;
  /* Both 0 without sound. */
  int sample_rate;
  int channels;
};

/* How far a picture's colour planes are halved: across and down, across
 * only, or not at all. */
enum { LAYOUT_420, LAYOUT_422, LAYOUT_444 };

/* A decoded picture as planes of Y, U and V, and how to read its colours.
 * Deeper than 8 bits, a sample takes two bytes. */
struct planes {
  int width;
  int height;
  int depth;
  /* A LAYOUT_ value, or -1 for one Icebreak doesn't show. */
  int layout;
  const uint8_t *data[3];
  int stride[3];
  int bt709;
  int full_range;
  /* How see-through it is, when it says: an 8-bit plane of its own size. */
  const uint8_t *alpha;
  int alpha_stride;
};

struct icebreak_video {
  void *source;
  icebreak_read read;
  icebreak_seek seek;
  AVIOContext *io;
  AVFormatContext *format;
  AVPacket *packet;
  /* Where times start, in AV_TIME_BASE units. */
  int64_t start;
  int stream;
  int decoder;
  AVCodecContext *context;
  AVFrame *frame;
#ifdef ICEBREAK_FILE_HEVC
  struct icebreak_file_hevc *hevc;
#endif
  vpx_codec_ctx_t vpx;
  int vpx_ready;
  vpx_codec_iter_t vpx_iter;
  int64_t vpx_pts;
  /* A WebM's transparency is a second video, packet by packet alongside the
   * first, whose brightness is the picture's alpha. */
  vpx_codec_iface_t *vpx_codec;
  vpx_codec_ctx_t vpx_alpha;
  int vpx_alpha_ready;
  vpx_codec_iter_t vpx_alpha_iter;
  int vpx_alpha_fresh;
  Dav1dContext *dav1d;
  Dav1dData dav1d_pending;
  Dav1dPicture dav1d_picture;
  int dav1d_holds;
  /* The picture icebreak_video_next gave last. */
  struct planes planes;
  int sound_stream;
  AVCodecContext *sound_context;
  /* The rate and channels of the samples below; a decoder may change them
   * from frame to frame, whatever the file said at the start. */
  int sample_rate;
  int channels;
  AVFrame *sound_frame;
  /* The sound icebreak_video_next gave last, as interleaved floats. */
  float *samples;
  size_t samples_size;
  int sample_frames;
  /* Pictures' packets read ahead of the sound, oldest at `held_first`. */
  AVPacket *held[HELD_PACKETS];
  int held_first;
  int held_count;
  size_t held_bytes;
  /* The demuxer reached the end, and the sound's decoder was told. */
  int read_all;
  /* The picture decoder was told too. */
  int sent_all;
  /* Planes scaled to the size asked for. */
  uint8_t *scaled;
  size_t scaled_size;
  /* The alpha plane scaled to the size asked for. */
  uint8_t *scaled_alpha;
  size_t scaled_alpha_size;
  /* How many pictures' packets were read since the last keyframe's,
   * itself included. */
  int since_key;
  /* The caller decodes: icebreak_video_next gives pictures' packets. */
  int packets;
  /* From the next keyframe's packet, the caller decodes. */
  int switching;
  /* The CPU's decoder is giving out what it holds before the switch. */
  int draining;
  int drain_tries;
  /* The keyframe's packet waiting for that, in `keyframe`. */
  AVPacket *keyframe;
  int has_keyframe;
  /* What the pictures' decoder was opened with, to open it again. */
  unsigned threads;
  /* Orthogonal display matrix, applied after colour conversion. */
  int xx, xy, yx, yy;
  uint8_t *oriented;
  size_t oriented_size;
};

/* video.c */
int icebreak_video_open_decoder(struct icebreak_video *video, const AVCodecParameters *parameters,
                                unsigned threads);
void icebreak_video_close_decoder(struct icebreak_video *video);
/* Reads the file's next packet into `packet`: 1 with the pictures', 0 after
 * handing the sound's to its decoder or at the end, or FAILED. */
int icebreak_video_demux(struct icebreak_video *video, AVPacket *packet);
/* Moves the oldest held packet into `packet`, when there's one. */
int icebreak_video_take_held(struct icebreak_video *video, AVPacket *packet);
void icebreak_video_drop_held(struct icebreak_video *video);

/* video_picture.c */
void icebreak_video_orientation(struct icebreak_video *video, const AVCodecParameters *parameters);
void icebreak_video_free_picture_buffers(struct icebreak_video *video);

/* video_sound.c */
void icebreak_video_open_sound(struct icebreak_video *video);
int icebreak_video_receive_sound(struct icebreak_video *video, int64_t *time_ms);

/* video_packets.c */
/* Whether a packet just taken for the CPU's decoder starts the switch to the
 * caller's: it's a keyframe's, held back until that decoder is drained. */
int icebreak_video_switch_at(struct icebreak_video *video, AVPacket *packet);
/* With the drain done, the caller decodes from here on. */
void icebreak_video_switched(struct icebreak_video *video);
/* The next picture's packet for the caller: PACKET, END, AGAIN after other
 * packets, or FAILED. */
int icebreak_video_next_packet(struct icebreak_video *video);
/* A move lets go of a keyframe's packet waiting. */
void icebreak_video_drop_keyframe(struct icebreak_video *video);
int64_t icebreak_video_milliseconds(const struct icebreak_video *video, int stream, int64_t pts);

#endif
