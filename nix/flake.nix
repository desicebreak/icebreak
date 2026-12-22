{
  description = "Icebreak native desktop development environment";

  # The public cache at nix.desu.re, which holds these shells: the
  # maintainer's builder on desu builds every shell here and the root flake's
  # package each time main moves, and pushes what cache.nixos.org lacks.
  # Nix asks before it uses a flake's nixConfig; accept it (or add both lines
  # to nix.conf) and the shell downloads instead of building.
  nixConfig = {
    extra-substituters = [ "https://nix.desu.re/desu" ];
    extra-trusted-public-keys = [ "desu:hGuTEgUS2RSA7zMvzOjAqHYNV3LUs6gZGym8Lkdkcck=" ];
  };

  inputs.nixpkgs.url = "github:NixOS/nixpkgs/nixos-unstable";

  outputs = { nixpkgs, ... }: {
    devShells = nixpkgs.lib.genAttrs [ "x86_64-linux" "aarch64-linux" ] (system:
    let
      pkgs = import nixpkgs { inherit system; };
      native = import ./native.nix { inherit pkgs; };
      inherit (native) webrtc libraries runtimeLibraries;
      llvmPackages = pkgs.llvmPackages_23;
      windowsShell = arch:
        let
          sha256 = {
            x64 = "0a56a5c91b3b7b4222082b8a09388d16a802cde22d67295beb24c55700755b30";
            arm64 = "929bd9e5682549eb3d43104e59c6c561f3d429f29caefea1c227b94839e7c5b7";
          }.${arch};
          archive = pkgs.fetchurl {
            url = "https://github.com/livekit/rust-sdks/releases/download/webrtc-51ef663/webrtc-win-${arch}-release.zip";
            inherit sha256;
          };
          webrtc = pkgs.runCommand "talk-libwebrtc-windows-${arch}-51ef663" {
            nativeBuildInputs = [ pkgs.unzip ];
          } ''
            unzip -q ${archive} -d unpacked
            mv unpacked/win-${arch}-release "$out"
          '';
        in pkgs.mkShell {
          nativeBuildInputs = with pkgs; [
            rustup cargo-xwin cmake ninja protobuf python3 curl jq zip
            llvmPackages.clang llvmPackages.lld llvmPackages.llvm llvmPackages.libclang
            nasm
          ] ++ pkgs.lib.optionals (arch == "x64") [ pkgs.wineWow64Packages.stable pkgs.xvfb-run ];
          CC = "clang";
          CXX = "clang++";
          PROTOC = "${pkgs.protobuf}/bin/protoc";
          LK_CUSTOM_WEBRTC = "${webrtc}";
          ICEBREAK_WINDOWS_ARCH = arch;
          ICEBREAK_WEBRTC_ARCHIVE_HASH = sha256;
          LIBCLANG_PATH = "${llvmPackages.libclang.lib}/lib";
        };
      # The Android shell; with `emulator`, also the emulator and its x86_64
      # system image, which are a few GB more.
      androidShell = emulator:
        let
          # The SDK licence is accepted here, for this shell's packages only.
          androidPkgs = import nixpkgs {
            inherit system;
            config.android_sdk.accept_license = true;
            config.allowUnfree = true;
          };
          ndkVersion = "27.2.12479018"; # r27c
          buildToolsVersion = "35.0.0";
          sdk = androidPkgs.androidenv.composeAndroidPackages {
            platformVersions = [ "35" ];
            buildToolsVersions = [ buildToolsVersion ];
            ndkVersions = [ ndkVersion ];
            includeNDK = true;
            includeEmulator = emulator;
            includeSystemImages = emulator;
            # The plain AOSP image: Google's services alone outgrow the little memory
            # scripts/test-android gives the guest.
            systemImageTypes = [ "default" ];
            abiVersions = [ "x86_64" ];
          };
          sdkRoot = "${sdk.androidsdk}/libexec/android-sdk";
          ndkRoot = "${sdkRoot}/ndk/${ndkVersion}";
          ndkBin = "${ndkRoot}/toolchains/llvm/prebuilt/linux-x86_64/bin";
          ndkSysroot = "${ndkRoot}/toolchains/llvm/prebuilt/linux-x86_64/sysroot";
          # The oldest Android the app runs on: Rune's minimum.
          apiLevel = "26";
          # LiveKit's Android libwebrtc, one archive per ABI. webrtc-sys takes
          # one folder in LK_CUSTOM_WEBRTC, so the shell names both and
          # scripts/check-android picks the target's.
          webrtcAndroid = abi: hash:
            let
              archive = pkgs.fetchurl {
                url = "https://github.com/livekit/rust-sdks/releases/download/webrtc-51ef663/webrtc-android-${abi}-release.zip";
                inherit hash;
              };
            in pkgs.runCommand "talk-libwebrtc-android-${abi}-51ef663" {
              nativeBuildInputs = [ pkgs.unzip ];
            } ''
              unzip -q ${archive} -d unpacked
              mv unpacked/android-${abi}-release "$out"
            '';
          webrtcArm64 = webrtcAndroid "arm64" "sha256-G6CsrWdFrqMFTw3VqXJXzU0v5qx2PAAZcpkVLsOGmbo=";
          webrtcX64 = webrtcAndroid "x64" "sha256-5Q5w1ZkTZTBLvEV3JCiaOTcU5wjNXOHfqPdDdbpkMAE=";
          # The C and C++ compilers, archiver, linker and bindgen's sysroot for
          # one Rust target. The NDK's clang wrappers carry the API level.
          targetEnv = triple:
            let underscored = builtins.replaceStrings [ "-" ] [ "_" ] triple;
            in {
              "CC_${underscored}" = "${ndkBin}/${triple}${apiLevel}-clang";
              "CXX_${underscored}" = "${ndkBin}/${triple}${apiLevel}-clang++";
              "AR_${underscored}" = "${ndkBin}/llvm-ar";
              "CARGO_TARGET_${pkgs.lib.toUpper underscored}_LINKER" = "${ndkBin}/${triple}${apiLevel}-clang";
              "BINDGEN_EXTRA_CLANG_ARGS_${underscored}" = "--sysroot=${ndkSysroot} --target=${triple}${apiLevel}";
            };
        in pkgs.mkShell ({
          nativeBuildInputs = (with pkgs; [
            rustup cmake ninja protobuf python3 curl jq pkg-config
            llvmPackages.clang llvmPackages.libclang
            # Assembles x264's x86-64 code (vendor/x264-src) for the x86_64 target.
            nasm
            # What rune android build runs: Kotlin, and a JDK for keytool.
            jdk17 kotlin
          ]) ++ [ sdk.androidsdk ]
            # Runs testing/fake_discord.ts for scripts/test-android.
            ++ pkgs.lib.optionals emulator [ pkgs.bun ];
          # Build scripts and proc macros run on the host, with the host's clang.
          CC = "clang";
          CXX = "clang++";
          LIBCLANG_PATH = "${llvmPackages.libclang.lib}/lib";
          PROTOC = "${pkgs.protobuf}/bin/protoc";
          # bindgen asks this clang for its include folders. The shell's own clang
          # would answer with the host glibc's, which fails the Android build.
          CLANG_PATH = "${ndkBin}/clang";
          ANDROID_HOME = sdkRoot;
          ANDROID_SDK_ROOT = sdkRoot;
          ANDROID_NDK_HOME = ndkRoot;
          ANDROID_NDK_LATEST_HOME = ndkRoot;
          JAVA_HOME = "${pkgs.jdk17}";
          KOTLIN_HOME = "${pkgs.kotlin}";
          ICEBREAK_ANDROID_WEBRTC_AARCH64 = "${webrtcArm64}";
          ICEBREAK_ANDROID_WEBRTC_X86_64 = "${webrtcX64}";
          shellHook = ''
            # The Rust standard library of each Android target; rustup skips
            # what the toolchain already has.
            rustup target add aarch64-linux-android x86_64-linux-android >/dev/null 2>&1 ||
              echo "could not add the Android Rust targets: run rustup target add aarch64-linux-android x86_64-linux-android" >&2
            export PATH="${sdkRoot}/platform-tools:${sdkRoot}/emulator:$PATH"
            [ -t 1 ] && echo "Icebreak Android shell. Run scripts/check-android."
          '';
        } // targetEnv "aarch64-linux-android" // targetEnv "x86_64-linux-android");
    in {
      default = pkgs.mkShell ({
        nativeBuildInputs = with pkgs; [
          rustup pkg-config cmake ninja llvmPackages.clang llvmPackages.libclang
          protobuf curl jq docker-compose python3 llvmPackages.llvm
          # pasta, nftables and iproute2 isolate one voice test participant's network.
          passt nftables iproute2
          # Runs testing/fake_discord.ts, and its tests side by side.
          # bun and typescript build the bundled plugins too (scripts/build-plugins).
          bun typescript cargo-nextest
          # Reads and converts a fake environment's pictures and videos
          # (testing/fake_discord_env.ts). A host's own ffprobe can fail under
          # this shell's LD_LIBRARY_PATH, as Ubuntu's does.
          (lib.getBin ffmpeg-headless)
          # Commits, and fetches back, the repositories the plugin tests
          # install from: those tests run it, they don't link it.
          git
          # An X server with no screen, for the X11 capture tests.
          xvfb
        ] ++ pkgs.lib.optionals pkgs.stdenv.hostPlatform.isAarch64 [ llvmPackages.lld ];
        buildInputs = libraries;
        # The libraries Icebreak opens at run time, such as the Vulkan loader,
        # which no runpath names.
        LD_LIBRARY_PATH = pkgs.lib.makeLibraryPath (runtimeLibraries ++ [ pkgs.stdenv.cc.cc.lib ]);
        CC = "clang";
        CXX = "clang++";
        LIBCLANG_PATH = "${llvmPackages.libclang.lib}/lib";
        PROTOC = "${pkgs.protobuf}/bin/protoc";
        # webrtc-sys must not download binaries from inside a Nix build sandbox.
        LK_CUSTOM_WEBRTC = "${webrtc}";
        # cros-libva (icebreak-media-hw's VA-API decoders) binds libva's
        # headers and links libva and libva-drm. Named here rather than as a
        # build input, which pkg-config would find, and webrtc-sys with it.
        CROS_LIBVA_H_PATH = "${pkgs.libva.dev}/include";
        CROS_LIBVA_LIB_PATH = "${pkgs.libva.out}/lib";
        LIBRARY_PATH = "${pkgs.libva.out}/lib";
        shellHook = ''
          export LD_LIBRARY_PATH="/run/opengl-driver/lib:$LD_LIBRARY_PATH"
          # Only people see the greeting; commands run through the shell don't.
          [ -t 1 ] && echo "Icebreak dev shell. Run scripts/check --fast or cargo run --profile fast."
        '';
      } // pkgs.lib.optionalAttrs (system == "x86_64-linux") {
        # Intel's VA-API driver, for the hardware decoding tests on an Intel
        # GPU whose system has none: LIBVA_DRIVERS_PATH=$ICEBREAK_IHD_DRIVERS
        # LIBVA_DRIVER_NAME=iHD. Not on the library path: the app finds the
        # system's drivers in /run/opengl-driver/lib/dri.
        ICEBREAK_IHD_DRIVERS = "${pkgs.intel-media-driver}/lib/dri";
        # The Nix ld wrapper adds the libraries' runpath for builds run outside the shell.
        CARGO_TARGET_X86_64_UNKNOWN_LINUX_GNU_LINKER = pkgs.writeShellScript "icebreak-linker" ''
          exec ${llvmPackages.clang}/bin/clang --ld-path=${pkgs.mold}/bin/ld.mold "$@"
        '';
      });
    } // pkgs.lib.optionalAttrs (system == "x86_64-linux") {
      windows = windowsShell "x64";
      android = androidShell false;
      android-emulator = androidShell true;
      windows-arm64 = windowsShell "arm64";
    });
  };
}
