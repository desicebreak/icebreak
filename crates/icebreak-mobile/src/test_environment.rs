//! Points a test build at testing/fake_fluxer.ts (scripts/test-android): the
//! intent's extra of this name becomes the environment variable, which the
//! Fluxer network reads as on the desktop. Only a debuggable APK, which
//! `scripts/build-android --test` alone makes, takes it. The activity does the
//! same for the fake Discord's variables.

use jni::{
    JNIEnv,
    objects::{JObject, JString},
};

const NAME: &str = "ICEBREAK_FLUXER_TEST_SERVER";
/// `ApplicationInfo.FLAG_DEBUGGABLE`.
const DEBUGGABLE: i32 = 2;

/// Takes `activity`'s test extra into the environment.
pub fn apply(env: &mut JNIEnv<'_>, activity: &JObject<'_>) {
    if let Err(error) = read(env, activity) {
        let _ = env.exception_clear();
        tracing::warn!(%error, "could not read the test environment");
    }
}

fn read(env: &mut JNIEnv<'_>, activity: &JObject<'_>) -> jni::errors::Result<()> {
    let info = env
        .call_method(
            activity,
            "getApplicationInfo",
            "()Landroid/content/pm/ApplicationInfo;",
            &[],
        )?
        .l()?;
    if env.get_field(&info, "flags", "I")?.i()? & DEBUGGABLE == 0 {
        return Ok(());
    }
    let intent = env
        .call_method(activity, "getIntent", "()Landroid/content/Intent;", &[])?
        .l()?;
    if intent.is_null() {
        return Ok(());
    }
    let name = env.new_string(NAME)?;
    let extra = env
        .call_method(
            &intent,
            "getStringExtra",
            "(Ljava/lang/String;)Ljava/lang/String;",
            &[(&name).into()],
        )?
        .l()?;
    if extra.is_null() {
        return Ok(());
    }
    let value = String::from(env.get_string(&JString::from(extra))?);
    // SAFETY: Android starts the activity on its main thread before Rune
    // starts, and nothing of Icebreak's reads the environment yet.
    unsafe { std::env::set_var(NAME, value) };
    Ok(())
}
