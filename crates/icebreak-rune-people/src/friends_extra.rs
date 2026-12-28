//! The parts of the Friends screen around its list: the Add Friend page,
//! the note about blocked accounts, and the empty states.

use icebreak_app_state::{Action, AddFriend, SettingsAction};
use icebreak_text::i18n::{self, tr};
use rune::{TextEdit, col, el, row, text, text_input};

use icebreak_rune_kit::widgets::{Kind, button, small_button};
use icebreak_rune_kit::{look::type_, window::Window};

use icebreak_rune_kit::ui::settings::Section;

/// Discord's Add Friend page, in place of the list: the title, then the
/// username and its button in one box.
pub(super) fn add_friend_view(w: &Window, dialog: &AddFriend) -> rune::El {
    let look = &w.look;
    let ready = !dialog.sending && !w.friends.add_name.text.trim().is_empty();
    let send = button(
        look,
        "friends/add-submit",
        tr("Send Friend Request"),
        Kind::Primary,
        ready.then_some(submit_add as fn(&mut Window)),
    );
    let mut panel = col()
        .key("friends/add")
        .w_full()
        .px(24.0)
        .py(20.0)
        .gap(7.0)
        .child(text(tr("Add Friend")).font(type_::TITLE).color(look.text))
        .child(
            text(tr("You can add friends with their Discord username."))
                .font(type_::NAME)
                .color(look.text)
                .wrap(),
        )
        .child(el().h(8.0))
        .child(
            row()
                .w_full()
                .px(12.0)
                .py(10.0)
                .gap(12.0)
                .items_center()
                .radius(8.0)
                .fill(look.field)
                .border(1.0, look.line)
                .child(
                    text_input(&w.friends.add_name, type_::BODY)
                        .key("friends/add-input")
                        .label(tr("Enter a username"))
                        .placeholder(tr("Enter a username"), look.faint)
                        .grow(1.0)
                        .color(look.text)
                        .on_edit(|w: &mut Window| &mut w.friends.add_name)
                        .on_submit(|w: &mut Window, _| submit_add(w)),
                )
                .child(send),
        );
    if let Some((message, ink)) = status(w, look) {
        panel = panel.child(text(message).font(type_::ROW).color(ink).wrap());
    }
    panel
}

fn submit_add(w: &mut Window) {
    let name = w.friends.add_name.text.trim().to_owned();
    if !name.is_empty() {
        w.dispatch(Action::Settings(SettingsAction::AddFriend(name)));
    }
}

/// With no friends: what to do about it.
pub(super) fn no_friends(w: &Window) -> rune::El {
    let look = &w.look;
    let mut empty = col()
        .key("friends/empty")
        .w_full()
        .padding(16.0)
        .gap(8.0)
        .child(
            text(tr("No friends yet"))
                .font(type_::TITLE)
                .color(look.text),
        )
        .child(
            text(tr("Add someone with their Discord username."))
                .font(type_::ROW)
                .color(look.muted)
                .wrap(),
        );
    if w.client.state().discord().user.is_some() {
        empty = empty.child(row().child(small_button(
            look,
            "friends/empty-add",
            tr("Add a friend"),
            Kind::Primary,
            |w| {
                w.friends.add_name = TextEdit::new("");
                w.dispatch(Action::Settings(SettingsAction::OpenAddFriend));
            },
        )));
    }
    empty
}

/// The blocked tab's empty line.
pub(super) fn no_blocked(w: &Window, filtered: bool) -> rune::El {
    let words = if filtered {
        tr("No blocked account matches that.")
    } else {
        tr("You haven't blocked anyone.")
    };
    text(words)
        .font(type_::ROW)
        .color(w.look.muted)
        .padding(16.0)
}

/// The window, without the inbox, that holds the note on one line.
const NOTE_WINDOW: f32 = 900.0;

/// Discord's note over the friends: accounts blocked or ignored are in
/// the settings. It shows once some account is, and can be closed.
pub(super) fn blocked_note(w: &Window) -> Option<rune::El> {
    let state = w.client.state();
    let user = state.discord().user.as_ref()?;
    if (state.discord().blocked.is_empty() && state.discord().ignored.is_empty())
        || w.prefs.blocked_notice_closed(user)
    {
        return None;
    }
    let look = &w.look;
    let user = user.clone();
    let words = text(tr("Looking for accounts you've blocked or ignored?"))
        .font(type_::NAME)
        .color(look.text)
        .wrap();
    let settings = row()
        .key("friends/blocked-note-settings")
        .role("button")
        .label(tr("Go to Settings"))
        .focusable(true)
        .h(w.tap(24.0))
        .items_center()
        .child(
            text(tr("Go to Settings"))
                .font(type_::NAME)
                .color(look.accent),
        )
        .on_press(|w: &mut Window| w.open_settings_on(Section::Discord));
    // A phone, or a window with the inbox open, can have no room for the
    // link beside the words.
    let narrow = w.compact() || super::friends::page_window(w) < NOTE_WINDOW;
    let said = if narrow {
        col().child(words).child(row().child(settings))
    } else {
        row()
            .gap(8.0)
            .items_center()
            .child(words.shrink().min_w(0.0))
            .child(settings)
    };
    Some(
        row()
            .key("friends/blocked-note")
            .w_full()
            .px(16.0)
            .pt(12.0)
            // The link's own height leaves room under it.
            .pb(if narrow { 2.0 } else { 12.0 })
            .gap(8.0)
            .items_center()
            .radius(8.0)
            .fill(look.raised)
            .child(said.grow(1.0).min_w(0.0))
            .child(small_button(
                look,
                "friends/blocked-note-dismiss",
                tr("Dismiss"),
                Kind::Plain,
                move |w| w.prefs.close_blocked_notice(&user),
            )),
    )
}

/// Whether Discord's Add Friend page, not its dialog, shows the form: the
/// friends list is the screen.
fn on_page(state: &icebreak_app_state::AppState) -> bool {
    use icebreak_app_state::{DmScreen, Navigation};
    state.navigation == Navigation::DirectMessages
        && state.selected.is_none()
        && state.dm_screen == Some(DmScreen::Friends)
}

/// Whether the Add Friend dialog is open: the form is asked for off the
/// friends list.
pub fn dialog_open(w: &Window) -> bool {
    let state = w.client.state();
    state.add_friend.is_some() && !on_page(state)
}

/// The dialog that adds a Discord friend by username, anywhere but the
/// friends list.
pub fn dialog(w: &Window) -> Option<rune::El> {
    if !dialog_open(w) {
        return None;
    }
    let look = &w.look;
    let sending = w.client.state().add_friend.as_ref()?.sending;
    let ready = !sending && !w.friends.add_name.text.trim().is_empty();
    let mut body = vec![
        icebreak_rune_kit::chrome::modal::words(
            w,
            tr("Send someone a friend request on Discord with their username."),
        ),
        text_input(&w.friends.add_name, type_::BODY)
            .key("friends/dialog-input")
            .label(tr("Username"))
            .placeholder(tr("Username"), look.faint)
            .w_full()
            .px(10.0)
            .py(8.0)
            .radius(6.0)
            .fill(look.field)
            .color(look.text)
            .on_edit(|w: &mut Window| &mut w.friends.add_name)
            .on_submit(|w: &mut Window, _| submit_add(w)),
    ];
    if let Some((words, ink)) = status(w, look) {
        body.push(text(words).font(type_::ROW).color(ink).wrap());
    }
    let send = button(
        look,
        "friends/dialog-send",
        tr("Send request"),
        Kind::Primary,
        ready.then_some(submit_add as fn(&mut Window)),
    );
    // A finger has no Escape, and an iPhone no Back.
    let cancel = w.fingers().then(|| {
        button(
            look,
            "friends/dialog-close",
            tr("Close"),
            Kind::Plain,
            Some(|w: &mut Window| w.dispatch(Action::Settings(SettingsAction::CloseAddFriend))),
        )
    });
    let panel = icebreak_rune_kit::chrome::modal::panel(
        w,
        "friends/dialog",
        tr("Add a friend"),
        body,
        cancel.into_iter().chain([send]).collect(),
    );
    Some(icebreak_rune_kit::chrome::modal::backdrop(
        "friends/dialog",
        w.clear(panel),
        |w| {
            w.dispatch(Action::Settings(SettingsAction::CloseAddFriend));
        },
    ))
}

/// What the form says of the request: sending, sent or why it failed.
fn status(w: &Window, look: &icebreak_rune_kit::look::Look) -> Option<(String, rune::Color)> {
    Some(match w.client.state().add_friend.as_ref()? {
        AddFriend { sending: true, .. } => (tr("Sending...").to_owned(), look.muted),
        AddFriend {
            outcome: Some(Ok(name)),
            ..
        } => (
            i18n::fill(tr("Sent {} a friend request."), &[name]),
            look.text,
        ),
        AddFriend {
            outcome: Some(Err(error)),
            ..
        } => (error.clone(), look.danger),
        _ => return None,
    })
}
