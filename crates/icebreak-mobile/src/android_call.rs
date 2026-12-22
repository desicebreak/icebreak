//! Android's side of a call: `CallService.kt`, the foreground service that
//! shows its notification, holds its locks and runs its audio
//! (`CallAudio.kt`). It exists only while there's a call, and nothing here
//! runs or polls outside one.

use std::{
    sync::{Condvar, Mutex, MutexGuard, PoisonError},
    thread,
    time::Duration,
};

use icebreak_protocol::desktop::{
    Heard,
    calls::{Ask, Call, Calls, Route, RouteKind, Routes},
};
use icebreak_text::i18n::tr;
use jni::{
    JNIEnv,
    objects::{JClass, JIntArray, JObject, JObjectArray, JString, JValue},
    sys::jint,
};

use crate::{
    android::{Class, with_class},
    call_state::{CallState, Press},
};

static STATE: Mutex<CallState> = Mutex::new(CallState::new());
/// Told when the call in [`STATE`] is over.
static OVER: Condvar = Condvar::new();

/// The longest the activity's teardown waits for its call to be left.
const LEAVE_WAIT: Duration = Duration::from_secs(2);
/// The network is told of leaving by another task, which the teardown right
/// after would otherwise cancel before it has written.
const LEAVE_SEND: Duration = Duration::from_millis(200);

fn state() -> MutexGuard<'static, CallState> {
    STATE.lock().unwrap_or_else(PoisonError::into_inner)
}

pub struct AndroidCalls;

impl Calls for AndroidCalls {
    fn changed(&self, call: Option<&Call>, ask: &Ask) {
        state().changed(call, ask);
        if call.is_none() {
            OVER.notify_all();
        }
        crate::voice_streams::in_call(call.is_some());
        match call {
            Some(call) => show(call),
            None => end(),
        }
    }

    fn routes(&self) -> Routes {
        state().routes.clone()
    }

    fn choose_route(&self, id: i32) {
        let _ = with_class(Class::Calls, |env, class| {
            env.call_static_method(class, "choose", "(I)V", &[JValue::Int(id)])
                .map(drop)
        });
    }

    fn notification_allowed(&self) -> bool {
        with_class(Class::Calls, |env, class| {
            env.call_static_method(class, "notificationsAllowed", "()Z", &[])?
                .z()
        })
        .unwrap_or(true)
    }
}

/// What the call is doing, as the notification says it.
fn status(call: &Call) -> &'static str {
    if !call.connected {
        tr("Connecting...")
    } else if call.deafened {
        tr("Deafened")
    } else if call.muted {
        tr("Muted")
    } else {
        tr("Voice connected")
    }
}

fn show(call: &Call) {
    let labels = [
        tr("Calls"),
        if call.muted { tr("Unmute") } else { tr("Mute") },
        tr("Leave"),
    ];
    let _ = with_class(Class::Calls, |env, class| {
        let words =
            env.new_object_array(labels.len() as i32, "java/lang/String", JObject::null())?;
        for (index, label) in labels.iter().enumerate() {
            let label = env.new_string(label)?;
            env.set_object_array_element(&words, index as i32, label)?;
        }
        let name = env.new_string(&call.name)?;
        let doing = env.new_string(status(call))?;
        env.call_static_method(
            class,
            "show",
            "(Ljava/lang/String;Ljava/lang/String;ZZ[Ljava/lang/String;)V",
            &[
                JValue::Object(&name),
                JValue::Object(&doing),
                JValue::Bool(call.muted.into()),
                JValue::Bool(call.connected.into()),
                JValue::Object(&words),
            ],
        )
        .map(drop)
    });
}

fn end() {
    let _ = with_class(Class::Calls, |env, class| {
        env.call_static_method(class, "end", "()V", &[]).map(drop)
    });
}

/// `CallService.callAction`: a button of the notification, or audio focus.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_icebreak_CallService_callAction<'local>(
    _env: JNIEnv<'local>,
    _class: JClass<'local>,
    code: jint,
) {
    // Bound first, so the state is unlocked while the backend is asked.
    let asked = Press::from_code(code).and_then(|press| state().press(press));
    if let Some((ask, command)) = asked {
        ask(command);
    }
}

/// `IcebreakActivity.hangUp`: the window goes with its activity, and the
/// backend that carries the call with the window, so the call is left while
/// there's still something to say so. This waits on the main thread, which
/// neither the backend nor what tells of the call needs.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_icebreak_IcebreakActivity_hangUp<'local>(
    _env: JNIEnv<'local>,
    _this: JObject<'local>,
) {
    let asked = state().press(Press::Leave);
    let Some((ask, command)) = asked else {
        return;
    };
    ask(command);
    let (state, waited) = OVER
        .wait_timeout_while(state(), LEAVE_WAIT, |state| state.in_call())
        .unwrap_or_else(PoisonError::into_inner);
    drop(state);
    if !waited.timed_out() {
        thread::sleep(LEAVE_SEND);
    }
}

/// `CallService.callRoutes`: where the call can be heard, and where it is.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_icebreak_CallService_callRoutes<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    ids: JIntArray<'local>,
    kinds: JIntArray<'local>,
    names: JObjectArray<'local>,
    current: jint,
) {
    match routes(&mut env, &ids, &kinds, &names) {
        Ok(all) => {
            state().routes = Routes {
                current: Some(current),
                all,
            };
            crate::phone::tell(Heard::CallAudio);
        }
        Err(error) => tracing::warn!(%error, "the call's audio routes could not be read"),
    }
}

fn routes(
    env: &mut JNIEnv<'_>,
    ids: &JIntArray<'_>,
    kinds: &JIntArray<'_>,
    names: &JObjectArray<'_>,
) -> jni::errors::Result<Vec<Route>> {
    let count = env.get_array_length(ids)? as usize;
    let (mut id, mut kind) = (vec![0; count], vec![0; count]);
    env.get_int_array_region(ids, 0, &mut id)?;
    env.get_int_array_region(kinds, 0, &mut kind)?;
    let mut routes = Vec::with_capacity(count);
    for index in 0..count {
        let name = env.get_object_array_element(names, index as i32)?;
        let name = env.get_string(&JString::from(name))?.into();
        routes.push(Route {
            id: id[index],
            // As `CallAudio.kt` numbers them.
            kind: match kind[index] {
                0 => RouteKind::Earpiece,
                2 => RouteKind::Bluetooth,
                3 => RouteKind::Headset,
                _ => RouteKind::Speaker,
            },
            name,
        });
    }
    Ok(routes)
}
