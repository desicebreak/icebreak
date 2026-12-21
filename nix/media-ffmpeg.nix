# The file reader supplies its own I/O. Keep the existing demuxer and
# decoder set without pulling in FFmpeg's players, network or GPU backends.
{ pkgs }:
pkgs.stdenv.mkDerivation {
  pname = "icebreak-ffmpeg";
  inherit (pkgs.ffmpeg-headless) version src;
  nativeBuildInputs = [ pkgs.nasm pkgs.pkg-config ];
  enableParallelBuilding = true;
  dontDisableStatic = true;
  configureFlags = [
    "--disable-autodetect" "--disable-everything" "--disable-network"
    "--disable-programs" "--disable-doc" "--disable-debug" "--enable-pic"
    "--disable-avdevice" "--disable-avfilter" "--disable-swscale"
    "--enable-demuxer=aac,flac,matroska,mov,mp3,ogg,wav"
    "--enable-parser=aac,flac,h264,mpegaudio,opus,vorbis,vp9"
    "--enable-swresample"
    "--enable-decoder=h264,aac,flac,mp3,vorbis,opus,pcm_alaw,pcm_f32le,pcm_mulaw,pcm_s16be,pcm_s16le,pcm_s24be,pcm_s24le,pcm_s32le,pcm_u8"
  ];
}
