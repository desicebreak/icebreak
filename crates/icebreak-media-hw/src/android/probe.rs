//! Which codecs this phone decodes in hardware: its own list, Java's
//! `MediaCodecList`, which says of each decoder whether it's accelerated.

use std::sync::OnceLock;

use anyhow::{Context, Result};
use jni::{
    JNIEnv, JavaVM,
    objects::{JObject, JObjectArray, JString, JValue},
};
use ndk::media::media_codec::MediaCodec;

use crate::{Capabilities, Support, VideoCodec};

/// What the Stream tab and the log call the API.
pub const ENGINE: &str = "MediaCodec";

/// The environment variable that has video decode on Android's own software
/// decoders. Android's emulator has no hardware ones, so
/// `scripts/test-android` sets it on its test APK, and nothing else
/// does.
pub const SOFTWARE: &str = "ICEBREAK_ANDROID_SOFTWARE_VIDEO";

/// Which decoders may be taken.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Choice {
    /// The hardware ones the phone lists.
    Hardware,
    /// Android's own software ones: for tests on the emulator.
    Software,
}

impl Choice {
    /// [`Self::Hardware`], unless [`SOFTWARE`] is set.
    pub fn from_env() -> Self {
        if std::env::var_os(SOFTWARE).is_some() {
            Self::Software
        } else {
            Self::Hardware
        }
    }
}

/// `codec`'s MIME type, as Android names it.
pub fn mime(codec: VideoCodec) -> &'static str {
    match codec {
        VideoCodec::H264 => "video/avc",
        VideoCodec::H265 => "video/hevc",
        VideoCodec::Av1 => "video/av01",
        VideoCodec::Vp9 => "video/x-vnd.on2.vp9",
        VideoCodec::Vp8 => "video/x-vnd.on2.vp8",
    }
}

/// The codecs a `choice` of decoders takes.
pub fn capabilities(choice: Choice) -> Capabilities {
    let mut capabilities = Capabilities {
        gpu: ENGINE.to_owned(),
        ..Capabilities::default()
    };
    for codec in VideoCodec::ALL {
        let decode = match choice {
            Choice::Hardware => hardware(codec).is_some(),
            Choice::Software => software(codec).is_some(),
        };
        *capabilities.support_mut(codec) = Support {
            decode,
            encode: false,
        };
    }
    capabilities
}

/// A new decoder for `codec`, and the name to call it by.
pub(super) fn create(codec: VideoCodec, choice: Choice) -> Result<(MediaCodec, String)> {
    match choice {
        Choice::Hardware => {
            let name = hardware(codec).context("this phone has no hardware decoder for it")?;
            let decoder = MediaCodec::from_codec_name(name)
                .with_context(|| format!("could not open {name}"))?;
            Ok((decoder, format!("{ENGINE} ({name})")))
        }
        Choice::Software => {
            let decoder = software(codec).context("this phone has no decoder for it")?;
            Ok((decoder, format!("{ENGINE} (software)")))
        }
    }
}

/// Android's own software decoder for `codec`, or where it has none by that
/// name, the first the phone offers.
fn software(codec: VideoCodec) -> Option<MediaCodec> {
    let name = match codec {
        VideoCodec::H264 => "c2.android.avc.decoder",
        VideoCodec::H265 => "c2.android.hevc.decoder",
        VideoCodec::Av1 => "c2.android.av1.decoder",
        VideoCodec::Vp9 => "c2.android.vp9.decoder",
        VideoCodec::Vp8 => "c2.android.vp8.decoder",
    };
    MediaCodec::from_codec_name(name).or_else(|| MediaCodec::from_decoder_type(mime(codec)))
}

/// The name of the phone's first hardware decoder for `codec`.
fn hardware(codec: VideoCodec) -> Option<&'static str> {
    // Each entry is a MIME type and a hardware decoder of it.
    static LISTED: OnceLock<Vec<(String, String)>> = OnceLock::new();
    let listed = match LISTED.get() {
        Some(listed) => listed,
        None => {
            let listed = list()
                .inspect_err(|error| {
                    tracing::warn!(error = %error, "could not list the phone's decoders");
                })
                .ok()?;
            LISTED.get_or_init(|| listed)
        }
    };
    let wanted = mime(codec);
    listed
        .iter()
        .find(|(mime, _)| mime.eq_ignore_ascii_case(wanted))
        .map(|(_, name)| name.as_str())
}

/// The phone's hardware decoders, in its order of preference.
fn list() -> Result<Vec<(String, String)>> {
    let context = ndk_context::android_context();
    // SAFETY: the app gave `ndk-context` its VM, which lives as long as the
    // process.
    let vm = unsafe { JavaVM::from_raw(context.vm().cast()) }.context("no Java VM")?;
    let mut env = vm.attach_current_thread()?;
    let infos = env.with_local_frame(8, |env| -> jni::errors::Result<_> {
        let class = env.find_class("android/media/MediaCodecList")?;
        // REGULAR_CODECS: the ones for ordinary playback.
        let list = env.new_object(class, "(I)V", &[JValue::Int(0)])?;
        let infos = env
            .call_method(
                &list,
                "getCodecInfos",
                "()[Landroid/media/MediaCodecInfo;",
                &[],
            )?
            .l()?;
        env.new_global_ref(infos)
    })?;
    let infos = <&JObjectArray<'_>>::from(infos.as_obj());
    let mut listed = vec![];
    for index in 0..env.get_array_length(infos)? {
        env.with_local_frame(32, |env| -> jni::errors::Result<_> {
            let info = env.get_object_array_element(infos, index)?;
            if env.call_method(&info, "isEncoder", "()Z", &[])?.z()? {
                return Ok(());
            }
            let name = env
                .call_method(&info, "getName", "()Ljava/lang/String;", &[])?
                .l()?;
            let name = string(env, name)?;
            // A secure decoder's output can't be read back to draw.
            if name.ends_with(".secure") || !accelerated(env, &info, &name)? {
                return Ok(());
            }
            let types = env
                .call_method(&info, "getSupportedTypes", "()[Ljava/lang/String;", &[])?
                .l()?;
            let types = JObjectArray::from(types);
            for at in 0..env.get_array_length(&types)? {
                let mime = env.get_object_array_element(&types, at)?;
                listed.push((string(env, mime)?, name.clone()));
            }
            Ok(())
        })?;
    }
    Ok(listed)
}

fn string(env: &mut JNIEnv<'_>, object: JObject<'_>) -> jni::errors::Result<String> {
    let object = JString::from(object);
    Ok(env.get_string(&object)?.into())
}

/// Whether the decoder `info` describes runs on hardware: what Android 10
/// and later say, and before that any but Google's and Android's own, which
/// are software.
fn accelerated(env: &mut JNIEnv<'_>, info: &JObject<'_>, name: &str) -> jni::errors::Result<bool> {
    match env.call_method(info, "isHardwareAccelerated", "()Z", &[]) {
        Ok(answer) => answer.z(),
        Err(_) => {
            env.exception_clear()?;
            let name = name.to_ascii_lowercase();
            Ok(!name.starts_with("omx.google.") && !name.starts_with("c2.android."))
        }
    }
}
