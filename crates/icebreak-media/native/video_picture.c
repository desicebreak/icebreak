/* A decoded picture as RGBA at the size asked for, by libyuv: scaled, turned
 * as the container says, with its transparency. */
#include <stdlib.h>
#include <string.h>

#include "libavutil/pixdesc.h"
#include "libyuv/convert_argb.h"
#include "libyuv/scale.h"

#include "video_internal.h"

/* MP4/MOV camera recordings often store landscape pixels and a portrait
 * display matrix. Read plain matrix entries rather than mixing FFmpeg ABIs. */
void icebreak_video_orientation(struct icebreak_video *video, const AVCodecParameters *parameters) {
  video->xx = video->yy = 1;
  for (int index = 0; index < parameters->nb_coded_side_data; index++) {
    const AVPacketSideData *side = &parameters->coded_side_data[index];
    if (side->type != AV_PKT_DATA_DISPLAYMATRIX || side->size < 9 * sizeof(int32_t)) continue;
    int32_t matrix[9];
    memcpy(matrix, side->data, sizeof matrix);
    /* Only quarter turns and reflections, without perspective. */
    if (matrix[2] || matrix[5] || matrix[8] != (1 << 30)) return;
    int a = matrix[0], b = matrix[1], c = matrix[3], d = matrix[4];
    if (!((a == 0 && d == 0 && (b == 65536 || b == -65536) &&
           (c == 65536 || c == -65536)) ||
          (b == 0 && c == 0 && (a == 65536 || a == -65536) &&
           (d == 65536 || d == -65536)))) return;
    video->xx = a / 65536;
    video->xy = c / 65536;
    video->yx = b / 65536;
    video->yy = d / 65536;
    return;
  }
}

typedef int (*scale_8)(const uint8_t *, int, const uint8_t *, int, const uint8_t *, int, int, int,
                       uint8_t *, int, uint8_t *, int, uint8_t *, int, int, int, enum FilterMode);
typedef int (*scale_16)(const uint16_t *, int, const uint16_t *, int, const uint16_t *, int, int,
                        int, uint16_t *, int, uint16_t *, int, uint16_t *, int, int, int,
                        enum FilterMode);
typedef int (*to_argb_8)(const uint8_t *, int, const uint8_t *, int, const uint8_t *, int,
                         uint8_t *, int, const struct YuvConstants *, int, int);
typedef int (*to_argb_16)(const uint16_t *, int, const uint16_t *, int, const uint16_t *, int,
                          uint8_t *, int, const struct YuvConstants *, int, int);

/* libyuv's functions for each layout. */
static const scale_8 SCALE_8[] = {I420Scale, I422Scale, I444Scale};
static const scale_16 SCALE_16[] = {I420Scale_16, I422Scale_16, I444Scale_16};
static const to_argb_8 TO_ARGB_8[] = {I420ToARGBMatrix, I422ToARGBMatrix, I444ToARGBMatrix};
static const to_argb_16 TO_ARGB_10[] = {I010ToARGBMatrix, I210ToARGBMatrix, I410ToARGBMatrix};

/* Puts the picture's alpha, when it has one, into `rgba`, `width` by `height`. */
static int apply_alpha(struct icebreak_video *video, unsigned char *rgba, int width, int height) {
  const struct planes *planes = &video->planes;
  const uint8_t *alpha = planes->alpha;
  int stride = planes->alpha_stride;
  if (!alpha) return 0;
  if (width != planes->width || height != planes->height) {
    size_t size = (size_t)width * (size_t)height;
    if (video->scaled_alpha_size < size) {
      uint8_t *grown = realloc(video->scaled_alpha, size);
      if (!grown) return FAILED;
      video->scaled_alpha = grown;
      video->scaled_alpha_size = size;
    }
    ScalePlane(alpha, stride, planes->width, planes->height, video->scaled_alpha, width, width,
               height, kFilterBox);
    alpha = video->scaled_alpha;
    stride = width;
  }
  for (int row = 0; row < height; row++) {
    const uint8_t *from = alpha + (ptrdiff_t)row * stride;
    unsigned char *to = rgba + (ptrdiff_t)row * width * 4 + 3;
    for (int column = 0; column < width; column++) to[column * 4] = from[column];
  }
  return 0;
}

/* Writes the picture icebreak_video_next gave last into `rgba`, `width * 4`
 * bytes a row, scaled to `width` by `height`. */
static int unrotated_picture(struct icebreak_video *video, unsigned char *rgba, int width, int height) {
  const struct planes *planes = &video->planes;
  const uint8_t *y = planes->data[0], *u = planes->data[1], *v = planes->data[2];
  int y_stride = planes->stride[0], u_stride = planes->stride[1], v_stride = planes->stride[2];
  if (!y) return FAILED;
  int layout = planes->layout;
  /* A sample's bytes. libyuv counts a deeper picture's strides in samples. */
  int bytes = planes->depth > 8 ? 2 : 1;
  if (width != planes->width || height != planes->height) {
    int chroma_width = layout == LAYOUT_444 ? width : (width + 1) / 2;
    int chroma_height = layout == LAYOUT_420 ? (height + 1) / 2 : height;
    size_t luma = (size_t)width * (size_t)height * (size_t)bytes;
    size_t chroma = (size_t)chroma_width * (size_t)chroma_height * (size_t)bytes;
    if (video->scaled_size < luma + 2 * chroma) {
      uint8_t *grown = realloc(video->scaled, luma + 2 * chroma);
      if (!grown) return FAILED;
      video->scaled = grown;
      video->scaled_size = luma + 2 * chroma;
    }
    uint8_t *scaled_y = video->scaled, *scaled_u = scaled_y + luma, *scaled_v = scaled_u + chroma;
    int failed =
        bytes == 1
            ? SCALE_8[layout](y, y_stride, u, u_stride, v, v_stride, planes->width, planes->height,
                              scaled_y, width, scaled_u, chroma_width, scaled_v, chroma_width,
                              width, height, kFilterBox)
            : SCALE_16[layout]((const uint16_t *)y, y_stride / 2, (const uint16_t *)u,
                               u_stride / 2, (const uint16_t *)v, v_stride / 2, planes->width,
                               planes->height, (uint16_t *)scaled_y, width, (uint16_t *)scaled_u,
                               chroma_width, (uint16_t *)scaled_v, chroma_width, width, height,
                               kFilterBox);
    if (failed) return FAILED;
    y = scaled_y, u = scaled_u, v = scaled_v;
    y_stride = width * bytes, u_stride = chroma_width * bytes, v_stride = chroma_width * bytes;
  }
  const struct YuvConstants *matrix =
      planes->bt709 ? (planes->full_range ? &kYvuF709Constants : &kYvuH709Constants)
                    : (planes->full_range ? &kYvuJPEGConstants : &kYvuI601Constants);
  /* libyuv's ABGR is R, G, B, A in memory: its ARGB with U and V swapped. */
  if (bytes == 1) {
    if (TO_ARGB_8[layout](y, y_stride, v, v_stride, u, u_stride, rgba, width * 4, matrix, width,
                          height)) {
      return FAILED;
    }
    return apply_alpha(video, rgba, width, height);
  }
  /* icebreak_video_next gives 12-bit pictures only in 4:2:0. */
  to_argb_16 to_argb = planes->depth == 10 ? TO_ARGB_10[layout] : I012ToARGBMatrix;
  return to_argb((const uint16_t *)y, y_stride / 2, (const uint16_t *)v, v_stride / 2,
                 (const uint16_t *)u, u_stride / 2, rgba, width * 4, matrix, width, height)
             ? FAILED
             : 0;
}

/* Scale in the encoded orientation, then transform RGBA (including alpha).
 * Swapping the reported dimensions as well keeps portrait videos undistorted. */
int icebreak_video_picture(struct icebreak_video *video, unsigned char *rgba, int width, int height) {
  if (video->xx == 1 && video->yy == 1) return unrotated_picture(video, rgba, width, height);
  if (width <= 0 || height <= 0 || width > MAX_SIDE || height > MAX_SIDE) return FAILED;
  size_t size = (size_t)width * (size_t)height * 4;
  if (video->oriented_size < size) {
    uint8_t *grown = realloc(video->oriented, size);
    if (!grown) return FAILED;
    video->oriented = grown;
    video->oriented_size = size;
  }
  int source_width = video->xy ? height : width;
  int source_height = video->xy ? width : height;
  if (unrotated_picture(video, video->oriented, source_width, source_height) < 0) return FAILED;
  int offset_x = (video->xx < 0 || video->xy < 0) ? width - 1 : 0;
  int offset_y = (video->yx < 0 || video->yy < 0) ? height - 1 : 0;
  enum { TILE = 16 };
  const uint8_t *src = video->oriented;
  if (video->xy) {
    /* Quarter-turn transpose: 16x16 tiles keep strided destination writes in L1 cache. */
    for (int by = 0; by < source_height; by += TILE) {
      int y_end = by + TILE < source_height ? by + TILE : source_height;
      for (int bx = 0; bx < source_width; bx += TILE) {
        int x_end = bx + TILE < source_width ? bx + TILE : source_width;
        for (int y = by; y < y_end; y++) {
          size_t to_x = (size_t)(video->xy * y + offset_x);
          const uint8_t *src_row = src + (size_t)y * (size_t)source_width * 4;
          for (int x = bx; x < x_end; x++) {
            size_t to_y = (size_t)(video->yx * x + offset_y);
            uint32_t pixel;
            memcpy(&pixel, src_row + (size_t)x * 4, 4);
            memcpy(rgba + (to_y * (size_t)width + to_x) * 4, &pixel, 4);
          }
        }
      }
    }
  } else {
    for (int y = 0; y < source_height; y++) {
      size_t to_y = (size_t)(video->yy * y + offset_y);
      const uint8_t *src_row = src + (size_t)y * (size_t)source_width * 4;
      uint8_t *dst_row = rgba + to_y * (size_t)width * 4;
      if (video->xx > 0) {
        memcpy(dst_row, src_row, (size_t)width * 4);
      } else {
        for (int x = 0; x < source_width; x++) {
          uint32_t pixel;
          memcpy(&pixel, src_row + (size_t)x * 4, 4);
          memcpy(dst_row + (size_t)(offset_x - x) * 4, &pixel, 4);
        }
      }
    }
  }
  return 0;
}

void icebreak_video_free_picture_buffers(struct icebreak_video *video) {
  free(video->scaled);
  free(video->scaled_alpha);
  free(video->oriented);
  video->scaled = video->scaled_alpha = video->oriented = NULL;
  video->scaled_size = video->scaled_alpha_size = video->oriented_size = 0;
}
