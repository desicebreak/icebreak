//! Android's entry: Rune's activity loads this library, calls
//! [`Java_dev_icebreak_IcebreakActivity_initialize`] with what only Java has,
//! then runs [`start`] when its view is ready.

use std::{
    fs::Permissions,
    mem::ManuallyDrop,
    os::unix::fs::PermissionsExt,
    path::PathBuf,
    sync::{Once, OnceLock},
};

use jni::{
    JNIEnv, JavaVM,
    objects::{GlobalRef, JClass, JIntArray, JObject, JObjectArray, JString},
    sys::jint,
};

/// The request code of the microphone's prompt, as `IcebreakActivity.MICROPHONE`.
const MICROPHONE: jint = 7101;

/// The VM and the classes Rust calls, kept from `initialize` since a class
/// can't be looked up by name from Rune's own threads or the backend's.
struct Bridge {
    vm: JavaVM,
    activity: GlobalRef,
    calls: GlobalRef,
    messages: GlobalRef,
    talks: GlobalRef,
    screen: GlobalRef,
}

/// A Kotlin class of `android/src`.
#[derive(Clone, Copy)]
pub(crate) enum Class {
    Activity,
    Calls,
    Messages,
    Talks,
    Screen,
}

static BRIDGE: OnceLock<Bridge> = OnceLock::new();

/// Runs `call` with `class` on any thread; a failure, with its Java
/// exception, is logged and gives none.
pub(crate) fn with_class<T>(
    class: Class,
    call: impl FnOnce(&mut JNIEnv<'_>, &JClass<'_>) -> jni::errors::Result<T>,
) -> Option<T> {
    let bridge = BRIDGE.get()?;
    let mut env = bridge.vm.attach_current_thread().ok()?;
    let class = match class {
        Class::Activity => &bridge.activity,
        Class::Calls => &bridge.calls,
        Class::Messages => &bridge.messages,
        Class::Talks => &bridge.talks,
        Class::Screen => &bridge.screen,
    };
    // SAFETY: the class is a global reference that lives as long as `bridge`.
    let class = unsafe { JClass::from_raw(class.as_obj().as_raw().cast()) };
    match call(&mut env, &class) {
        Ok(value) => Some(value),
        Err(error) => {
            let _ = env.exception_clear();
            tracing::warn!(%error, "Java could not be called");
            None
        }
    }
}

/// Whether the microphone may be recorded from.
pub fn microphone_granted() -> bool {
    with_class(Class::Activity, |env, class| {
        env.call_static_method(class, "microphoneGranted", "()Z", &[])?
            .z()
    })
    .unwrap_or(false)
}

/// The package that installed this copy, or nothing.
pub fn installer() -> String {
    with_class(Class::Activity, |env, class| {
        let name = env
            .call_static_method(class, "installer", "()Ljava/lang/String;", &[])?
            .l()?;
        Ok(String::from(env.get_string(&JString::from(name))?))
    })
    .unwrap_or_default()
}

/// Gives Rune's notifications the status bar's icon: they would take the
/// launcher's, which the status bar draws as a white square.
fn set_status_icon() {
    let icon = with_class(Class::Activity, |env, class| {
        env.call_static_method(class, "statusIcon", "()I", &[])?.i()
    });
    if let Some(icon) = icon {
        rune_notify::android::set_small_icon(icon);
    }
}

/// Shows the microphone's prompt.
pub fn ask_microphone() {
    let _ = with_class(Class::Activity, |env, class| {
        env.call_static_method(class, "askMicrophone", "()V", &[])
            .map(drop)
    });
}

/// Shows a page Icebreak serves over the window (`PageDialog.kt`); false
/// where the phone has no web view.
pub fn show_page(url: &str) -> bool {
    with_class(Class::Activity, |env, class| {
        let url = env.new_string(url)?;
        env.call_static_method(class, "showPage", "(Ljava/lang/String;)Z", &[(&url).into()])?
            .z()
    })
    .unwrap_or(false)
}

/// Closes the page at `url` if it still shows.
pub fn close_page(url: &str) {
    let _ = with_class(Class::Activity, |env, class| {
        let url = env.new_string(url)?;
        env.call_static_method(
            class,
            "closePage",
            "(Ljava/lang/String;)V",
            &[(&url).into()],
        )
        .map(drop)
    });
}

/// Rune calls this on the main thread once the window's view exists.
fn start() {
    icebreak_core::logging::init_to_stderr();
    set_status_icon();
    let root = match icebreak_core::default_directory() {
        Ok(root) => root,
        Err(error) => {
            tracing::error!("{error:#}");
            return;
        }
    };
    // Android makes `filesDir` 0771, and the Matrix session store takes only
    // a folder its owner alone can open.
    if let Err(error) = std::fs::set_permissions(&root, Permissions::from_mode(0o700)) {
        tracing::warn!(%error, "could not make the data folder private");
    }
    if let Err(error) = crate::run(root) {
        tracing::error!("Icebreak stopped: {error:#}");
    }
}

rune::android_main!(start);

/// `IcebreakActivity.initialize`, before Rune's own start: the data folder,
/// and the Java VM and the application's context for the audio and call
/// libraries, which can't ask Java for them later, and the activity for the
/// notifications' permission prompt.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_icebreak_IcebreakActivity_initialize<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    context: JObject<'local>,
    activity: JObject<'local>,
    files: JString<'local>,
) {
    if let Ok(files) = env.get_string(&files) {
        // Only the first start's folder counts, and it's always the same.
        let _ = icebreak_core::set_default_directory(PathBuf::from(String::from(files)));
    }
    certificate_verifier(&env, &context);
    // SAFETY: the VM is live for the process, and the activity is a local
    // reference of this call, which Rune's notifications promote to their own.
    if let Ok(vm) = env.get_java_vm() {
        unsafe {
            rune_notify::android::init(vm.get_java_vm_pointer().cast(), activity.as_raw().cast())
        };
    }
    let (Ok(vm), Ok(context)) = (env.get_java_vm(), env.new_global_ref(&context)) else {
        return;
    };
    // Looked up here, on a thread Java made, and kept for the others.
    let mut find = |name: &str| {
        env.find_class(name)
            .and_then(|class| env.new_global_ref(class))
    };
    if let (Ok(activity), Ok(calls), Ok(messages), Ok(talks), Ok(screen)) = (
        find("dev/icebreak/IcebreakActivity"),
        find("dev/icebreak/CallService"),
        find("dev/icebreak/MessageService"),
        find("dev/icebreak/Conversations"),
        find("dev/icebreak/ScreenShare"),
    ) && let Ok(vm) = env.get_java_vm()
    {
        let _ = BRIDGE.set(Bridge {
            vm,
            activity,
            calls,
            messages,
            talks,
            screen,
        });
        crate::android_screen::install();
    }
    crate::share::init(&mut env);
    // Once a process: Android can make a new activity in a running one, and
    // `ndk-context` takes the context only the first time.
    static AUDIO: Once = Once::new();
    AUDIO.call_once(|| {
        // Lives as long as the process: the libraries keep the pointers.
        let context = Box::leak(Box::new(context));
        // SAFETY: the VM and the global reference, which is never dropped, are
        // valid for as long as the process runs.
        unsafe {
            icebreak_audio::audio_io::initialize_android(
                vm.get_java_vm_pointer().cast(),
                context.as_obj().as_raw().cast(),
            );
        }
    });
}

/// Gives `rustls-platform-verifier` the application's context, so a TLS
/// connection checks the server's certificate with Android's trust store: the
/// verifier panics on the first connection without it. Its Java half,
/// `org.rustls.platformverifier`, is dexed in by `scripts/build-android`.
fn certificate_verifier(env: &JNIEnv<'_>, context: &JObject<'_>) {
    use jni_verifier::{EnvUnowned, Outcome, objects::JObject as Object};
    // SAFETY: the pointer is the live environment of this native call, and
    // the context one of its local references, which `borrowed` never frees:
    // `owned` is the reference the verifier takes.
    let outcome = unsafe {
        let mut unowned = EnvUnowned::from_raw(env.get_raw().cast());
        unowned
            .with_env(|env| -> jni_verifier::errors::Result<()> {
                let borrowed = ManuallyDrop::new(Object::from_raw(env, context.as_raw().cast()));
                let owned = env.new_local_ref(&*borrowed)?;
                rustls_platform_verifier::android::init_with_env(env, owned)
            })
            .into_outcome()
    };
    match outcome {
        Outcome::Ok(()) => {}
        Outcome::Err(error) => tracing::error!(%error, "TLS certificates can't be checked"),
        Outcome::Panic(_) => tracing::error!("TLS certificates can't be checked"),
    }
}

/// `IcebreakActivity.activityGone`: the activity is being destroyed, so
/// Rune's notifications must not keep it.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_icebreak_IcebreakActivity_activityGone<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
) {
    // SAFETY: null clears the reference, as the function says.
    unsafe { rune_notify::android::set_activity(std::ptr::null_mut()) };
}

/// `IcebreakActivity.permissionResult`: the answer to a prompt. The
/// microphone's goes to the window; the notifications' is Rune's, which asked
/// for it.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_icebreak_IcebreakActivity_permissionResult<'local>(
    mut env: JNIEnv<'local>,
    _this: JObject<'local>,
    code: jint,
    permissions: JObjectArray<'local>,
    results: JIntArray<'local>,
) {
    let mut granted = vec![0; env.get_array_length(&results).unwrap_or(0) as usize];
    if env.get_int_array_region(&results, 0, &mut granted).is_err() {
        return;
    }
    if code == MICROPHONE {
        // PERMISSION_GRANTED is 0.
        crate::phone::tell(icebreak_protocol::desktop::Heard::Microphone(
            granted.first() == Some(&0),
        ));
        return;
    }
    let count = env.get_array_length(&permissions).unwrap_or(0);
    let names: Vec<String> = (0..count)
        .filter_map(|index| {
            let name = env.get_object_array_element(&permissions, index).ok()?;
            env.get_string(&JString::from(name)).ok().map(String::from)
        })
        .collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    rune_notify::android::on_request_permissions_result(code, &names, &granted);
}
