//! Permissions inside Channel Settings: the sync notice, Private Channel,
//! and the overwrites beside the shown one's permissions, each denied, left
//! to the roles or allowed.

use icebreak_app_account::prelude::*;
use icebreak_app_admin::prelude::*;
use icebreak_app_admin::{channel_groups, channel_permission};
use icebreak_app_state::{
    Action, ChannelInput, ChannelSection, ChannelSettingsScreen, OverwriteState, Overwrites,
    PlaceAction,
};
use icebreak_model::chat::ChannelKind;
use icebreak_protocol::chat::ChannelOverwrite;
use icebreak_rune_kit::icons;
use icebreak_text::i18n::{fill, later, tr};
use rune::{El, col, row, text};

use icebreak_rune_kit::{
    form,
    widgets::{Kind, button, small_button},
};
use icebreak_rune_kit::{
    look::{Look, rgb, type_},
    window::Window,
};

/// Discord's words for a permission this account can't change.
const NOT_HELD: &str =
    later("You cannot modify this permission because none of your roles have it.");

pub fn view(w: &Window, core: &ChannelSettingsScreen) -> El {
    let look = &w.look;
    let app = &w.client.app;
    let room = &core.room;
    let rules = app.overwrite_rules(room);
    let category = core.kind == ChannelKind::Category;
    let voice = core.kind == ChannelKind::Voice;
    let may_edit = app
        .channel_sections(room)
        .contains(&ChannelSection::Permissions);
    let ready = may_edit && !core.saving;
    let page = &core.permissions;

    let mut body = col()
        .w_full()
        .gap(16.0)
        .child(form::title(
            look,
            if category {
                tr("Category Settings")
            } else {
                tr("Channel Permissions")
            },
        ))
        .child(form::note(
            look,
            if category {
                tr("Use permissions to customize who can do what in this category.")
            } else {
                tr("Use permissions to customize who can do what in this channel.")
            },
        ));

    if !category && let Some((_, name)) = app.sync_category(room) {
        let synced = app.synced(room);
        let mut notice = row()
            .key("channel-settings/perms/sync-notice")
            .w_full()
            .padding(10.0)
            .gap(12.0)
            .items_center()
            .radius(6.0)
            .fill(look.raised)
            .child(
                text(format!(
                    "{}{name}",
                    if synced {
                        tr("Permissions synced with category: ")
                    } else {
                        tr("Permissions not synced with category: ")
                    }
                ))
                .font(type_::ROW)
                .color(look.secondary)
                .grow(1.0)
                .truncate(),
            );
        if !synced && ready {
            notice = notice.child(small_button(
                look,
                "channel-settings/perms/sync",
                tr("Sync Now"),
                Kind::Primary,
                |w| {
                    w.dispatch(Action::Place(PlaceAction::ChannelSettings(
                        ChannelInput::Sync,
                    )));
                },
            ));
        }
        body = body.child(notice);
    }

    // Discord's private channel takes these from @everyone.
    let access = if voice {
        (1u64 << 10) | (1u64 << 20)
    } else {
        1u64 << 10
    };
    let private = page.private(access);
    let locked = (0..64).any(|bit| access & (1u64 << bit) != 0 && rules.locked(bit));
    let description = if category {
        tr(
            "By making a category private, only select members and roles will be able to view this category. Linked channels in this category will automatically match to this setting.",
        )
    } else if voice {
        tr(
            "By making a channel private, only select members and roles will have access to view or connect to this channel.",
        )
    } else {
        tr(
            "By making a channel private, only select members and roles will be able to view this channel.",
        )
    };
    let mut private_box = col()
        .w_full()
        .padding(14.0)
        .gap(6.0)
        .radius(8.0)
        .fill(look.raised);
    private_box = private_box.child(form::switch(
        look,
        "channel-settings/perms/private",
        if category {
            tr("Private Category")
        } else {
            tr("Private Channel")
        },
        Some(description),
        private,
        (ready && !locked).then(|| {
            form::act(ChannelInput::Private(!private), |value| {
                Action::Place(PlaceAction::ChannelSettings(value))
            })
        }),
    ));
    if locked {
        private_box = private_box.child(form::note(look, tr(NOT_HELD)));
    }
    body = body
        .child(private_box)
        .child(form::heading(look, tr("ADVANCED PERMISSIONS")));

    let shown = page.shown();
    let everyone = page.is_everyone(&shown);
    let mut perms_col = col().grow(1.0).min_w(0.0).gap(4.0);
    for (heading, bits) in channel_groups(core.kind) {
        perms_col = perms_col.child(form::heading(look, &tr(heading).to_uppercase()).pt(12.0));
        for &bit in *bits {
            let (title, desc) = channel_permission(bit, core.kind, everyone);
            perms_col = perms_col.child(overwrite_row(
                look,
                bit,
                tr(title),
                tr(desc),
                Overwrites::state(&shown, bit),
                !ready,
                rules.locked(bit),
            ));
        }
    }
    if !everyone {
        perms_col = perms_col.child(
            button(
                look,
                "channel-settings/perms/remove",
                &fill(tr("Remove {}"), &[&app.overwrite_name(room, &shown)]),
                Kind::Danger,
                ready.then_some(|w: &mut Window| {
                    w.dispatch(Action::Place(PlaceAction::ChannelSettings(
                        ChannelInput::Remove,
                    )));
                }),
            )
            .self_start(),
        );
    }
    body.child(
        row()
            .w_full()
            .gap(16.0)
            .items_start()
            .child(overwrite_list(w, core, ready))
            .child(perms_col),
    )
}

/// The roles and members with an overwrite, the shown one lit, under their
/// heading and Add.
fn overwrite_list(w: &Window, core: &ChannelSettingsScreen, ready: bool) -> El {
    let look = &w.look;
    let app = &w.client.app;
    let page = &core.permissions;
    let roles = app.server_roles(&core.room);
    let mut add = row()
        .key("channel-settings/perms/add")
        .role("button")
        .label(tr("Add a role or member"))
        .focusable(ready)
        .size(28.0, 28.0)
        .center()
        .radius(14.0)
        .child(text("+").font(type_::TITLE).color(look.secondary));
    if ready {
        add = add.hover(look.hover).on_press(|w: &mut Window| {
            w.dispatch(Action::Place(PlaceAction::ChannelSettings(
                ChannelInput::Adding(true),
            )));
        });
    }
    let mut list = col().w(180.0).gap(4.0).child(
        row()
            .w_full()
            .h(28.0)
            .items_center()
            .child(
                text(tr("ROLES/MEMBERS"))
                    .font(type_::HEADING)
                    .color(look.muted)
                    .grow(1.0)
                    .truncate(),
            )
            .child(add),
    );
    for overwrite in app.listed_overwrites() {
        let name = app.overwrite_name(&core.room, &overwrite);
        let colour = if page.is_everyone(&overwrite) {
            None
        } else {
            roles
                .iter()
                .find(|role| role.id == overwrite.id)
                .and_then(|role| role.color)
        };
        list = list.child(overwrite_target(
            look,
            &overwrite,
            name,
            colour,
            overwrite.id == page.selected,
        ));
    }
    list
}

/// A role's or member's row: its colour's dot or a person, its name.
fn overwrite_target(
    look: &Look,
    overwrite: &ChannelOverwrite,
    name: String,
    colour: Option<u32>,
    selected: bool,
) -> El {
    let id = overwrite.id.clone();
    let mark = if overwrite.member {
        text("●").font(type_::SMALL).color(look.muted)
    } else {
        text("●")
            .font(type_::SMALL)
            .color(rgb(colour.filter(|&c| c != 0).unwrap_or(0x99aab5)))
    };
    row()
        .key(format!("channel-settings/perms/target/{}", overwrite.id))
        .role("button")
        .label(name.as_str())
        .focusable(true)
        .w_full()
        .h(32.0)
        .px(8.0)
        .gap(8.0)
        .items_center()
        .radius(4.0)
        .fill(if selected {
            look.active
        } else {
            look.sidebar.alpha(0.0)
        })
        .hover(if selected { look.active } else { look.hover })
        .on_press(move |w: &mut Window| {
            w.dispatch(Action::Place(PlaceAction::ChannelSettings(
                ChannelInput::Select(id.clone()),
            )));
        })
        .child(mark)
        .child(
            text(name)
                .font(type_::ROW)
                .color(if selected { look.text } else { look.secondary })
                .truncate(),
        )
}

/// One permission: its words, and Deny, Neutral and Allow, with Discord's
/// reason when this account can't change it.
fn overwrite_row(
    look: &Look,
    bit: u32,
    title: &str,
    desc: &str,
    current: OverwriteState,
    saving: bool,
    held_not: bool,
) -> El {
    let locked = saving || held_not;
    let btn = |side: &str, symbol: &'static rune::Icon, target: OverwriteState, tint: u32| {
        let active = current == target;
        let mut chip = row()
            .key(format!("channel-settings/perms/bit/{bit}/{side}"))
            .role("button")
            .label(format!("{title} {side}"))
            .focusable(!locked)
            .size(28.0, 26.0)
            .center()
            .radius(4.0)
            .fill(if active { rgb(tint) } else { look.field })
            .child(icons::draw(
                symbol,
                16.0,
                if active { rgb(0xffffff) } else { look.muted },
            ));
        if !locked {
            chip = chip.on_press(move |w: &mut Window| {
                w.dispatch(Action::Place(PlaceAction::ChannelSettings(
                    ChannelInput::Set(bit, target),
                )));
            });
        }
        chip
    };
    let mut words = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(2.0)
        .child(text(title.to_owned()).font(type_::ROW).color(if locked {
            look.muted
        } else {
            look.text
        }))
        .child(form::note(look, desc));
    if held_not {
        words = words.child(form::note(look, tr(NOT_HELD)));
    }
    row()
        .w_full()
        .py(6.0)
        .gap(12.0)
        .items_center()
        .child(words)
        .child(
            row()
                .gap(2.0)
                .child(btn("deny", &icons::X, OverwriteState::Deny, 0xda373c))
                .child(btn(
                    "neutral",
                    &icons::SLASH,
                    OverwriteState::Neutral,
                    0x4e5058,
                ))
                .child(btn("allow", &icons::CHECK, OverwriteState::Allow, 0x23a55a)),
        )
}
