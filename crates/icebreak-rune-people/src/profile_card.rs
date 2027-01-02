//! The card a click on someone opens, as Discord's popout: beside the member
//! list or what was clicked, over the window as it is. The banner with the
//! avatar over its edge, who they are, what they're up to, and a box that
//! messages them; the rest is the full profile's.

use std::time::Duration;

use icebreak_app_account::prelude::*;
use icebreak_app_state::{Action, MenuChoice, PlaceAction, ProfileView};
use icebreak_model::chat::Profile;
use icebreak_rune_kit::{
    icons,
    look::{Look, type_},
    profile_look::{Offer, discord, mutual_count, mutuals_known, offer, own},
    ui::profile_card::Place,
    widgets::{initials, server_icon},
    window::Window,
};
use icebreak_text::i18n::{self, tr};
use rune::{
    Align, Color, Cursor, El, Key, PointerButton, PointerEvent, ScrollSpec, Side, TextEdit, Tx,
    col, el, row, text, text_input,
};

use super::{
    menu::person::{PROFILE, WindowMenuPerson, pressed_at},
    profile,
    profile_actions::{self, enlarge},
    profile_head::{PAD, names, roles, top},
    profile_private,
    profile_tabs::{first_activity_card, voice_card},
    profile_theme::Ground,
};

pub const WIDTH: f32 = 320.0;
const BANNER: f32 = 105.0;
const AVATAR: f32 = 80.0;
const MESSAGE: &str = "profile/message-box";

/// A card opens whole. One whose profile takes longer than this opens with
/// what's known of them, so a click is never without an answer.
const HOLD: Duration = Duration::from_millis(350);
const WAKE: rune::WakeKey = rune::WakeKey::new(0x7072_6f66_6301);

/// The card's view: a small profile, where a phone doesn't give it the page.
fn view(w: &Window) -> Option<&ProfileView> {
    let view = w.client.state().profile.as_deref()?;
    (!view.large && !w.compact()).then_some(view)
}

/// Places the card as it opens and lets go of it as it closes. True when
/// what shows changed.
pub fn sync(w: &mut Window, tx: &mut Tx) -> bool {
    let Some(view) = view(w) else {
        let ui = &mut w.areas.profile.card;
        let had = ui.shown;
        ui.at = None;
        ui.due = 0.0;
        ui.shown = false;
        ui.message = TextEdit::default();
        return had;
    };
    let whole = !view.loading || view.kept;
    let layout = w.mobile.layout();
    let now = tx.clock();
    let ui = &mut w.areas.profile.card;
    if ui.shown {
        return false;
    }
    if ui.due == 0.0 {
        ui.at = ui.place((layout.width, layout.height));
        ui.due = now + HOLD.as_secs_f64();
    }
    if !whole && now < ui.due {
        tx.wake_after_key(WAKE, HOLD);
        return false;
    }
    ui.shown = true;
    // Typing goes to the box at once, as in Discord's.
    tx.focus_when_shown(MESSAGE, false);
    true
}

/// Notes where the window is pressed, for the card the press may open.
pub fn note_press(w: &mut Window, _: PointerButton, press: PointerEvent, _: &mut Tx) {
    w.areas.profile.card.pressed = Some((press.window_x, press.window_y));
}

/// Something opened from the card stands over it, and takes the presses.
fn covered(w: &Window) -> bool {
    let menus = &w.areas.menus;
    menus.menu.is_some()
        || menus.role_at.is_some()
        || menus.server_card.is_some()
        || menus.emoji_card.is_some()
        || w.leaving.is_some()
        || w.client.state().person_dialog.is_some()
}

fn close(w: &mut Window) {
    w.profile_confirm = None;
    w.dispatch(Action::CloseProfile);
}

/// The card over the window. A press outside closes it and still does what
/// it does there, so the next person in a list is one click away.
pub fn overlay(w: &Window) -> Option<El> {
    let view = view(w).filter(|_| w.areas.profile.card.shown)?;
    let ground = Ground::of(&w.look, &view.profile);
    let look = &ground.look;
    let private = profile_private::is(w.client.state(), &view.profile);
    let card = ground
        .under(
            col()
                .key("profile-card")
                .w(WIDTH)
                .radius(12.0)
                .clip_rounded(12.0),
        )
        .shadow(8.0, 24.0, Color::srgba_u8(0, 0, 0, 90))
        // Nothing under the card is pressed through it.
        .on_press(|_: &mut Window| {})
        .cursor(Cursor::Default)
        .on_any_press(
            |w: &mut Window, _: PointerButton, press: PointerEvent, _: &mut Tx| {
                let inside =
                    (0.0..=press.w).contains(&press.x) && (0.0..=press.h).contains(&press.y);
                if !inside && !covered(w) {
                    close(w);
                }
            },
        )
        .children(private.then(|| profile_private::bar(look)))
        .child(
            col()
                .key("profile-card/scroll")
                .w_full()
                .shrink()
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(body(w, look, view)),
        );
    let layout = w.mobile.layout();
    let Place { rect, left } = w.areas.profile.card.at.unwrap_or_else(|| {
        // From the keyboard: the middle of the window.
        let left = (layout.width - WIDTH) / 2.0;
        Place {
            rect: [left, layout.height / 4.0, 0.0, 0.0],
            left: false,
        }
    });
    let side = if left { Side::Left } else { Side::Right };
    Some(
        icebreak_rune_kit::motion::popover(card, side, Align::Start).anchored_rect_fit(
            rect,
            side,
            Align::Start,
            8.0,
        ),
    )
}

fn body(w: &Window, look: &Look, view: &ProfileView) -> El {
    let profile = &view.profile;
    let me = own(w.client.state(), profile);
    let choices = w.client.app.person_choices(&profile.id);
    let mut body = col().w_full().px(PAD).pb(PAD).gap(12.0);
    body = body.child(names(w, look, profile, true));
    if let Some(badges) = icebreak_rune_plugins_ui::plugin_profile_badges(w, &profile.id) {
        body = body.child(
            row()
                .key("plugin-slot/profile-badges")
                .w_full()
                .child(badges),
        );
    }
    body = body.children(profile_actions::request(w, profile, &choices));
    // One card of what they're up to: the rest are on the Activity tab.
    let hidden = profile_private::is(w.client.state(), profile);
    let doing = (!hidden)
        .then(|| first_activity_card(w, look, profile))
        .flatten()
        .or_else(|| {
            voice_card(w, look, &profile.id, true).map(|card| {
                col()
                    .w_full()
                    .padding(12.0)
                    .radius(10.0)
                    .fill(look.raised)
                    .child(card)
            })
        });
    body = body.children(doing).children(mutual(w, look, view));
    if hidden {
        body = body.child(profile_private::note(w.client.state(), look, profile));
    } else if !profile.bio.is_empty() {
        body = body.child(profile_actions::bio(w, look, profile, Some(3)));
    }
    if view.loading && !view.kept {
        body = body.child(
            text(tr("Loading the profile..."))
                .font(type_::SMALL)
                .color(look.muted),
        );
    }
    if let Some(note) = &view.note {
        body = body.child(text(note).font(type_::SMALL).color(look.muted).wrap());
    }
    body = body.children(roles(w, look, profile));
    if w.prefs.card_connections() {
        body = body.children(profile::connections(look, profile));
    }
    if let Some(section) = icebreak_rune_plugins_ui::plugin_profile_section(w, &profile.id) {
        body = body.child(
            col()
                .key("plugin-slot/profile-section")
                .w_full()
                .child(section),
        );
    }
    if me {
        body = body.child(edit(w));
    } else if choices.contains(&MenuChoice::Message) {
        body = body.child(message(w, profile));
    }
    col()
        .w_full()
        .child(top(
            w,
            look,
            profile,
            (BANNER, AVATAR),
            profile::status_line(w, profile).map(|line| bubble(w, look, &line)),
            Some(buttons(w, profile, &choices, true)),
        ))
        .child(body)
}

/// Their status beside the avatar: two lines at most, the full profile has
/// it whole.
pub(super) fn bubble(w: &Window, look: &Look, line: &str) -> El {
    row()
        .key("profile/status")
        .max_w_full()
        .px(12.0)
        .py(6.0)
        .radius(12.0)
        .fill(look.raised)
        .border(1.0, look.line)
        .help(icebreak_rune_kit::discord::status_parts(line).1)
        .child(icebreak_rune_kit::status_text::two_lines(
            w,
            line,
            look.text,
            type_::CONTEXT,
        ))
}

/// A round button over the banner, readable on any picture.
fn round(
    key: &str,
    icon: &'static rune::Icon,
    label: &str,
    press: impl Fn(&mut Window, &mut Tx) + 'static,
) -> El {
    row()
        .key(key.to_owned())
        .role("button")
        .label(label)
        .help(label)
        .focusable(true)
        .size(32.0, 32.0)
        .radius(16.0)
        .center()
        .fill(Color::srgba_u8(0, 0, 0, 128))
        .hover(Color::srgba_u8(0, 0, 0, 180))
        .child(icons::draw(icon, 16.0, Color::srgb(0xffffff)))
        .on_press(press)
}

/// The friendship, View Full Profile where it `enlarges` from here, and More.
pub(super) fn buttons(w: &Window, profile: &Profile, choices: &[MenuChoice], enlarges: bool) -> El {
    let mut buttons = row().gap(8.0);
    let menu = |user: String| {
        move |w: &mut Window, tx: &mut Tx| {
            let at = pressed_at(w, tx);
            w.open_person_menu(&user, at, PROFILE);
        }
    };
    match offer(w.client.state(), profile) {
        Offer::Add if choices.contains(&MenuChoice::AddFriend) => {
            let user = profile.id.clone();
            buttons = buttons.child(round(
                "profile/add-friend",
                &icons::USER_PLUS,
                tr("Add Friend"),
                move |w, _| w.dispatch(Action::Befriend(user.clone())),
            ));
        }
        Offer::Friends => {
            buttons = buttons.child(round(
                "profile/friends",
                &icons::USER_CHECK,
                tr("Friends"),
                menu(profile.id.clone()),
            ));
        }
        _ => {}
    }
    if enlarges {
        buttons = buttons.child(round(
            "profile/enlarge",
            &icons::MAXIMIZE,
            tr("View Full Profile"),
            |w, _| enlarge(w, None),
        ));
    }
    if !choices.is_empty() {
        buttons = buttons.child(round(
            "profile/more",
            &icons::ELLIPSIS,
            tr("More actions"),
            menu(profile.id.clone()),
        ));
    }
    buttons
}

/// Who and what is shared, a few faces first: each opens its tab of the full
/// profile.
pub(super) fn mutual(w: &Window, look: &Look, view: &ProfileView) -> Option<El> {
    use icebreak_rune_kit::profile_look::Tab;
    let profile = &view.profile;
    let none = profile.friends.is_empty() && profile.servers.is_empty();
    if none || !discord(profile) || own(w.client.state(), profile) || !mutuals_known(view) {
        return None;
    }
    let link = |key: &str, words: String, tab: Tab| {
        row()
            .key(key.to_owned())
            .role("button")
            .label(words.as_str())
            .focusable(true)
            .gap(6.0)
            .items_center()
            .radius(4.0)
            .hover(look.hover)
            .on_press(move |w: &mut Window| enlarge(w, Some(tab)))
            .child(text(words).font(type_::SMALL).color(look.secondary))
    };
    let mut line = row().w_full().gap(6.0).items_center().flex_wrap();
    if !profile.friends.is_empty() {
        let mut faces = row();
        for (index, friend) in profile.friends.iter().take(3).enumerate() {
            let face = w
                .icon(friend.avatar.as_deref(), 16.0, 8.0)
                .unwrap_or_else(|| initials(look, &friend.name, 16.0));
            faces = faces.child(
                el().size(18.0, 18.0)
                    .center()
                    .radius(9.0)
                    .fill(look.sidebar)
                    .ml(if index == 0 { 0.0 } else { -6.0 })
                    .child(face),
            );
        }
        line = line.child(faces).child(link(
            "profile/mutual-friends",
            mutual_count(profile.friends.len(), true),
            Tab::Friends,
        ));
    }
    if !profile.friends.is_empty() && !profile.servers.is_empty() {
        line = line.child(text("\u{2022}").font(type_::SMALL).color(look.muted));
    }
    if !profile.servers.is_empty() {
        // With no friend's face to lead with, the servers' icons do.
        let lead = profile.servers.iter().take(3);
        let lead = lead.filter(|_| profile.friends.is_empty());
        line = line.children(
            lead.map(|server| server_icon(w, server.icon.as_deref(), &server.name, 16.0)),
        );
        line = line.child(link(
            "profile/mutual-servers",
            mutual_count(profile.servers.len(), false),
            Tab::Servers,
        ));
    }
    Some(line)
}

fn edit(w: &Window) -> El {
    let look = &w.look;
    row()
        .key("profile/edit")
        .role("button")
        .label(tr("Edit Profile"))
        .focusable(true)
        .w_full()
        .h(36.0)
        .gap(6.0)
        .center()
        .radius(8.0)
        .fill(look.accent)
        .hover(look.lift(look.accent))
        .child(icons::draw(&icons::PENCIL, 16.0, look.on_accent))
        .child(
            text(tr("Edit Profile"))
                .font(type_::MENU)
                .color(look.on_accent),
        )
        .on_press(|w: &mut Window| {
            close(w);
            w.dispatch(Action::Place(PlaceAction::EditProfile));
        })
}

/// "Message @name": Enter sends it and opens the conversation.
fn message(w: &Window, profile: &Profile) -> El {
    let look = &w.look;
    let words = i18n::fill(tr("Message @{}"), &[&profile.name]);
    let user = profile.id.clone();
    text_input(&w.areas.profile.card.message, type_::BODY)
        .key(MESSAGE)
        .label(words.as_str())
        .placeholder(words, look.muted)
        .align_y(Align::Center)
        .color(look.text)
        .w_full()
        .h(40.0)
        .px(12.0)
        .radius(8.0)
        .border(1.0, look.line)
        .fill(look.field)
        .on_edit(|w: &mut Window| &mut w.areas.profile.card.message)
        // The first Escape closes the card, not just the box's focus.
        .on_input_key(|w: &mut Window, event, _| {
            let escape = event.key == Key::Escape;
            if escape {
                close(w);
            }
            escape
        })
        .on_submit(move |w: &mut Window, _| {
            let text = w.areas.profile.card.message.text.clone();
            w.areas.profile.card.message = TextEdit::default();
            w.dispatch(Action::MessageFromProfile {
                user: user.clone(),
                text,
            });
        })
}
