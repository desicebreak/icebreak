//! What the full profile's left side and a phone's page show of someone. The
//! core fills the initial member details with the service's profile when it
//! arrives. The card a click opens on a desktop is `profile_card`.

use icebreak_app_state::{Action, Navigation, OverlayAction, ProfileView, SettingsAction};
use icebreak_model::chat::Profile;
use icebreak_protocol::chat::service_name;
use icebreak_rune_kit::services;
use icebreak_text::i18n::{self, tr};
use rune::{El, ScrollSpec, TextEdit, col, row, text, text_input};

use super::{
    profile_actions::{actions, bio, enlarge_button, mutual_line},
    profile_full,
    profile_head::{names, roles, top},
    profile_private,
    profile_tabs::{first_activity_card, voice_card},
    profile_theme::Ground,
    profile_tools::tools,
};
use icebreak_rune_kit::{
    look::{Look, type_},
    window::Window,
};
use icebreak_rune_kit::{
    profile_look::friends_since,
    status_text,
    widgets::{Kind, initials, server_icon, small_button},
};

/// What they say they're up to; none for a line about something they're
/// doing, which has its card, nor on a private profile.
pub(super) fn status_line(w: &Window, profile: &Profile) -> Option<String> {
    let discord = w.client.state().discord();
    let own = discord.user.as_deref() == Some(profile.id.as_str());
    let line = discord
        .custom_status
        .as_ref()
        .filter(|_| own)
        .and_then(status_text::own)
        .or_else(|| profile.activity.clone())
        .filter(|line| !line.trim().is_empty() && !profile.private)?;
    let doing = profile
        .activities
        .iter()
        .any(|activity| activity.line().is_some_and(|said| said == line));
    (!doing).then_some(line)
}

/// The status whole, in a bubble of its own.
fn status(w: &Window, look: &Look, profile: &Profile) -> Option<El> {
    let line = status_line(w, profile)?;
    Some(
        col()
            .key("profile/status")
            .w_full()
            .px(12.0)
            .py(9.0)
            .radius(12.0)
            .fill(look.raised)
            .child(status_text::whole(w, &line, look.text, type_::MENU)),
    )
}

/// The person down the full profile's left, and a phone's page of them: the
/// banner and avatar, who they are, their buttons and what the profile says.
pub(super) fn parts(w: &Window, view: &ProfileView) -> El {
    let state = w.client.state();
    let profile = &view.profile;
    let ground = Ground::of(&w.look, profile);
    let look = &ground.look;
    let wide = view.large && !w.compact();
    let sizes = if wide {
        // As tall as Discord's banners are for the card's width.
        (profile_full::card_width(w) * 0.36, 96.0)
    } else {
        (112.0, 80.0)
    };
    let mut details = col()
        .w_full()
        .px(16.0)
        .pb(16.0)
        .gap(10.0)
        .child(names(w, look, profile, false));
    // The full profile's pages list who and what is shared.
    if let Some(line) = mutual_line(w, view).filter(|_| !wide) {
        details = details.child(line);
    }
    if let Some(extra_badges) = icebreak_rune_plugins_ui::plugin_profile_badges(w, &profile.id) {
        details = details.child(
            row()
                .key("plugin-slot/profile-badges")
                .w_full()
                .child(extra_badges),
        );
    }
    if let Some(status) = status(w, look, profile) {
        details = details.child(status);
    }
    let more = if view.large {
        tools(w, look, profile)
    } else {
        vec![]
    };
    details = details.children(actions(w, look, profile, more));
    if !view.large {
        details = details.child(enlarge_button(w));
    }
    // The full profile's Activity tab has the call and what they're doing.
    if !view.large
        && let Some(card) = voice_card(w, look, &profile.id, true)
    {
        details = details.child(card);
    }
    if view.loading && !view.kept {
        details = details.child(
            text(tr("Loading the profile..."))
                .font(type_::SMALL)
                .color(look.muted),
        );
    }
    if let Some(note) = &view.note {
        details = details.child(text(note).font(type_::SMALL).color(look.muted).wrap());
    }
    if profile_private::is(state, profile) {
        details = details
            .child(profile_private::bar(look).radius(8.0))
            .child(profile_private::note(state, look, profile));
    } else {
        details = body(w, look, view, details);
    }
    details = details.children(connections(look, profile));
    // One shares every server with oneself, so Discord lists none there.
    if !view.large && state.discord().user.as_deref() != Some(profile.id.as_str()) {
        details = shared(w, profile, details);
    }
    if let Some(extra_section) = icebreak_rune_plugins_ui::plugin_profile_section(w, &profile.id) {
        details = details.child(
            col()
                .key("plugin-slot/profile-section")
                .w_full()
                .child(extra_section),
        );
    }
    if keeps_note(w, profile) {
        details = note_editor(w, look, profile, "profile/note", details);
    }
    col()
        .w_full()
        .child(top(w, look, profile, sizes, None, None))
        .child(details)
}

/// A phone's page of someone.
pub fn view(w: &Window, view: &ProfileView) -> El {
    let look = &w.look;
    let profile = &view.profile;
    col()
        .key("profile")
        .w(w.side(268.0))
        .h_full()
        .min_h(0.0)
        .fill(look.sidebar)
        .child(
            w.panel_head()
                .child(
                    text(tr("Profile"))
                        .font(type_::TITLE)
                        .color(look.text)
                        .grow(1.0),
                )
                .children(w.panel_close("profile/close", tr("Close"), |w| {
                    w.save_profile_note();
                    w.profile_confirm = None;
                    w.dispatch(Action::CloseProfile);
                })),
        )
        .child(
            col()
                .key(format!("profile/{}", profile.id))
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(parts(w, view)),
        )
}

/// A heading, its lines to follow, apart from what's over it.
fn section(look: &Look, title: &str) -> El {
    col()
        .w_full()
        .pt(6.0)
        .gap(6.0)
        .child(text(title).font(type_::HEADING).color(look.muted))
}

fn body(w: &Window, look: &Look, view: &ProfileView, mut details: El) -> El {
    let profile = &view.profile;
    if !view.large
        && let Some(card) = first_activity_card(w, look, profile)
    {
        details = details.child(card);
    }
    if !profile.bio.is_empty() {
        details = details.child(bio(w, look, profile, (!view.large).then_some(3)));
    }
    if profile.created.is_some() || profile.joined.is_some() {
        let mut since = section(look, tr("Member Since"));
        if let Some(created) = &profile.created {
            since = since.child(text(created).font(type_::ROW).color(look.text));
        }
        if let Some(joined) = &profile.joined {
            let line = if profile.server_name.is_empty() {
                joined.clone()
            } else {
                format!("{} — {joined}", profile.server_name)
            };
            since = since.child(text(line).font(type_::SMALL).color(look.secondary).wrap());
        }
        details = details.child(since);
    }
    let since = friends_since(w.client.state(), profile);
    if view.large && !since.is_empty() {
        details = details.child(
            section(look, tr("Friends Since"))
                .child(text(since).font(type_::SMALL).color(look.secondary)),
        );
    }
    if let Some(roles) = roles(w, look, profile) {
        details = details.child(section(look, tr("Roles")).child(roles));
    }
    details
}

/// The accounts they connected, each opening its page.
pub(super) fn connections(look: &Look, profile: &Profile) -> Option<El> {
    if profile.connections.is_empty() {
        return None;
    }
    let mut list = section(look, tr("Connections"));
    for conn in &profile.connections {
        let mut words = col().grow(1.0).min_w(0.0).child(
            text(&conn.name)
                .font(type_::SMALL)
                .color(look.text)
                .truncate(),
        );
        if let Some(since) = &conn.since {
            words = words.child(
                text(i18n::fill(tr("Member since {}"), &[since]))
                    .font(type_::SMALL)
                    .color(look.muted),
            );
        }
        let mut item = row()
            .w_full()
            .px(8.0)
            .py(6.0)
            .radius(6.0)
            .gap(8.0)
            .items_center()
            .fill(look.raised)
            .help(service_name(&conn.kind))
            .child(services::tile(&conn.kind, 24.0))
            .child(words);
        if let Some(url) = conn.url.clone() {
            item = item
                .role("button")
                .label(&conn.name)
                .focusable(true)
                .hover(look.hover)
                .on_press(move |w: &mut Window| icebreak_rune_kit::link_tip::open(w, &url));
        }
        list = list.child(item);
    }
    Some(list)
}

/// Who and what is shared, on a phone's page: the full profile has a tab for
/// each.
fn shared(w: &Window, profile: &Profile, mut details: El) -> El {
    let look = &w.look;
    if !profile.servers.is_empty() {
        let mut list = section(look, tr("Mutual Servers")).gap(2.0);
        for server in &profile.servers {
            let id = server.id.clone();
            let icon = server_icon(w, server.icon.as_deref(), &server.name, 22.0);
            list = list.child(
                row()
                    .key(format!("profile/server/{}", server.id))
                    .role("button")
                    .label(&server.name)
                    .focusable(true)
                    .w_full()
                    .min_h(w.tap(30.0))
                    .px(6.0)
                    .gap(8.0)
                    .items_center()
                    .radius(6.0)
                    .hover(look.hover)
                    .child(icon)
                    .child(
                        text(&server.name)
                            .font(type_::SMALL)
                            .color(look.text)
                            .truncate(),
                    )
                    .on_press(move |w: &mut Window| {
                        w.dispatch(Action::CloseProfile);
                        w.dispatch(Action::Overlay(OverlayAction::Navigate(
                            Navigation::Server(id.clone()),
                        )));
                    }),
            );
        }
        details = details.child(list);
    }
    if !profile.friends.is_empty() {
        let mut list = section(look, tr("Mutual Friends")).gap(2.0);
        for friend in &profile.friends {
            let id = friend.id.clone();
            let icon = w
                .icon(friend.avatar.as_deref(), 22.0, 11.0)
                .unwrap_or_else(|| initials(look, &friend.name, 22.0));
            list = list.child(
                row()
                    .key(format!("profile/friend/{}", friend.id))
                    .role("button")
                    .label(&friend.name)
                    .focusable(true)
                    .w_full()
                    .min_h(w.tap(30.0))
                    .px(6.0)
                    .gap(8.0)
                    .items_center()
                    .radius(6.0)
                    .hover(look.hover)
                    .child(icon)
                    .child(
                        text(&friend.name)
                            .font(type_::SMALL)
                            .color(look.text)
                            .truncate(),
                    )
                    .on_press(move |w: &mut Window| {
                        w.dispatch(Action::ShowFriendProfile {
                            user: id.clone(),
                            large: false,
                        });
                    }),
            );
        }
        details = details.child(list);
    }
    details
}

/// Whether this account can keep a note on them.
pub(super) fn keeps_note(w: &Window, profile: &Profile) -> bool {
    let state = w.client.state();
    !state.preview
        && !profile.id.is_empty()
        && !profile.id.starts_with('@')
        && state.discord().user.as_deref() != Some(profile.id.as_str())
}

/// The note under `details`, its field and Save keyed under `key`. While the
/// field is another profile's, one standing over this, the note only shows.
pub(super) fn note_editor(
    w: &Window,
    look: &Look,
    profile: &Profile,
    key: &str,
    details: El,
) -> El {
    let id = profile.id.clone();
    if w.profile_note_user.as_ref() != Some(&id) {
        return details.child(
            text(&profile.note)
                .font(type_::SMALL)
                .color(look.text)
                .wrap(),
        );
    }
    details
        .child(
            text(tr("Note (only visible to you)"))
                .font(type_::HEADING)
                .color(look.muted),
        )
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(
                    text_input(&w.profile_note, type_::SMALL)
                        .key(key)
                        .label(tr("Note"))
                        .placeholder(tr("Note"), look.faint)
                        .grow(1.0)
                        .min_w(0.0)
                        .padding(8.0)
                        .fill(look.field)
                        .radius(6.0)
                        .color(look.text)
                        .on_edit(|w: &mut Window| &mut w.profile_note)
                        .on_submit(|w: &mut Window, _| w.save_profile_note()),
                )
                .child(small_button(
                    look,
                    format!("{key}-save"),
                    tr("Save"),
                    Kind::Plain,
                    move |w| {
                        let note = w.profile_note.text.clone();
                        w.profile_note_saved.clone_from(&note);
                        w.dispatch(Action::Settings(SettingsAction::SaveNote {
                            user: id.clone(),
                            note,
                        }));
                    },
                )),
        )
}

pub trait WindowProfile {
    fn sync_profile_note(&mut self);
    fn save_profile_note(&mut self);
}

impl WindowProfile for Window {
    fn sync_profile_note(&mut self) {
        let current = self
            .client
            .state()
            .profile
            .as_ref()
            .or(self.client.state().panel_profile.as_ref())
            .map(|view| (view.profile.id.clone(), view.profile.note.clone()));
        match current {
            Some((id, note)) => {
                if self.profile_note_user.as_deref() != Some(id.as_str()) {
                    self.save_profile_note();
                    self.profile_note_user = Some(id);
                    self.profile_note_saved.clone_from(&note);
                    self.profile_note = TextEdit::new(note);
                    self.profile_confirm = None;
                } else if note != self.profile_note_saved
                    && self.profile_note.text == self.profile_note_saved
                {
                    self.profile_note_saved.clone_from(&note);
                    self.profile_note.replace_text(note);
                }
            }
            None => {
                self.profile_note_user = None;
                self.profile_note_saved.clear();
                self.profile_confirm = None;
            }
        }
    }

    fn save_profile_note(&mut self) {
        let Some(user) = self.profile_note_user.clone() else {
            return;
        };
        if self.profile_note.text != self.profile_note_saved {
            let note = self.profile_note.text.clone();
            self.profile_note_saved.clone_from(&note);
            self.dispatch(Action::Settings(SettingsAction::SaveNote { user, note }));
        }
    }
}
