//! Community: what being a Community server brings and asks, with what
//! enabling it takes beside it; for one that is, its settings.

use icebreak_app_admin::prelude::*;
use icebreak_app_state::{
    Action, CommunityInput, CommunityPage, DESCRIPTION_LIMIT, LOCALES, ServerSettings,
    SettingsAction,
};
use icebreak_model::chat::Permission;
use icebreak_rune_kit::{
    form, icons,
    look::{Look, type_},
    widgets::{Kind, button, button_with, line},
    window::Window,
};
use icebreak_text::i18n::tr;
use rune::{El, Icon, col, el, row, text};

use super::{Drop, columns, over};

fn send(input: CommunityInput) -> Action {
    Action::Settings(SettingsAction::Community(input))
}

pub fn community(w: &Window, core: &ServerSettings, page: &CommunityPage) -> El {
    let administrator = w.client.app.may(&core.server, Permission::Administrator);
    if page.original.on {
        return columns::across(
            w,
            vec![
                channels(w, core, page, true),
                about(w, page),
                disable(w, core, administrator),
            ],
        );
    }
    columns::across(
        w,
        vec![
            brings(&w.look),
            requirements(w, page),
            col()
                .w_full()
                .gap(20.0)
                .child(channels(w, core, page, false))
                .child(enable(w, core, page, administrator)),
        ],
    )
}

fn point(look: &Look, icon: &'static Icon, title: &str, words: &str) -> El {
    row()
        .w_full()
        .gap(12.0)
        .items_start()
        .child(icons::draw(icon, 20.0, look.secondary))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(4.0)
                .child(
                    text(title.to_owned())
                        .font(type_::NAME)
                        .color(look.text)
                        .w_full()
                        .wrap(),
                )
                .child(
                    text(words.to_owned())
                        .font(type_::SMALL)
                        .color(look.secondary)
                        .w_full()
                        .wrap(),
                ),
        )
}

fn brings(look: &Look) -> El {
    col()
        .w_full()
        .gap(16.0)
        .child(form::heading(look, tr("Are you building a Community?")))
        .child(form::note(
            look,
            tr(
                "Convert to a Community Server to access additional administrative tools that help you moderate and grow your server. Enabling Community does not make your server visible on Server Discovery.",
            ),
        ))
        .child(point(
            look,
            &icons::TRENDING_UP,
            tr("Grow your community"),
            tr("Apply to be in Server Discovery so more people can find your server directly on Discord."),
        ))
        .child(point(
            look,
            &icons::CHART_BAR,
            tr("Keep members engaged"),
            tr("Access tools like Server Insights that can better help you moderate and keep your server engaged."),
        ))
        .child(point(
            look,
            &icons::CIRCLE_INFO_FILLED,
            tr("Stay informed"),
            tr("Get direct updates about new features built for communities from Discord."),
        ))
}

/// What enabling Community changes in the server, ticked where it's so
/// already.
fn requirements(w: &Window, page: &CommunityPage) -> El {
    let look = &w.look;
    let original = &page.original;
    let change = |done: bool, title: &str, words: &str| {
        let icon = if done {
            &icons::CHECK
        } else {
            &icons::ARROW_RIGHT
        };
        point(look, icon, title, words)
    };
    col()
        .w_full()
        .gap(16.0)
        .child(form::heading(look, tr("What a Community server needs")))
        .child(form::note(
            look,
            tr("Enabling Community sets what the server doesn't have yet."),
        ))
        .child(change(
            original.verification_level >= 1,
            tr("Verified email required"),
            tr("Members must have a verified email before they can send messages."),
        ))
        .child(change(
            original.content_filter == 2,
            tr("Scan media content from all members"),
            tr("Discord filters sensitive images sent by anyone in the server."),
        ))
        .child(change(
            page.rules_channel.is_some(),
            tr("A rules channel"),
            tr("The channel that holds your server's rules or guidelines."),
        ))
        .child(change(
            page.updates_channel.is_some(),
            tr("A community updates channel"),
            tr("Where Discord sends announcements for the server's admins and moderators."),
        ))
        .child(form::switch(
            look,
            "server-settings/mentions-only",
            tr("Default notifications to Mentions Only"),
            Some(if original.default_notifications == 1 {
                tr("The server has this already.")
            } else {
                tr("Recommended, so members aren't notified of every message.")
            }),
            page.mentions_only || original.default_notifications == 1,
            (original.default_notifications != 1)
                .then(|| form::act(CommunityInput::MentionsOnly(!page.mentions_only), send)),
        ))
}

/// A dropdown of the server's text channels: `none` first, if it may have
/// none.
fn channel(
    w: &Window,
    drop: Drop,
    channels: &[(String, String)],
    chosen: Option<&str>,
    none: Option<(&str, CommunityInput)>,
    choose: fn(String) -> CommunityInput,
    ready: bool,
) -> El {
    let at = chosen.and_then(|id| channels.iter().position(|(known, _)| known == id));
    let mut labels = vec![];
    let mut actions = vec![];
    match (none, chosen) {
        (Some((words, input)), _) => {
            labels.push(words.to_owned());
            actions.push(form::act(input, send));
        }
        // Neither none nor a channel of this list: one this account
        // can't see, or nothing chosen yet.
        (None, _) if at.is_none() => {
            labels.push(tr("Choose a channel").to_owned());
            actions.push(form::act(CommunityInput::Cancel, send));
        }
        (None, _) => {}
    }
    let before = labels.len();
    for (id, name) in channels {
        labels.push(format!("#{name}"));
        actions.push(form::act(choose(id.clone()), send));
    }
    form::dropdown(
        w,
        drop,
        labels,
        at.map_or(0, |at| at + before),
        actions,
        ready,
    )
}

fn channels(w: &Window, core: &ServerSettings, page: &CommunityPage, on: bool) -> El {
    let look = &w.look;
    let ready = !core.saving;
    let list = w.client.app.settings_channels(&core.server, false);
    let mut part = col()
        .w_full()
        .gap(20.0)
        .child(form::group([
            form::heading(look, tr("Rules or Guidelines Channel")),
            form::note(
                look,
                tr("The channel that holds your server's rules or guidelines."),
            ),
            channel(
                w,
                Drop::RulesChannel,
                &list,
                page.rules_channel.as_deref(),
                (!on).then(|| {
                    (
                        tr("Create one for me"),
                        CommunityInput::RulesChannel(None),
                    )
                }),
                |id| CommunityInput::RulesChannel(Some(id)),
                ready,
            ),
        ]))
        .child(form::group([
            form::heading(look, tr("Community Updates Channel")),
            form::note(
                look,
                tr(
                    "Discord sends announcements relevant to Community server admins and moderators here. We recommend a private, staff-only channel.",
                ),
            ),
            channel(
                w,
                Drop::UpdatesChannel,
                &list,
                page.updates_channel.as_deref(),
                (!on).then(|| {
                    (
                        tr("Create one for me"),
                        CommunityInput::UpdatesChannel(None),
                    )
                }),
                |id| CommunityInput::UpdatesChannel(Some(id)),
                ready,
            ),
        ]));
    if on {
        part = part.child(form::group([
            form::heading(look, tr("Safety Notifications Channel")),
            form::note(
                look,
                tr("Discord sends alerts about the server's safety here."),
            ),
            channel(
                w,
                Drop::SafetyChannel,
                &list,
                page.safety_channel.as_deref(),
                Some((tr("No channel"), CommunityInput::SafetyChannel(None))),
                |id| CommunityInput::SafetyChannel(Some(id)),
                ready,
            ),
        ]));
    }
    part
}

/// The box to agree, and Enable Community with what it waits for.
fn enable(w: &Window, core: &ServerSettings, page: &CommunityPage, administrator: bool) -> El {
    let look = &w.look;
    let agreed = page.agreed;
    let waits = if !administrator {
        tr("Enabling Community takes the Administrator permission.")
    } else if !agreed {
        tr("Agree to the rules for Community servers first.")
    } else {
        ""
    };
    let ready = waits.is_empty() && !core.saving;
    let mut part = col().w_full().gap(12.0).child(
        row()
            .key("server-settings/community-agree")
            .role("checkbox")
            .label(tr("I understand and agree"))
            .focusable(true)
            .w_full()
            .gap(12.0)
            .items_start()
            .on_press(move |w: &mut Window| w.dispatch(send(CommunityInput::Agree(!agreed))))
            .child(icons::checkbox(look, agreed))
            .child(
                col()
                    .grow(1.0)
                    .min_w(0.0)
                    .gap(4.0)
                    .child(
                        text(tr("I understand and agree"))
                            .font(type_::ROW)
                            .color(look.text),
                    )
                    .child(form::note(
                        look,
                        tr("Community servers follow Discord's Community Guidelines and are held to more safety standards, which Discord may review."),
                    )),
            ),
    );
    part = part.child(row().w_full().child(button_with(
        look,
        "server-settings/community-enable",
        if core.saving {
            tr("Enabling...")
        } else {
            tr("Enable Community")
        },
        Kind::Primary,
        ready,
        |w| w.dispatch(send(CommunityInput::Enable)),
    )));
    if !waits.is_empty() {
        part = part.child(form::note(look, waits));
    }
    part
}

fn about(w: &Window, page: &CommunityPage) -> El {
    let look = &w.look;
    // One Discord has that isn't listed shows as its code.
    let known = LOCALES.iter().position(|(code, _)| *code == page.locale);
    let mut labels: Vec<String> = LOCALES.iter().map(|(_, name)| (*name).to_owned()).collect();
    if known.is_none() {
        labels.push(page.locale.clone());
    }
    let left = DESCRIPTION_LIMIT as i64 - page.description.trim().chars().count() as i64;
    col()
        .w_full()
        .gap(20.0)
        .child(form::group([
            form::heading(look, tr("Server Description")),
            form::note(look, tr("Shown outside the server, as in its invites.")),
            columns::area(
                look,
                &w.server_settings_ui.managing.description.edit,
                "server-settings/community-description",
                tr("Server Description"),
                tr("Tell people what your server is about."),
                96.0,
                |w| &mut w.server_settings_ui.managing.description.edit,
            ),
            form::left(look, left),
        ]))
        .child(form::group([
            form::heading(look, tr("Server Primary Language")),
            form::note(
                look,
                tr("The language Discord writes to the server in, and lists it under."),
            ),
            form::dropdown(
                w,
                Drop::Locale,
                labels,
                known.unwrap_or(LOCALES.len()),
                LOCALES
                    .iter()
                    .map(|(code, _)| *code)
                    .chain(known.is_none().then_some(page.locale.as_str()))
                    .map(|code| form::act(CommunityInput::Locale(code.to_owned()), send))
                    .collect(),
                true,
            ),
        ]))
}

fn disable(w: &Window, core: &ServerSettings, administrator: bool) -> El {
    let look = &w.look;
    let mut part = form::group([
        form::heading(look, tr("Disable Community")),
        form::note(
            look,
            tr(
                "The server loses its Community features, such as the welcome screen and announcement channels, and leaves Server Discovery.",
            ),
        ),
    ]);
    if administrator {
        part = part.child(row().w_full().child(button_with(
            look,
            "server-settings/community-disable",
            tr("Disable Community"),
            Kind::Danger,
            !core.saving,
            |w| w.dispatch(send(CommunityInput::Disable)),
        )));
    } else {
        part = part.child(form::note(
            look,
            tr("Changing this takes the Administrator permission."),
        ));
    }
    if columns::beside(w) {
        part
    } else {
        col().w_full().gap(20.0).child(line(look)).child(part)
    }
}

pub fn confirm_dialog(w: &Window) -> El {
    let look = &w.look;
    let card = col()
        .key("server-settings/community-dialog")
        .w(w.card_width(440.0))
        .padding(20.0)
        .gap(14.0)
        .radius(10.0)
        .fill(look.raised)
        .child(form::heading(look, tr("Disable Community?")))
        .child(form::note(
            look,
            tr(
                "Members keep their access, but the server loses its Community features. Changes you haven't saved here are lost.",
            ),
        ))
        .child(
            row()
                .w_full()
                .gap(8.0)
                .child(el().grow(1.0))
                .child(button(
                    look,
                    "server-settings/community-dialog/cancel",
                    tr("Cancel"),
                    Kind::Plain,
                    Some(|w| w.dispatch(send(CommunityInput::Cancel))),
                ))
                .child(button(
                    look,
                    "server-settings/community-dialog/confirm",
                    tr("Disable Community"),
                    Kind::Danger,
                    Some(|w| w.dispatch(send(CommunityInput::ConfirmDisable))),
                )),
        );
    over(look, card)
}
