//! Who is in a voice channel, under its row: their picture, ringed while they
//! speak, their name, and their camera, LIVE, mic and headphone marks. In the
//! call this account is in, the marks of its own row come from the call,
//! which knows them before Discord's listing does.

use super::*;
use icebreak_model::{chat::VoicePerson, voice::Participant};
use icebreak_rune_calls::call::{popups::person, speaking};
use icebreak_rune_kit::{fonts, look::rgb, widgets::avatar};
use icebreak_rune_people::{members::tag_chip, menu::person::WindowMenuPerson};
use icebreak_text::{clock, i18n};
use rune::Icon;

/// A person's row, and how far in it starts: under the channel's name.
pub(super) const HEIGHT: f32 = 32.0;
const INDENT: f32 = 28.0;
const FACE: f32 = 24.0;

/// What a row marks its person with.
#[derive(Default)]
struct Marks {
    video: bool,
    streaming: bool,
    muted: bool,
    deafened: bool,
    server_muted: bool,
    server_deafened: bool,
    speaking_blocked: bool,
    elsewhere: bool,
}

impl Marks {
    fn of(listed: Option<&VoicePerson>, live: Option<&Participant>) -> Self {
        let mut marks = listed.map_or_else(Self::default, |person| Self {
            video: person.video,
            streaming: person.streaming,
            muted: person.muted,
            deafened: person.deafened,
            server_muted: person.server_muted,
            server_deafened: person.server_deafened,
            speaking_blocked: person.speaking_blocked,
            elsewhere: person.elsewhere,
        });
        if let Some(live) = live.filter(|live| live.local || listed.is_none()) {
            marks.video |= live.video.is_some();
            marks.streaming |= live.streaming;
            // Their own choice, which the listing may not have caught up with.
            marks.muted = live.muted;
            marks.deafened = live.deafened;
            marks.server_muted |= live.server_muted;
            marks.server_deafened |= live.server_deafened;
            marks.speaking_blocked |= live.speaking_blocked;
            marks.elsewhere = false;
        }
        marks
    }
}

/// The row of the person `id` in the voice channel `room`.
pub(super) fn row_of(w: &Window, room: &ChatRoom, id: &str) -> El {
    let look = &w.look;
    let voice = &w.client.state().voice;
    let listed = room.people.iter().find(|person| person.id == id);
    let live = (voice.active() && voice.room.as_deref() == Some(room.id.as_str()))
        .then(|| voice.participants.iter().find(|live| live.is(id)))
        .flatten();
    let Some(name) = listed
        .map(|person| person.name.as_str())
        .or(live.map(|live| live.user.as_str()))
    else {
        return el().h(HEIGHT);
    };
    let marks = Marks::of(listed, live);
    let speaking = live.is_some_and(speaking);
    let ink = if speaking {
        look.text
    } else if live.is_some_and(|live| !live.connected) {
        look.muted
    } else {
        look.secondary
    };
    let opacity = if marks.elsewhere { 0.5 } else { 1.0 };
    let face = el()
        .size(FACE, FACE)
        .opacity(opacity)
        .child(avatar(
            w,
            listed
                .and_then(|person| person.avatar.as_deref())
                .or(live.and_then(|live| live.avatar.as_deref())),
            name,
            FACE,
            None,
            look.sidebar,
        ))
        .children(speaking.then(|| {
            el().key("person/speaking")
                .absolute(-2.0, -2.0)
                .size(FACE + 4.0, FACE + 4.0)
                .radius(FACE / 2.0 + 2.0)
                .border(2.0, rgb(0x43b581))
        }));
    let font = listed
        .and_then(|person| person.style.as_deref())
        .filter(|_| w.prefs.flag("name_styles", true))
        .map_or(11, |style| style.font);
    let weight = if speaking { 600.0 } else { 500.0 };
    let words = fonts::name_text(font, name, rune::TextStyle::new(14.0, weight))
        .color(ink.alpha(opacity))
        .truncate();
    let tag = listed
        .and_then(|person| person.tag.as_ref())
        .filter(|_| w.prefs.flag("server_tags", true));
    let mut line = row()
        .key("person")
        .role("button")
        .label(name)
        .focusable(true)
        .w_full()
        .h(HEIGHT - 2.0)
        .pl(4.0)
        .pr(8.0)
        .gap(8.0)
        .items_center()
        .radius(6.0)
        .hover(look.hover)
        .child(face)
        .child(
            row()
                .grow(1.0)
                .min_w(0.0)
                .gap(4.0)
                .items_center()
                .child(words.shrink().min_w(0.0))
                .children(tag.map(|tag| tag_chip(w, tag))),
        );
    if marks.elsewhere {
        line = line.help(tr("Connected on another client"));
    } else {
        line = marked(w, line, room, id, &marks);
        if let Some(joined) = listed.and_then(|person| person.joined) {
            let lasted = clock::lasted(joined, clock::now_ms() / 1000);
            line = line.help(i18n::fill(tr("In voice for {}"), &[&lasted]));
        }
    }
    let user = live.map_or(id, |live| live.person.as_str()).to_owned();
    let (menu, in_call, voice) = (user.clone(), live.is_some(), room.id.clone());
    line = line
        .on_press(move |w: &mut Window| {
            w.dispatch(Action::ShowProfile {
                user: user.clone(),
                large: false,
            });
        })
        .on_secondary_press(move |w: &mut Window, at, tx| {
            w.felt(tx);
            if in_call {
                person::open(w, &menu, at);
            } else {
                w.open_voice_menu(&voice, &menu, (at.x, at.y), None);
            }
        });
    el().w_full().h(HEIGHT).pl(INDENT).child(line)
}

/// `line` with the marks at its end: the camera, LIVE, whose click watches
/// the stream, and the mic and headphones, red when a server set them.
fn marked(w: &Window, mut line: El, room: &ChatRoom, id: &str, marks: &Marks) -> El {
    let look = &w.look;
    let mark = |icon: &'static Icon, label: &str, server: bool| {
        icons::draw(icon, 16.0, if server { look.danger } else { look.muted })
            .label(label)
            .help(label)
    };
    if marks.video {
        line = line.child(mark(&icons::CAMERA, tr("Camera"), false));
    }
    if marks.streaming {
        let (room, user) = (room.id.clone(), id.to_owned());
        line = line.child(
            row()
                .key("person/live")
                .role("button")
                .label(tr("Watch stream"))
                .help(tr("Watch stream"))
                .focusable(true)
                .h(16.0)
                .px(6.0)
                .items_center()
                .radius(8.0)
                .fill(look.danger)
                .on_press(move |w: &mut Window| {
                    w.dispatch(Action::ShowVoicePerson {
                        room: room.clone(),
                        user: user.clone(),
                    });
                })
                .child(
                    text(tr("LIVE"))
                        .font(rune::TextStyle::new(11.0, 700.0))
                        .color(look.on_danger),
                ),
        );
    }
    if marks.speaking_blocked {
        line = line.child(mark(&icons::MIC_OFF, tr("Speaking restricted"), true));
    } else if marks.muted || marks.deafened {
        line = line.child(mark(&icons::MIC_OFF, tr("Muted"), marks.server_muted));
    }
    if marks.deafened {
        line = line.child(mark(
            &icons::HEADPHONE_OFF,
            tr("Deafened"),
            marks.server_deafened,
        ));
    }
    line
}
