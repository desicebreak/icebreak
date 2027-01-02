//! Android's notifications of messages (`Conversations.kt`): one for each
//! conversation, which answers it and marks it read where it is.

use icebreak_protocol::desktop::{Heard, background::Talk};
use jni::{
    JNIEnv,
    objects::{JClass, JObject, JString, JValue},
    sys::jboolean,
};

use crate::{
    android::{Class, with_class},
    phone,
};

/// The extra a notification's intent names its conversation in, as
/// `Conversations.ROOM`.
const ROOM: &str = "dev.icebreak.talk.ROOM";

pub fn show(talk: &Talk) -> bool {
    let (width, pixels) = talk.picture.as_ref().map_or((0, Vec::new()), |picture| {
        let argb = |p: &[u8; 4]| i32::from_be_bytes([p[3], p[0], p[1], p[2]]);
        let rgba = picture.rgba.straight_rgba();
        let pixels = rgba.as_chunks::<4>().0.iter().map(argb).collect();
        (picture.width as i32, pixels)
    });
    let words = [
        &talk.words.channel,
        &talk.words.quiet_channel,
        &talk.words.reply,
        &talk.words.read,
        &talk.words.you,
        &talk.words.unsent,
    ];
    with_class(Class::Talks, |env, class| {
        let told = env.new_object_array(words.len() as i32, "java/lang/String", JObject::null())?;
        for (index, word) in words.iter().enumerate() {
            let word = env.new_string(word)?;
            env.set_object_array_element(&told, index as i32, word)?;
        }
        let picture = env.new_int_array(pixels.len() as i32)?;
        env.set_int_array_region(&picture, 0, &pixels)?;
        let room = env.new_string(&talk.room)?;
        let author = env.new_string(&talk.author)?;
        let place = env.new_string(talk.place.as_deref().unwrap_or_default())?;
        let body = env.new_string(&talk.body)?;
        env.call_static_method(
            class,
            "show",
            "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;[IIZ[Ljava/lang/String;)V",
            &[
                JValue::Object(&room),
                JValue::Object(&author),
                JValue::Object(&place),
                JValue::Object(&body),
                JValue::Object(&picture),
                JValue::Int(width),
                JValue::Bool(talk.quiet.into()),
                JValue::Object(&told),
            ],
        )
        .map(drop)
    })
    .is_some()
}

pub fn read(room: &str) {
    let _ = with_class(Class::Talks, |env, class| {
        let room = env.new_string(room)?;
        env.call_static_method(
            class,
            "read",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&room)],
        )
        .map(drop)
    });
}

/// The conversation of the notification that gave `intent`, once: an activity
/// made again is given the same intent.
pub fn opened(env: &mut JNIEnv<'_>, intent: &JObject<'_>) -> Option<String> {
    if intent.is_null() {
        return None;
    }
    let mut ask = || -> jni::errors::Result<Option<String>> {
        let key = env.new_string(ROOM)?;
        let room = env
            .call_method(
                intent,
                "getStringExtra",
                "(Ljava/lang/String;)Ljava/lang/String;",
                &[JValue::Object(&key)],
            )?
            .l()?;
        if room.is_null() {
            return Ok(None);
        }
        env.call_method(
            intent,
            "removeExtra",
            "(Ljava/lang/String;)V",
            &[JValue::Object(&key)],
        )?;
        let room = JString::from(room);
        Ok(Some(env.get_string(&room)?.into()))
    };
    let room = ask();
    if room.is_err() {
        // An intent of another app's can hold what doesn't unpack here.
        let _ = env.exception_clear();
    }
    room.ok().flatten()
}

/// `Conversations.answered`: the answer written in a notification; false with
/// no window to send it.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_icebreak_Conversations_answered<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    room: JString<'local>,
    text: JString<'local>,
) -> jboolean {
    let (Ok(room), Ok(text)) = (
        env.get_string(&room).map(String::from),
        env.get_string(&text).map(String::from),
    ) else {
        return 0;
    };
    phone::heard(Heard::Answered { room, text }).into()
}

/// `Conversations.marked`: its Mark as Read.
#[unsafe(no_mangle)]
pub extern "system" fn Java_dev_icebreak_Conversations_marked<'local>(
    mut env: JNIEnv<'local>,
    _class: JClass<'local>,
    room: JString<'local>,
) -> jboolean {
    let Ok(room) = env.get_string(&room).map(String::from) else {
        return 0;
    };
    phone::heard(Heard::Read(room)).into()
}
