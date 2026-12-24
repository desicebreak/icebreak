//! Compact profile beside the conversation or friends screen. The core fills
//! the initial member details with the service's profile when it arrives.

use icebreak_app_state::{Action, Navigation, OverlayAction, ProfileView, SettingsAction};
use icebreak_model::chat::Profile;
use icebreak_protocol::chat::service_name;
use icebreak_rune_kit::services;
#[cfg(not(feature = "plugins"))]
use icebreak_rune_plugins_ui::look::WindowPluginsLook;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::surfaces::WindowPluginsLookSurfaces5;
use icebreak_text::i18n::{self, tr};
use rune::{El, ScrollSpec, TextEdit, col, el, row, text, text_input};

use super::{
    profile_actions::{actions, bio, enlarge_button, mutual_line},
    profile_tabs::{first_activity_card, voice_card},
};
use icebreak_rune_kit::{
    look::{rgb, type_},
    window::Window,
};
use icebreak_rune_kit::{
    profile_look::friends_since,
    status_text,
    widgets::{Kind, avatar, button, initials, small_button},
};

/// The name on the full profile.
const NAME: rune::TextStyle = rune::TextStyle::new(20.0, 700.0);

/// What they say they're up to, in a bubble of its own; none for a line
/// about something they're doing, which has its card.
fn status(w: &Window, profile: &Profile) -> Option<El> {
    let look = &w.look;
    let discord = w.client.state().discord();
    let own = discord.user.as_deref() == Some(profile.id.as_str());
    let line = discord
        .custom_status
        .as_ref()
        .filter(|_| own)
        .and_then(status_text::own)
        .or_else(|| profile.activity.clone())
        .filter(|line| !line.trim().is_empty())?;
    let doing = profile
        .activities
        .iter()
        .any(|activity| activity.line().is_some_and(|said| said == line));
    (!doing).then(|| {
        col()
            .key("profile/status")
            .w_full()
            .px(12.0)
            .py(9.0)
            .radius(12.0)
            .fill(look.raised)
            .child(status_text::whole(w, &line, look.text, type_::MENU))
    })
}

/// The card's banner, and what goes under it: the person, their buttons and
/// what the profile says. The full profile has the same down its left.
pub(super) fn parts(w: &Window, view: &ProfileView) -> (El, El) {
    let look = &w.look;
    let state = w.client.state();
    let profile = &view.profile;
    let banner = w
        .banner(
            profile.banner.as_deref(),
            if view.large { 128.0 } else { 84.0 },
        )
        .unwrap_or_else(|| {
            el().w_full()
                .h(if view.large { 84.0 } else { 48.0 })
                .fill(profile.accent.map_or(look.accent, rgb))
        });
    let face = avatar(
        w,
        profile.avatar.as_deref(),
        &profile.name,
        if view.large { 84.0 } else { 68.0 },
        profile.presence,
        look.sidebar,
    );
    let mut details = col().w_full().padding(16.0).gap(8.0).child(face).child(
        text(&profile.name)
            .font(if view.large { NAME } else { type_::TITLE })
            .color(look.text)
            .wrap(),
    );
    for line in [&profile.handle, &profile.pronouns] {
        if !line.is_empty() {
            details = details.child(text(line).font(type_::SMALL).color(look.secondary).wrap());
        }
    }
    if let Some(line) = mutual_line(w, view) {
        details = details.child(line);
    }
    if !profile.badges.is_empty() {
        let mut badges = row().w_full().gap(4.0).flex_wrap();
        for badge in &profile.badges {
            if let Some(icon) = w.icon(Some(&badge.icon), 20.0, 4.0) {
                badges = badges.child(icon.label(&badge.description));
            }
        }
        details = details.child(badges);
    }
    if let Some(extra_badges) = icebreak_rune_plugins_ui::plugin_profile_badges(w, &profile.id) {
        details = details.child(
            row()
                .key("plugin-slot/profile-badges")
                .w_full()
                .child(extra_badges),
        );
    }
    if let Some(status) = status(w, profile).filter(|_| !profile.private) {
        details = details.child(status);
    }
    if let Some(actions) = actions(w, profile) {
        details = details.child(actions);
    }
    if !view.large {
        details = details.child(enlarge_button(w));
    }
    if let Some(card) = voice_card(w, &profile.id, true) {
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
    if profile.private {
        details = details.child(
            text(tr("Private Profile"))
                .font(type_::ROW)
                .color(look.muted),
        );
    } else {
        details = body(w, profile, view, details);
    }
    details = relations(w, profile, details);
    if let Some(extra_section) = icebreak_rune_plugins_ui::plugin_profile_section(w, &profile.id) {
        details = details.child(
            col()
                .key("plugin-slot/profile-section")
                .w_full()
                .child(extra_section),
        );
    }
    if !state.preview
        && !profile.id.is_empty()
        && !profile.id.starts_with('@')
        && state.discord().user.as_deref() != Some(profile.id.as_str())
    {
        details = note_editor(w, &profile.id, details);
    }
    (banner, details)
}

pub fn view(w: &Window, view: &ProfileView) -> El {
    let look = &w.look;
    let profile = &view.profile;
    let (banner, details) = parts(w, view);
    col()
        .key("profile")
        .w(w.side(268.0))
        .h_full()
        .min_h(0.0)
        .fill(look.sidebar)
        .child(
            row()
                .w_full()
                .h(48.0)
                .px(12.0)
                .items_center()
                .children(w.back_lead())
                .child(
                    text(tr("Profile"))
                        .font(type_::TITLE)
                        .color(look.text)
                        .grow(1.0),
                )
                .child(button(
                    look,
                    "profile/close",
                    tr("Close"),
                    Kind::Plain,
                    Some(|w| {
                        w.save_profile_note();
                        w.profile_confirm = None;
                        w.dispatch(Action::CloseProfile);
                    }),
                )),
        )
        .child(banner)
        .child(
            col()
                .key(format!("profile/{}", profile.id))
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(details),
        )
}

fn body(w: &Window, profile: &Profile, view: &ProfileView, mut details: El) -> El {
    let look = &w.look;
    if let Some(card) = first_activity_card(w, profile) {
        details = details.child(card);
    }
    if !profile.bio.is_empty() {
        details = details.child(bio(w, profile, view.large));
    }
    if profile.created.is_some() || profile.joined.is_some() {
        details = details.child(
            text(tr("Member Since"))
                .font(type_::HEADING)
                .color(look.muted),
        );
        if let Some(created) = &profile.created {
            details = details.child(text(created).font(type_::ROW).color(look.text));
        }
        if let Some(joined) = &profile.joined {
            let line = if profile.server_name.is_empty() {
                joined.clone()
            } else {
                format!("{} — {joined}", profile.server_name)
            };
            details = details.child(text(line).font(type_::SMALL).color(look.secondary).wrap());
        }
    }
    let since = friends_since(w.client.state(), profile);
    if view.large && !since.is_empty() {
        details = details
            .child(
                text(tr("Friends Since"))
                    .font(type_::HEADING)
                    .color(look.muted),
            )
            .child(text(since).font(type_::SMALL).color(look.secondary));
    }
    if !profile.roles.is_empty() {
        details = details.child(text(tr("Roles")).font(type_::HEADING).color(look.muted));
        for role in &profile.roles {
            let line = row()
                .gap(6.0)
                .items_center()
                .child(
                    el().size(9.0, 9.0)
                        .radius(4.5)
                        .fill(role.color.map_or(look.muted, rgb)),
                )
                .child(text(&role.name).font(type_::SMALL).color(look.text).wrap());
            details = details.child(w.plugin_role_line(line, &role.id));
        }
    }
    details
}

fn relations(w: &Window, profile: &Profile, mut details: El) -> El {
    let look = &w.look;
    if !profile.connections.is_empty() {
        details = details.child(
            text(tr("Connections"))
                .font(type_::HEADING)
                .color(look.muted),
        );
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
                    .on_press(move |w: &mut Window| w.leaving = Some(url.clone()));
            }
            details = details.child(item);
        }
    }
    if !profile.servers.is_empty() {
        details = details.child(
            text(tr("Mutual Servers"))
                .font(type_::HEADING)
                .color(look.muted),
        );
        for server in &profile.servers {
            let id = server.id.clone();
            let icon = w
                .icon(server.icon.as_deref(), 22.0, 6.0)
                .unwrap_or_else(|| initials(look, &server.name, 22.0));
            details = details.child(
                row()
                    .key(format!("profile/server/{}", server.id))
                    .role("button")
                    .label(&server.name)
                    .focusable(true)
                    .w_full()
                    .px(6.0)
                    .py(4.0)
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
    }
    if !profile.friends.is_empty() {
        details = details.child(
            text(tr("Mutual Friends"))
                .font(type_::HEADING)
                .color(look.muted),
        );
        for friend in &profile.friends {
            let id = friend.id.clone();
            let icon = w
                .icon(friend.avatar.as_deref(), 22.0, 11.0)
                .unwrap_or_else(|| initials(look, &friend.name, 22.0));
            details = details.child(
                row()
                    .key(format!("profile/friend/{}", friend.id))
                    .role("button")
                    .label(&friend.name)
                    .focusable(true)
                    .w_full()
                    .px(6.0)
                    .py(4.0)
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
    }
    details
}

fn note_editor(w: &Window, user: &str, details: El) -> El {
    let look = &w.look;
    let id = user.to_owned();
    details
        .child(
            text(tr("Note (only visible to you)"))
                .font(type_::HEADING)
                .color(look.muted),
        )
        .child(
            text_input(&w.profile_note, type_::SMALL)
                .key("profile/note")
                .label(tr("Note"))
                .placeholder(tr("Note"), look.faint)
                .w_full()
                .padding(8.0)
                .fill(look.field)
                .radius(6.0)
                .color(look.text)
                .on_edit(|w: &mut Window| &mut w.profile_note)
                .on_submit(|w: &mut Window, _| w.save_profile_note()),
        )
        .child(small_button(
            look,
            "profile/note-save",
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
        ))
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
            .map(|view| (view.profile.id.clone(), view.profile.note.clone()));
        match current {
            Some((id, note)) => {
                if self.profile_note_user.as_deref() != Some(id.as_str()) {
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
