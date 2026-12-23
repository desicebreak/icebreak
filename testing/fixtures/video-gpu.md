Video files for the GPU's decoder, 320×180 at 25 frames a second for two
seconds, generated with FFmpeg 8 or later (libx264, libx265, SVT-AV1,
libvpx) from the repository's root:

```sh
src='testsrc2=size=320x180:rate=25:duration=2'
x='ffmpeg -v error -y -f lavfi'

# Reordered as far as the codec goes: 16 references, B pyramids, one keyframe.
$x -i "$src" -c:v libx264 -preset medium -crf 34 -x264-params ref=16:bframes=8:b-pyramid=normal \
  -pix_fmt yuv420p -movflags +faststart testing/fixtures/video-h264-reordered.mp4

# A keyframe each half second, for moving about.
$x -i "$src" -c:v libx264 -preset medium -crf 34 -g 12 -keyint_min 12 -sc_threshold 0 \
  -pix_fmt yuv420p -movflags +faststart testing/fixtures/video-h264-keyframes.mp4

$x -i "$src" -c:v libx265 -preset fast -crf 34 -x265-params log-level=error:pools=1:bframes=4:ref=4 \
  -pix_fmt yuv420p -tag:v hvc1 -movflags +faststart testing/fixtures/video-hevc-reordered.mp4
$x -i "$src" -c:v libx265 -preset fast -crf 34 -x265-params log-level=error:pools=1:bframes=4 \
  -pix_fmt yuv420p10le -tag:v hvc1 -movflags +faststart testing/fixtures/video-hevc-10bit-reordered.mp4
$x -i "$src" -c:v libsvtav1 -preset 8 -crf 45 -pix_fmt yuv420p \
  -movflags +faststart testing/fixtures/video-av1.mp4
$x -i "$src" -c:v libvpx -b:v 150k -auto-alt-ref 1 -lag-in-frames 16 -pix_fmt yuv420p \
  testing/fixtures/video-vp8.webm

# Four flat colours, (192,0,0), (0,192,0), (0,0,192) and grey 128, in the
# three matrices and ranges files come in, tagged as such.
colours="color=c=0xC00000:s=160x90:r=25:d=1[a];color=c=0x00C000:s=160x90:r=25:d=1[b];\
color=c=0x0000C0:s=160x90:r=25:d=1[c];color=c=0x808080:s=160x90:r=25:d=1[d];\
[a][b][c][d]xstack=inputs=4:layout=0_0|160_0|0_90|160_90,format=gbrp"
colour() { # name matrix range primaries transfer
  ffmpeg -v error -y -filter_complex \
    "$colours,scale=out_color_matrix=$2:out_range=$3,format=yuv420p,setparams=range=$3:colorspace=$2:color_primaries=$4:color_trc=$5[v]" \
    -map '[v]' -c:v libx264 -preset medium -crf 12 -movflags +faststart \
    "testing/fixtures/video-colours-$1.mp4"
}
colour bt601 smpte170m tv smpte170m smpte170m
colour bt709 bt709 tv bt709 bt709
colour full bt709 pc bt709 bt709
```
