Go Live stream recordings made from `stream-h264.h264` (30 frames of
320×180 colour bars and a moving band), generated with FFmpeg:

```sh
# 320×128, its lower part: NVIDIA's VA-API driver tiles so short a
# picture's chroma in shorter blocks than its luma.
ffmpeg -v error -y -i testing/fixtures/stream-h264.h264 \
  -vf crop=320:128:0:52 -c:v libx264 -preset slow -bf 0 -g 15 \
  -x264-params aud=1 -pix_fmt yuv420p testing/fixtures/stream-h264-short.h264
```

The decoders' tests check the last picture bit for bit against FFmpeg's
software decode of it: `ffmpeg -i FILE -f rawvideo -pix_fmt nv12 -`, its
last frame's shown rows hashed with FNV-1a 64.
