//! Android's side of a shared screen: `ScreenShare.kt`, which shows the
//! system's dialog, has the screen drawn onto the encoder's surface and records
//! the other apps. The share itself is `icebreak-media`'s
//! (`stream_worker/android_share.rs`), and nothing here runs outside one.

use std::sync::{Mutex, PoisonError, mpsc::Sender};

use icebreak_media::stream_worker::{Screen, ScreenHeard, Surface, set_screen};
use jni::{
    JNIEnv,
    objects::{JByteBuffer, JClass, JObject, JValue},
    sys::jint,
};

use crate::android::{Class, with_class};

/// Who hears of the screen last asked for.
static HEARD: Mutex<Option<Sender<ScreenHeard>>> = Mutex::new(None);

struct AndroidScreen;

/// Lets a call share this phone's screen and what its apps play.
pub fn install() {
    set_screen(&AndroidScreen);
    icebreak_audio::audio_io::set_screen_sound(|wanted| {
        with_class(Class::Screen, |env, class| {
            env.call_static_method(class, "hear", "(Z)Z", &[JValue::Bool(wanted.into())])?
                .z()
        })
        .unwrap_or(false)
    });
}

fn call(method: &str) {
    let _ = with_class(Class::Screen, |env, class| {
        env.call_static_method(class, method, "()V", &[]).map(drop)
    });
}

fn heard_by(next: Option<Sender<ScreenHeard>>) {
    *HEARD.lock().unwrap_or_else(PoisonError::into_inner) = next;
}

impl Screen for AndroidScreen {
    fn ask(&self, heard: Sender<ScreenHeard>) {
        heard_by(Some(heard));
        call("ask");
    }

    fn draw(&self, surface: &Surface, (width, height): (u32, u32)) {
        let _ = with_class(Class::Screen, |env, class| {
            // SAFETY: the environment is this thread's, and the reference is a
            // new local one, which the object takes.
            let surface =
                unsafe { JObject::from_raw(surface.to_surface(env.get_raw().cast()).cast()) };
            let surface = env.auto_local(surface);
            env.call_static_method(
                class,
                "draw",
                "(Landroid/view/Surface;II)V",
                &[
                    JValue::Object(&surface),
                    JValue::Int(width as i32),
                    JValue::Int(height as i32),
                ],
            )
            .map(drop)
        });
    }

    fn redraw(&self) {
        call("redraw");
    }

    fn stop(&self) {
        heard_by(None);
        call("stop");
    }
}

/// `ScreenShare.said`: what became of the screen, and its size.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_icebreak_ScreenShare_said<'local>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
    what: jint,
    width: jint,
    height: jint,
) {
    let (width, height) = (width.max(0) as u32, height.max(0) as u32);
    // As `ScreenShare.kt` numbers them.
    let heard = match what {
        0 => ScreenHeard::Allowed(width, height),
        1 => ScreenHeard::Refused,
        3 => ScreenHeard::Size(width, height),
        4 => ScreenHeard::Ended,
        _ => ScreenHeard::Failed,
    };
    if let Some(to) = &*HEARD.lock().unwrap_or_else(PoisonError::into_inner) {
        // A share that has just ended hears nothing.
        let _ = to.send(heard);
    }
}

/// `ScreenShare.heard`: what the other apps played, `bytes` of `chunk`.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_icebreak_ScreenShare_heard<'local>(
    env: JNIEnv<'local>,
    _class: JClass<'local>,
    chunk: JByteBuffer<'local>,
    bytes: jint,
) {
    let (Ok(at), Ok(capacity)) = (
        env.get_direct_buffer_address(&chunk),
        env.get_direct_buffer_capacity(&chunk),
    ) else {
        return;
    };
    let samples = at.cast::<f32>();
    if !samples.is_aligned() {
        return;
    }
    let count = usize::try_from(bytes).unwrap_or(0).min(capacity) / size_of::<f32>();
    // SAFETY: the buffer is Java's until this returns, holds at least `count`
    // floats in this machine's order, and is aligned for them.
    icebreak_audio::audio_io::screen_sound(unsafe { std::slice::from_raw_parts(samples, count) });
}
