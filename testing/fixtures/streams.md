Go Live stream recordings made from `stream-h264.h264` (30 frames of
320×180 colour bars and a moving band), generated with FFmpeg:

```sh
# 320×128, its lower part: NVIDIA's VA-API driver tiles so short a
# picture's chroma in shorter blocks than its luma.
ffmpeg -v error -y -i testing/fixtures/stream-h264.h264 \
  -vf crop=320:128:0:52 -c:v libx264 -preset slow -bf 0 -g 15 \
  -x264-params aud=1 -pix_fmt yuv420p testing/fixtures/stream-h264-short.h264

# VP9 profile 0 as a real-time sender makes it: no hidden frames.
ffmpeg -v error -y -i testing/fixtures/stream-h264.h264 \
  -c:v libvpx-vp9 -deadline realtime -cpu-used 8 -auto-alt-ref 0 \
  -lag-in-frames 0 -g 15 -b:v 400k -pix_fmt yuv420p -f ivf \
  testing/fixtures/stream-vp9.ivf
```

The decoders' tests check the last picture bit for bit against FFmpeg's
software decode of it: `ffmpeg -i FILE -f rawvideo -pix_fmt nv12 -`, its
last frame's shown rows hashed with FNV-1a 64 (`-pix_fmt p010le` for the
10-bit ones).

10-bit recordings (30 frames of 320×180), for watching HDR: eight columns,
40 pixels wide, of known 10-bit codes, the same in every frame. The PQ
columns are black, greys of 10, 100, 203, 500 and 1000 cd/m², and
BT.2020's red at 203 and green at 100; the HLG ones greys of 0, 25, 50, 75
and 100 % signal, and BT.2020's red at 75 %, green at 50 % and blue at
75 %. The H264 one is what no GPU here decodes.

```sh
# geq's expression for eight columns $1 pixels wide, of the values after it
# (chroma planes are half as wide).
columns() {
  local each=$1 out=${9} i
  shift
  for ((i = 7; i > 0; i--)); do out="if(lt(X,$((i * each))),${!i},$out)"; done
  echo "$out"
}
bars() { # "Y..." "Cb..." "Cr..."
  echo "nullsrc=s=320x180:r=30,format=yuv420p10le,geq=lum='$(columns 40 $1)':cb='$(columns 20 $2)':cr='$(columns 20 $3)'"
}
pq=$(bars "64 327 509 573 657 723 198 366" \
  "512 512 512 512 512 512 439 348" "512 512 512 512 512 512 772 303")
hlg=$(bars "64 283 502 721 940 237 361 103" \
  "512 512 512 512 512 418 351 848" "512 512 512 512 512 848 306 485")
in="-v error -y -f lavfi -i"
x265="qp=4:aud=1:bframes=0:keyint=15:min-keyint=15:repeat-headers=1:colormatrix=bt2020nc:colorprim=bt2020:range=limited:info=0"
f=testing/fixtures

ffmpeg $in "$pq" -frames:v 30 -c:v libx265 \
  -x265-params "$x265:transfer=smpte2084:hdr10=1:max-cll=1000,400" \
  -f hevc $f/stream-h265-pq.h265
ffmpeg $in "$hlg" -frames:v 30 -c:v libx265 \
  -x265-params "$x265:transfer=arib-std-b67" -f hevc $f/stream-h265-hlg.h265
# The colours are set on the frames: FFmpeg converts when they are asked of
# the encoder instead.
ffmpeg $in "$pq,setparams=color_primaries=bt2020:color_trc=smpte2084:colorspace=bt2020nc:range=tv" \
  -frames:v 30 -c:v libaom-av1 -cpu-used 8 -usage realtime -crf 4 -b:v 0 \
  -g 15 -lag-in-frames 0 -f obu $f/stream-av1-pq.obu
# VP9 carries no transfer curve: 10-bit SDR.
ffmpeg $in "$pq,setparams=colorspace=bt709:range=tv" -frames:v 30 \
  -c:v libvpx-vp9 -deadline realtime -cpu-used 8 -auto-alt-ref 0 \
  -lag-in-frames 0 -g 15 -crf 4 -b:v 0 -f ivf $f/stream-vp9-10bit.ivf
ffmpeg $in "$pq" -frames:v 30 -c:v libx264 -preset slow -bf 0 -g 15 \
  -x264-params aud=1 -pix_fmt yuv420p10le -profile:v high10 \
  -f h264 $f/stream-h264-10bit.h264
```

The same columns at 8 bits, as a shared screen is sent: greys of 16, 35, 60,
126, 180 and 235, then sRGB's red and green, BT.601 of video's range.

```sh
greys="geq=lum='$(columns 40 16 35 60 126 180 235 81 145)'"
greys+=":cb='$(columns 20 128 128 128 128 128 128 90 54)'"
greys+=":cr='$(columns 20 128 128 128 128 128 128 240 34)'"
ffmpeg $in "nullsrc=s=320x180:r=30,format=yuv420p,$greys" -frames:v 30 \
  -c:v libx264 -preset slow -qp 4 -bf 0 -g 15 -x264-params aud=1 \
  -pix_fmt yuv420p -f h264 $f/stream-h264-greys.h264
```
