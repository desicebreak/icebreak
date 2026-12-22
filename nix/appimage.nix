# The Linux release's AppImage, before scripts/package-linux.py adds the
# licenses and packs it: nix/package.nix's binary in an AppDir, and the
# AppImage runtime that goes in front of it.
#
# The binary runs on the host's dynamic loader and glibc rather than Nix's, as
# an AppImage built on a distribution would, so the host's own GPU driver,
# Mesa or NVIDIA's, loads into it. The AppDir carries the codec libraries.
{ pkgs, icebreak }:
let
  id = "io.github.desicebreak.Icebreak";
  codecs = with pkgs; { inherit libyuv libvpx dav1d libjpeg_turbo; ffmpeg = import ./media-ffmpeg.nix { inherit pkgs; }; };
  notices = pkgs.lib.mapAttrs (name: package: pkgs.runCommand "${name}-notices" {} ''
    unpackFile ${package.src}
    mkdir -p "$out"
    find . -maxdepth 2 -type f \( -iname 'license*' -o -iname 'copying*' -o -iname 'patents*' -o -iname 'notice*' -o -iname 'README.ijg' \) -exec cp {} "$out/" \;
    test -n "$(ls "$out")"
  '') codecs;
  arch = pkgs.stdenv.hostPlatform.parsed.cpu.name;
  interpreter = {
    x86_64 = "/lib64/ld-linux-x86-64.so.2";
    aarch64 = "/lib/ld-linux-aarch64.so.1";
  }.${arch};
  # The newest glibc and libstdc++ the binary may ask for: Ubuntu 24.04's and
  # Fedora 40's. Nix builds against a newer glibc, so a nixpkgs update can
  # raise what the binary asks for, and this fails the build when it does.
  glibcFloor = "2.39";
  libstdcxxFloor = "3.4.33";
  # Libraries every desktop distribution installs, so the binary may link them.
  hostLibraries = [
    (builtins.baseNameOf interpreter) "libc.so.6" "libm.so.6" "libgcc_s.so.1" "libstdc++.so.6"
    "libglib-2.0.so.0" "libgobject-2.0.so.0" "libgio-2.0.so.0"
    "libpipewire-0.3.so.0" "libva.so.2" "libva-drm.so.2" "libpthread.so.0"
    "libpulse.so.0" "libpulse-simple.so.0" "libasound.so.2"
  ];
  # The official runtime, statically linked: it needs FUSE 3's fusermount3
  # but not libfuse, and runs with --appimage-extract-and-run without either.
  runtime = pkgs.fetchurl {
    url = "https://github.com/AppImage/type2-runtime/releases/download/20251108/runtime-${arch}";
    sha256 = {
      x86_64 = "0396xi3km1yd0z4329lbjxmv82ddc40gd0x8hca0ylcj7i28pjig";
      aarch64 = "00cbdfcf917cc6c0ff6d3347d59e0ca1f7f45a6df1a428a0d6d8a78664d87444";
    }.${arch};
  };
  # Where AppImageUpdate and the AppImage managers look for a newer release.
  updateInformation = "gh-releases-zsync|desicebreak|icebreak|latest|Icebreak-*-${arch}.AppImage.zsync";
  # What scripts/package-linux.py adds to the release's BUILD.json.
  build = builtins.toJSON {
    glibc_floor = glibcFloor;
    libstdcxx_floor = libstdcxxFloor;
    appimage_runtime = runtime.url;
    codecs = pkgs.lib.mapAttrs (_: package: package.version) codecs;
    update_information = updateInformation;
  };
in
pkgs.runCommand "icebreak-appdir-${icebreak.version}" {
  nativeBuildInputs = with pkgs; [ patchelf binutils librsvg ];
  inherit (icebreak) version;
  inherit updateInformation build;
} ''
  appdir="$out/AppDir"
  mkdir -p "$out"
  printf '%s\n' "$build" > "$out/build.json"
  mkdir -p "$appdir/usr/bin"
  # wrapProgram's wrapper sets Nix's library path; the binary itself is beside it.
  cp ${icebreak}/bin/.icebreak-wrapped "$appdir/usr/bin/icebreak"
  # The plugin system's helper: an AppDir with only the app has the feature and
  # no way to run a plugin.
  cp ${icebreak}/bin/.icebreak-plugins-wrapped "$appdir/usr/bin/icebreak-plugins"
  chmod u+w "$appdir/usr/bin/icebreak" "$appdir/usr/bin/icebreak-plugins"
  patchelf --set-interpreter ${interpreter} --remove-rpath "$appdir/usr/bin/icebreak" "$appdir/usr/bin/icebreak-plugins"

  mkdir -p "$appdir/usr/lib/icebreak"
  for file in ${pkgs.lib.getLib pkgs.libvpx}/lib/libvpx.so ${pkgs.lib.getLib pkgs.libyuv}/lib/libyuv.so \
              ${pkgs.lib.getLib pkgs.dav1d}/lib/libdav1d.so ${pkgs.lib.getLib pkgs.libjpeg_turbo}/lib/libjpeg.so; do
    soname=$(patchelf --print-soname "$file")
    test -n "$soname" || soname=$(basename "$file")
    install -m755 "$file" "$appdir/usr/lib/icebreak/$soname"
    patchelf --set-rpath '$ORIGIN' "$appdir/usr/lib/icebreak/$soname"
  done
  patchelf --set-rpath '$ORIGIN/../lib/icebreak' "$appdir/usr/bin/icebreak"
  needed=$(readelf -d "$appdir/usr/bin/icebreak" "$appdir/usr/lib/icebreak/"* | sed -n 's/.*(NEEDED).*\[\(.*\)\]/\1/p')
  for library in $needed; do
    if [ -f "$appdir/usr/lib/icebreak/$library" ]; then continue; fi
    case " ${toString hostLibraries} " in
      *" $library "*) ;;
      *) echo "icebreak links $library, which not every distribution has; bundle it or load it at runtime" >&2; exit 1 ;;
    esac
  done
  newest() {
    readelf -V "$appdir/usr/bin/icebreak" "$appdir/usr/lib/icebreak/"* | grep -o "Name: $1_[0-9.]*" | sed "s/Name: $1_//" | sort -uV | tail -1
  }
  for pair in GLIBC:${glibcFloor} GLIBCXX:${libstdcxxFloor}; do
    name=''${pair%%:*} floor=''${pair#*:} asked=$(newest "''${pair%%:*}")
    if [ "$(printf '%s\n' "$asked" "$floor" | sort -V | tail -1)" != "$floor" ]; then
      echo "icebreak asks for $name $asked, newer than the $floor the AppImage promises" >&2
      readelf --dyn-syms --wide "$appdir/usr/bin/icebreak" | grep -F "@''${name}_$asked " >&2
      exit 1
    fi
  done

  mkdir -p "$out/notices"
  ${pkgs.lib.concatStringsSep "\n" (pkgs.lib.mapAttrsToList (name: dir: "cp -r ${dir} $out/notices/${name}") notices)}
  share=${icebreak}/share
  cp -r "$share" "$appdir/usr/share"
  chmod -R u+w "$appdir/usr/share"
  ln -s usr/bin/icebreak "$appdir/AppRun"
  ln -s usr/share/applications/${id}.desktop "$appdir/${id}.desktop"
  ln -s usr/share/icons/hicolor/scalable/apps/${id}.svg "$appdir/${id}.svg"
  # File managers show .DirIcon as the AppImage's thumbnail, and want a PNG.
  rsvg-convert -w 256 -h 256 "$share/icons/hicolor/scalable/apps/${id}.svg" -o "$appdir/.DirIcon"

  # The runtime keeps a section for the update information.
  install -m755 ${runtime} "$out/runtime"
  read -r offset size < <(readelf -SW "$out/runtime" |
    sed -n 's/^ *\[ *[0-9]*\] //p' | awk '$1 == ".upd_info" { print $4, $5 }')
  [ ''${#updateInformation} -lt $((16#$size)) ] || { echo "update information too long" >&2; exit 1; }
  printf '%s' "$updateInformation" | dd of="$out/runtime" bs=1 seek=$((16#$offset)) conv=notrunc status=none
''
