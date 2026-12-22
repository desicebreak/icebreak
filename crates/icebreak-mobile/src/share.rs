//! The Rust side of `Share.kt`: Android's share sheet, photo picker and
//! camera app, which Rune shows none of there.

use std::sync::OnceLock;

use icebreak_protocol::share::Sharing;
use jni::{
    JNIEnv, JavaVM,
    objects::{GlobalRef, JClass, JObject, JObjectArray, JString, JValue},
};

/// The VM and `Share`'s class, kept since a class can't be looked up by name
/// from Rune's own threads.
struct Bridge {
    vm: JavaVM,
    class: GlobalRef,
}

static BRIDGE: OnceLock<Bridge> = OnceLock::new();

/// Looks the class up, on a thread Java made.
pub fn init(env: &mut JNIEnv<'_>) {
    let class = env
        .find_class("dev/icebreak/Share")
        .and_then(|class| env.new_global_ref(class));
    if let (Ok(class), Ok(vm)) = (class, env.get_java_vm()) {
        let _ = BRIDGE.set(Bridge { vm, class });
    }
}

/// Runs `call` with `Share`'s class on any thread; a failure is logged.
fn with_share(call: impl FnOnce(&mut JNIEnv<'_>, &JClass<'_>) -> jni::errors::Result<()>) {
    let Some(bridge) = BRIDGE.get() else {
        return;
    };
    let Ok(mut env) = bridge.vm.attach_current_thread() else {
        return;
    };
    // SAFETY: the class is a global reference that lives as long as `bridge`.
    let class = unsafe { JClass::from_raw(bridge.class.as_obj().as_raw().cast()) };
    // A frame frees the call's local references: a tokio thread stays attached.
    let result = env.with_local_frame(32, |env| call(env, &class));
    if let Err(error) = result {
        let _ = env.exception_clear();
        tracing::warn!(%error, "Share could not be called");
    }
}

/// Shows the share sheet.
pub fn send(sharing: Sharing) {
    with_share(|env, class| {
        let text = match &sharing.text {
            Some(text) => JObject::from(env.new_string(text)?),
            None => JObject::null(),
        };
        let paths = env.new_object_array(
            sharing.files.len() as i32,
            "java/lang/String",
            JObject::null(),
        )?;
        for (at, file) in sharing.files.iter().enumerate() {
            let path = env.new_string(file.to_string_lossy())?;
            env.set_object_array_element(&paths, at as i32, path)?;
        }
        env.call_static_method(
            class,
            "send",
            "(Ljava/lang/String;[Ljava/lang/String;)V",
            &[JValue::Object(&text), JValue::Object(&paths)],
        )
        .map(drop)
    });
}

/// Shows the photo picker.
pub fn pick_photos() {
    with_share(|env, class| {
        env.call_static_method(class, "pickPhotos", "()V", &[])
            .map(drop)
    });
}

/// Opens the camera app.
pub fn take_photo() {
    with_share(|env, class| {
        env.call_static_method(class, "takePhoto", "()V", &[])
            .map(drop)
    });
}

/// `Share.picked`: the files the picker or the camera gave, null when they
/// couldn't be got.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_icebreak_Share_picked<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    paths: JObjectArray<'local>,
) {
    let files = (!paths.is_null()).then(|| {
        let count = env.get_array_length(&paths).unwrap_or(0);
        (0..count)
            .filter_map(|index| {
                let path = env.get_object_array_element(&paths, index).ok()?;
                env.get_string(&JString::from(path))
                    .ok()
                    .map(|path| std::path::PathBuf::from(String::from(path)))
            })
            .collect()
    });
    crate::phone::pictures_taken(files);
}
