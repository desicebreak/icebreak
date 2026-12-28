//! A Discord channel's or category's settings over the dimmed window:
//! Overview (name, topic, slowmode, age restriction, voice region override)
//! and Permissions (per-role/member overwrites, private channel toggle, sync
//! with category), plus Delete Channel for authorized accounts.

mod dialogs;
mod overview;
mod permissions;

use icebreak_app_admin::prelude::*;
use icebreak_app_state::{
    Action, ChannelInput, ChannelSection, ChannelSettingsScreen, PlaceAction,
};
use icebreak_model::chat::ChannelKind;
use icebreak_text::i18n::{self, tr};
use rune::{El, TextEdit, col, el, row, text};

pub use icebreak_rune_kit::ui::channel_settings::ChannelSettingsUi;
use icebreak_rune_kit::{
    form, sheet,
    widgets::{Kind, small_button},
};
use icebreak_rune_kit::{
    look::{rgb, type_},
    window::Window,
};

fn sync_field(edit: &mut TextEdit, told: &mut String, core: &str) -> Option<String> {
    if edit.text != *told {
        told.clone_from(&edit.text);
        return Some(told.clone());
    }
    if core != *told {
        edit.replace_text(core.to_owned());
        core.clone_into(told);
    }
    None
}

pub trait WindowChannelSettings {
    fn sync_channel_settings(&mut self);
    fn escape_channel_settings(&mut self) -> bool;
}

impl WindowChannelSettings for Window {
    fn sync_channel_settings(&mut self) {
        let Some(core) = self.client.state().channel_settings.as_ref() else {
            if self.channel_settings_ui.room.is_some() {
                self.channel_settings_ui = ChannelSettingsUi::default();
            }
            return;
        };
        if self.channel_settings_ui.room.as_deref() != Some(core.room.as_str()) {
            self.channel_settings_ui = ChannelSettingsUi {
                room: Some(core.room.clone()),
                ..ChannelSettingsUi::default()
            };
            self.server_settings_ui.open = None;
        }
        let mut actions = Vec::new();
        let ui = &mut self.channel_settings_ui;
        if let Some((_, draft)) = &core.overview {
            if let Some(name) = sync_field(&mut ui.name, &mut ui.told_name, &draft.name) {
                actions.push(Action::Place(PlaceAction::ChannelSettings(
                    ChannelInput::Name(name),
                )));
            }
            if let Some(topic) = sync_field(&mut ui.topic, &mut ui.told_topic, &draft.topic) {
                actions.push(Action::Place(PlaceAction::ChannelSettings(
                    ChannelInput::Topic(topic),
                )));
            }
        }
        match &core.permissions.adding {
            Some(adding) => {
                if let Some(q) =
                    sync_field(&mut ui.add_query, &mut ui.told_add_query, &adding.query)
                {
                    actions.push(Action::Place(PlaceAction::ChannelSettings(
                        ChannelInput::FindMembers(q),
                    )));
                }
            }
            None => {
                if !ui.add_query.text.is_empty() || !ui.told_add_query.is_empty() {
                    ui.add_query = TextEdit::new("");
                    ui.told_add_query.clear();
                }
            }
        }
        if let Some(adding) = &self
            .client
            .state()
            .channel_settings
            .as_ref()
            .and_then(|c| c.permissions.adding.as_ref())
        {
            let urls = self.missing(adding.found.iter().map(|m| m.avatar.as_str()));
            self.load(urls);
        }
        for action in actions {
            self.client.dispatch(action);
        }
    }

    fn escape_channel_settings(&mut self) -> bool {
        let Some(core) = self.client.state().channel_settings.as_ref() else {
            return false;
        };
        if core.permissions.adding.is_some() {
            self.dispatch(Action::Place(PlaceAction::ChannelSettings(
                ChannelInput::Adding(false),
            )));
            return true;
        }
        if core.permissions.confirm.is_some() {
            self.dispatch(Action::Place(PlaceAction::ChannelSettings(
                ChannelInput::Cancel,
            )));
            return true;
        }
        if self.server_settings_ui.open.take().is_some() || self.mobile_detail_back() {
            return true;
        }
        self.dispatch(Action::Place(PlaceAction::ChannelSettings(
            ChannelInput::Close,
        )));
        true
    }
}

pub fn view(w: &Window, core: &ChannelSettingsScreen) -> El {
    let look = &w.look;
    let body_content = match core.section {
        ChannelSection::Overview => overview::overview(w, core),
        ChannelSection::Permissions => permissions::view(w, core),
    };
    let mut page = col().w_full().gap(20.0).child(body_content);
    if let Some(problem) = core.problem() {
        page = page.child(form::error(look, &problem));
    }
    if let Some(error) = &core.error {
        page = page.child(form::error(look, error));
    }

    let title = match core.section {
        ChannelSection::Overview => tr("Overview"),
        ChannelSection::Permissions => tr("Permissions"),
    };
    let mut right = sheet::right(look)
        .child(sheet::head(
            w,
            title,
            "channel-settings/close",
            &i18n::fill(tr("Close {}"), &[&tr("Edit channel")]),
            |w| {
                w.dispatch(Action::Place(PlaceAction::ChannelSettings(
                    ChannelInput::Close,
                )));
            },
        ))
        .child(sheet::section(
            sheet::page(w, "channel-settings/body", page),
            title,
        ));
    if core.changed() || core.saving {
        right = right.child(icebreak_rune_kit::motion::bar(bar(w, core)));
    }

    let card = if w.compact() {
        icebreak_rune_kit::mobile::sections(
            w,
            "channel-settings",
            tr("Edit Channel"),
            nav(w, core),
            right,
            w.mobile.detail,
        )
    } else {
        sheet::card(w, "channel-settings", nav(w, core), right)
            .role("dialog")
            .label(tr("Channel settings"))
    };
    let mut layers = el()
        .key("channel-settings/layers")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full()
        .child(sheet::backdrop(w, "channel-settings/backdrop", card));
    if core.permissions.confirm.is_some() {
        layers = layers.child(dialogs::confirm_dialog(w, core));
    } else if core.permissions.adding.is_some() {
        layers = layers.child(dialogs::add_dialog(w, core));
    }
    layers
}

fn nav(w: &Window, core: &ChannelSettingsScreen) -> El {
    let look = &w.look;
    let app = &w.client.app;
    let mut list = col()
        .w_full()
        .gap(4.0)
        .child(sheet::nav_heading(look, &app.channel_title(&core.room)));
    for section in app.channel_sections(&core.room) {
        let (key, label) = match section {
            ChannelSection::Overview => ("overview", tr("Overview")),
            ChannelSection::Permissions => ("permissions", tr("Permissions")),
        };
        let active = core.section == section;
        let key = format!("channel-settings/nav/{key}");
        list = list.child(sheet::nav_row(w, key, label, None, active, false).on_press(
            move |w: &mut Window| {
                w.mobile.detail = true;
                w.dispatch(Action::Place(PlaceAction::ChannelSettings(
                    ChannelInput::Section(section),
                )));
            },
        ));
    }
    if app.may_delete_channel(&core.room) {
        let label = if core.kind == ChannelKind::Category {
            tr("Delete Category")
        } else {
            tr("Delete Channel")
        };
        let key = "channel-settings/nav/delete".to_owned();
        list = list.child(sheet::nav_divider(look)).child(
            sheet::nav_row(w, key, label, None, false, true).on_press(|w: &mut Window| {
                w.dispatch(Action::Place(PlaceAction::ChannelSettings(
                    ChannelInput::Delete,
                )));
            }),
        );
    }
    sheet::sidebar(w).child(icebreak_rune_kit::mobile::section_list(
        "channel-settings/nav",
        list,
    ))
}

fn bar(w: &Window, core: &ChannelSettingsScreen) -> El {
    let look = &w.look;
    let ground = if core.nudge > 0 {
        rgb(0xda373c)
    } else {
        look.rail
    };
    let save_label = if core.saving {
        tr("Saving...")
    } else {
        tr("Save Changes")
    };
    let mut save_btn = row()
        .key("channel-settings/save")
        .role("button")
        .label(save_label)
        .focusable(core.ready())
        .h(34.0)
        .px(16.0)
        .center()
        .radius(6.0)
        .fill(rgb(0x248046).alpha(if core.ready() { 1.0 } else { 0.5 }))
        .child(text(save_label).font(type_::ROW).color(rgb(0xffffff)));
    if core.ready() {
        save_btn = save_btn.on_press(|w: &mut Window| {
            w.dispatch(Action::Place(PlaceAction::ChannelSettings(
                ChannelInput::Save,
            )));
        });
    }
    row()
        .key("channel-settings/bar")
        .w_full()
        .padding(12.0)
        .gap(10.0)
        .items_center()
        .fill(ground)
        .child(
            text(tr("Careful — you have unsaved changes!"))
                .font(type_::NAME)
                .color(look.text)
                .grow(1.0)
                .truncate(),
        )
        .child(small_button(
            look,
            "channel-settings/reset",
            tr("Reset"),
            Kind::Plain,
            |w| {
                w.dispatch(Action::Place(PlaceAction::ChannelSettings(
                    ChannelInput::Undo,
                )));
            },
        ))
        .child(save_btn)
}
