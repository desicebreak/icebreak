//! Android's side of running in the background: `MessageService.kt`, the
//! foreground service that keeps the process and its connections, and
//! `Connectivity.kt`, which says when the network changes.

use icebreak_protocol::desktop::{
    background::{Background, Notice, Talk},
    calls::Calls,
};
use jni::{
    JNIEnv,
    objects::{JClass, JObject},
    sys::jboolean,
};

use crate::android::{Class, with_class};

pub struct AndroidBackground;

impl Background for AndroidBackground {
    fn can_keep(&self) -> bool {
        true
    }

    fn notifications_allowed(&self) -> bool {
        // The same question a call asks.
        crate::android_call::AndroidCalls.notification_allowed()
    }

    fn hidden(&self, hidden: bool) {
        icebreak_discord_api::media_policy::set_hidden(hidden);
    }

    fn keep(&self, notice: Option<&Notice>) {
        let _ = with_class(Class::Messages, |env, class| {
            let Some(notice) = notice else {
                return env
                    .call_static_method(class, "release", "()V", &[])
                    .map(drop);
            };
            let channel = env.new_string(&notice.channel)?;
            let title = env.new_string(&notice.title)?;
            let text = env.new_string(&notice.text)?;
            env.call_static_method(
                class,
                "keep",
                "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)V",
                &[(&channel).into(), (&title).into(), (&text).into()],
            )
            .map(drop)
        });
    }

    fn talk(&self, talk: &Talk) -> bool {
        crate::android_talks::show(talk)
    }

    fn talk_read(&self, room: &str) {
        crate::android_talks::read(room);
    }

    fn pump(&self) {
        let _ = with_class(Class::Messages, |env, class| {
            env.call_static_method(class, "pumpHost", "()V", &[])
                .map(drop)
        });
    }
}

/// `Connectivity.cost`: whether the default network is metered.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_icebreak_Connectivity_cost(
    _env: JNIEnv<'_>,
    _connectivity: JObject<'_>,
    restricted: jboolean,
) {
    icebreak_discord_api::media_policy::set_restricted(restricted != 0);
}

/// `Connectivity.link`: a network came, or the last one went.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_icebreak_Connectivity_link(
    _env: JNIEnv<'_>,
    _connectivity: JObject<'_>,
    online: jboolean,
) {
    if online != 0 {
        icebreak_model::link::available();
    } else {
        icebreak_model::link::lost();
    }
}

/// `MessageService.memoryShort`: Android asked a process with no activity to
/// give memory back.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_icebreak_MessageService_memoryShort(
    _env: JNIEnv<'_>,
    _class: JClass<'_>,
) {
    icebreak_memory::warn(icebreak_memory::Source::System);
}

/// `IcebreakActivity.opened`: the intent the activity started with, or was
/// given, which a tapped notification marks with its conversation.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_icebreak_IcebreakActivity_opened(
    mut env: JNIEnv<'_>,
    _activity: JObject<'_>,
    intent: JObject<'_>,
    recreated: jboolean,
) {
    // A message's notification is Icebreak's own (`android_talks.rs`), and the
    // others are Rune's.
    if let Some(room) = crate::android_talks::opened(&mut env, &intent) {
        if recreated == 0 {
            crate::phone::opened(room);
        }
        return;
    }
    // SAFETY: the intent is null or a local reference of this call's thread.
    unsafe { rune_notify::android::handle_intent(intent.as_raw().cast(), recreated != 0) };
}
