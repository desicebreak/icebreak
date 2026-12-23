/* A file's sound, decoded by libavcodec into interleaved floats. */
#include <stdlib.h>

#include "video_internal.h"

/* Opens the sound, when the file has some Icebreak can decode; without it, the
 * video plays silently. */
void icebreak_video_open_sound(struct icebreak_video *video) {
  int stream = av_find_best_stream(video->format, AVMEDIA_TYPE_AUDIO, -1, video->stream, NULL, 0);
  if (stream < 0) return;
  const AVCodecParameters *parameters = video->format->streams[stream]->codecpar;
  const AVCodec *codec = avcodec_find_decoder(parameters->codec_id);
  AVCodecContext *context = codec ? avcodec_alloc_context3(codec) : NULL;
  AVFrame *frame = av_frame_alloc();
  if (!context || !frame || avcodec_parameters_to_context(context, parameters) < 0 ||
      avcodec_open2(context, codec, NULL) < 0 || context->sample_rate <= 0 ||
      context->ch_layout.nb_channels <= 0) {
    avcodec_free_context(&context);
    av_frame_free(&frame);
    return;
  }
  video->sound_stream = stream;
  video->sound_context = context;
  video->sound_frame = frame;
  video->sample_rate = context->sample_rate;
  video->channels = context->ch_layout.nb_channels;
}

/* One sample of `frame`'s channel `channel` at `index`, as a float. */
static float sample(const AVFrame *frame, int planar, int channels, int channel, int index) {
  int at = planar ? index : index * channels + channel;
  const uint8_t *data = frame->extended_data[planar ? channel : 0];
  switch (av_get_packed_sample_fmt(frame->format)) {
    case AV_SAMPLE_FMT_U8:
      return (data[at] - 128) / 128.0f;
    case AV_SAMPLE_FMT_S16:
      return ((const int16_t *)data)[at] / 32768.0f;
    case AV_SAMPLE_FMT_S32:
      return (float)(((const int32_t *)data)[at] / 2147483648.0);
    case AV_SAMPLE_FMT_FLT:
      return ((const float *)data)[at];
    case AV_SAMPLE_FMT_DBL:
      return (float)((const double *)data)[at];
    default:
      return 0;
  }
}

/* Takes the sound decoder's next samples: 1 with some, 0 when it wants data. */
int icebreak_video_receive_sound(struct icebreak_video *video, int64_t *time_ms) {
  if (!video->sound_context) return 0;
  AVFrame *frame = video->sound_frame;
  av_frame_unref(frame);
  int received = avcodec_receive_frame(video->sound_context, frame);
  if (received == AVERROR(EAGAIN) || received == AVERROR_EOF) return 0;
  /* Sound that can't be decoded is left out. */
  if (received < 0) return 0;
  int channels = frame->ch_layout.nb_channels;
  if (channels <= 0 || frame->nb_samples <= 0 || frame->sample_rate <= 0) return 0;
  size_t needed = (size_t)frame->nb_samples * (size_t)channels * sizeof(float);
  if (video->samples_size < needed) {
    float *grown = realloc(video->samples, needed);
    if (!grown) return FAILED;
    video->samples = grown;
    video->samples_size = needed;
  }
  int planar = av_sample_fmt_is_planar(frame->format);
  for (int index = 0; index < frame->nb_samples; index++) {
    for (int channel = 0; channel < channels; channel++) {
      video->samples[index * channels + channel] = sample(frame, planar, channels, channel, index);
    }
  }
  video->sample_frames = frame->nb_samples;
  video->sample_rate = frame->sample_rate;
  video->channels = channels;
  *time_ms = icebreak_video_milliseconds(video, video->sound_stream, frame->best_effort_timestamp);
  return 1;
}
