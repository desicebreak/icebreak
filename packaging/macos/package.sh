#!/usr/bin/env bash
# Builds Icebreak.app for Intel and Apple silicon, signs it ad hoc, zips it and
# starts it once with --smoke-test:
#
#   packaging/macos/package.sh [--no-smoke-test]
#
# The zip is target/dist/macos/Icebreak-VERSION-macos-universal.zip, for the
# VERSION in Cargo.toml (scripts/set-version sets it first, as the nightly does).
#
# Needs macOS with Xcode (lipo, codesign, ditto, plutil), Rust with the
# x86_64-apple-darwin and aarch64-apple-darwin targets, nasm (x264's x86-64
# assembly; $NASM names it) and protoc ($PROTOC). Either Mac builds both
# architectures. The smoke test runs the x86_64 slice, so an Apple silicon Mac
# needs Rosetta for it.
#
# The bundle is signed ad hoc only: Apple silicon refuses to run arm64 code
# with no signature at all, but there is no Developer ID, so it isn't notarized
# and Gatekeeper quarantines the download (docs/packaging.md, macOS).
#
# Runs under macOS's own bash 3.2 and Python 3.9.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."

smoke=1
case ${1:-} in
  --no-smoke-test) smoke=0 ;;
  '') ;;
  *) echo "usage: packaging/macos/package.sh [--no-smoke-test]" >&2; exit 2 ;;
esac

version=$(sed -n 's/^version = "\(.*\)"$/\1/p' Cargo.toml | head -n1)
[ -n "$version" ] || { echo "no version in Cargo.toml" >&2; exit 1; }
export MACOSX_DEPLOYMENT_TARGET="${MACOSX_DEPLOYMENT_TARGET:-13.0}"
# The release's own build: Settings and --version call it a stable release or
# a nightly, by its version, and not a development build (src/build_info.rs).
export ICEBREAK_RELEASE=1
features=(--no-default-features --features "desktop,discord,fluxer,matrix,plugins")

# libwebrtc, the prebuilt archive webrtc-sys links, for each architecture: the
# same tag and archives as the Windows shell's (nix/flake.nix), checked here
# by hash because the build would download it unchecked.
webrtc_tag="webrtc-51ef663"
webrtc_sha256() {
  case $1 in
    x64) echo 171f1ba0866e5947e0d420ecc1c33814476e1919131b81bb87c8729d45d72127 ;;
    arm64) echo f9be49b9fee9cd1588da8a40c85bda21f5ea49c4ed82662dc889b1c919569a08 ;;
  esac
}
webrtc=$PWD/target/macos-webrtc
mkdir -p "$webrtc"
for arch in x64 arm64; do
  if [ ! -d "$webrtc/mac-$arch-release" ]; then
    archive=$webrtc/webrtc-mac-$arch-release.zip
    curl --proto '=https' --tlsv1.2 -sSfL -o "$archive" \
      "https://github.com/livekit/rust-sdks/releases/download/$webrtc_tag/webrtc-mac-$arch-release.zip"
    echo "$(webrtc_sha256 "$arch")  $archive" | shasum -a 256 -c -
    unzip -q "$archive" -d "$webrtc"
    rm "$archive"
  fi
done

for pair in x86_64-apple-darwin:x64 aarch64-apple-darwin:arm64; do
  target=${pair%%:*}
  arch=${pair##*:}
  (
    export LK_CUSTOM_WEBRTC="$webrtc/mac-$arch-release"
    # Names no folder of this machine in the binary.
    # shellcheck source=scripts/release-env
    source scripts/release-env "$target"
    cargo build --locked --release --target "$target" "${features[@]}"
  )
done

dist=target/dist/macos
app=$dist/Icebreak.app
rm -rf "$app"
mkdir -p "$app/Contents/MacOS" "$app/Contents/Resources"
# The app and the plugin helper, which the app looks for beside itself.
for program in icebreak icebreak-plugins; do
  lipo -create -output "$app/Contents/MacOS/$program" \
    "target/x86_64-apple-darwin/release/$program" \
    "target/aarch64-apple-darwin/release/$program"
  lipo "$app/Contents/MacOS/$program" -verify_arch x86_64 arm64
done
lipo -info "$app/Contents/MacOS/icebreak"
# Drawn from assets/icons/app/icon.svg by scripts/make-macos-icon.
cp assets/icons/app/icebreak.icns "$app/Contents/Resources/Icebreak.icns"

# The CFBundleShortVersionString is numbers only, as macOS wants; the
# CFBundleVersion names the nightly.
cat > "$app/Contents/Info.plist" <<PLIST
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleDevelopmentRegion</key>
    <string>en</string>
    <key>CFBundleDisplayName</key>
    <string>Icebreak</string>
    <key>CFBundleExecutable</key>
    <string>icebreak</string>
    <key>CFBundleIconFile</key>
    <string>Icebreak</string>
    <key>CFBundleIdentifier</key>
    <string>io.github.desicebreak.Icebreak</string>
    <key>CFBundleInfoDictionaryVersion</key>
    <string>6.0</string>
    <key>CFBundleName</key>
    <string>Icebreak</string>
    <key>CFBundlePackageType</key>
    <string>APPL</string>
    <key>CFBundleShortVersionString</key>
    <string>${version%%-*}</string>
    <key>CFBundleVersion</key>
    <string>${version}</string>
    <key>CFBundleURLTypes</key>
    <array>
        <dict>
            <key>CFBundleURLName</key>
            <string>Icebreak links</string>
            <key>CFBundleURLSchemes</key>
            <array>
                <string>icebreak</string>
            </array>
        </dict>
    </array>
    <key>LSApplicationCategoryType</key>
    <string>public.app-category.social-networking</string>
    <key>LSMinimumSystemVersion</key>
    <string>${MACOSX_DEPLOYMENT_TARGET}</string>
    <key>NSCameraUsageDescription</key>
    <string>Icebreak sends your camera to a Discord call when you turn it on.</string>
    <key>NSHighResolutionCapable</key>
    <true/>
    <key>NSMicrophoneUsageDescription</key>
    <string>Icebreak sends your voice to a Discord call.</string>
</dict>
</plist>
PLIST
plutil -lint "$app/Contents/Info.plist"

# The license, the dependencies' notices and where the source is. Written
# before the signature, which seals the Resources.
python3 scripts/package-macos.py \
  --resources "$app/Contents/Resources" \
  --webrtc "$webrtc/mac-x64-release" \
  --webrtc-sha256 "$(webrtc_sha256 x64)" "$(webrtc_sha256 arm64)" \
  --executable "$app/Contents/MacOS/icebreak" \
  --deployment-target "$MACOSX_DEPLOYMENT_TARGET"

# The helper first: it isn't the bundle's main executable.
codesign --force --sign - --timestamp=none "$app/Contents/MacOS/icebreak-plugins"
codesign --force --sign - --timestamp=none "$app"
codesign --verify --strict --verbose=2 "$app"

zip=$dist/Icebreak-$version-macos-universal.zip
rm -f "$zip"
# ditto keeps the bundle's permissions and signature intact, unlike zip(1).
ditto -c -k --keepParent "$app" "$zip"

if [ "$smoke" = 1 ]; then
  arch -x86_64 "$app/Contents/MacOS/icebreak" --smoke-test
fi
echo "Packaged $zip ($(du -m "$zip" | cut -f1) MiB)"
