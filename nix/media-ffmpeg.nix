# The file reader supplies its own I/O. Keep the existing demuxer and
# decoders together with VA-API for hardware video calls.
{ pkgs }:
pkgs.stdenv.mkDerivation {
  pname = "icebreak-ffmpeg";
  version = "9.1";
  src = pkgs.fetchurl {
    url = "https://ffmpeg.org/releases/ffmpeg-9.1.tar.xz";
    sha256 = "1a4d394ae63d190a526cd052eb4415c156b5c5e2df37efab41a7de0b8fde2433";
  };
  buildInputs = [ pkgs.libva ];
  patches = [ ./vaapi-bitrate-without-idr.patch ./vaapi-map-buffer-weak.patch ];
  nativeBuildInputs = [ pkgs.nasm pkgs.pkg-config ];
  enableParallelBuilding = true;
  dontDisableStatic = true;
  configureFlags = [
    "--disable-autodetect" "--disable-everything" "--disable-network"
    "--disable-programs" "--disable-doc" "--disable-debug" "--enable-pic"
    "--disable-avdevice" "--disable-avfilter" "--disable-swscale"
    "--enable-demuxer=aac,flac,matroska,mov,mp3,ogg,wav"
    "--enable-parser=av1,hevc,aac,flac,h264,mpegaudio,opus,vorbis,vp9"
    "--enable-swresample" "--enable-vaapi" "--enable-encoder=h264_vaapi"
    "--enable-hwaccel=h264_vaapi,hevc_vaapi,av1_vaapi,vp9_vaapi,vp8_vaapi"
    "--enable-decoder=hevc,av1,vp9,vp8,h264,aac,flac,mp3,vorbis,opus,pcm_alaw,pcm_f32le,pcm_mulaw,pcm_s16be,pcm_s16le,pcm_s24be,pcm_s24le,pcm_s32le,pcm_u8"
  ];
}
