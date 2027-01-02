//! Boost Perks: the server's level, its boost progress bar with a picture of
//! it, the banner and invite background, and the custom invite link, each in
//! a card that names the level it takes.

use crate::server_settings::state::WindowServerSettingsState;
use icebreak_app_admin::prelude::*;
use icebreak_app_state::{
    Action, BoostPage, ServerSettings, SettingsAction, SettingsToggle, VANITY_LEVEL,
};
use icebreak_model::chat::Permission;
use icebreak_protocol::chat::ServerPicture;
use icebreak_rune_kit::{
    form, icons,
    look::{Look, rgb, type_},
    pictures::image_fit,
    sheet,
    widgets::{Kind, small_button},
    window::Window,
};
use icebreak_text::i18n::{fill, tr, trn};
use rune::{El, SurfaceFit, col, el, row, text};

use super::grid;

/// The boosts Discord's progress bar counts towards, and its pink, as the
/// channel list draws it.
const GOAL: u32 = 33;
const PINK: u32 = 0xff73fa;
/// The narrowest a perk's card is.
const CARD: f32 = 400.0;
/// The channel list's width in its preview.
const LIST: f32 = 300.0;

pub fn boost(w: &Window, core: &ServerSettings, page: &BoostPage) -> El {
    let look = &w.look;
    let boosts = w
        .client
        .state()
        .servers
        .iter()
        .find(|server| server.id == core.server)
        .map_or(0, |server| server.boost_count);
    let level = match page.original.premium_tier {
        0 => tr("No Level").to_owned(),
        tier => fill(tr("Level {}"), &[&tier]),
    };
    let ready = !core.saving && core.reading.is_none();
    let room = sheet::wide_room(w);
    // Four across, or two over two: never three and one alone.
    let across = if room >= 4.0 * CARD + 3.0 * grid::GAP {
        4.0
    } else {
        2.0
    };
    let least = CARD.max((room - (across - 1.0) * grid::GAP) / across - 1.0);
    let cards = vec![
        progress(w, core, page, boosts),
        background(w, page, ServerPicture::Banner, ready),
        background(w, page, ServerPicture::Splash, ready),
        vanity(w, core, page),
    ];
    col()
        .w_full()
        .gap(16.0)
        .child(
            row()
                .gap(10.0)
                .items_center()
                .child(text(level).font(type_::TITLE).color(look.text))
                .child(
                    text(trn("{n} boost", "{n} boosts", boosts as usize))
                        .font(type_::ROW)
                        .color(look.secondary),
                ),
        )
        .child(grid::tiles(w, least.min(room), cards))
}

/// A perk's card: its name with the level it takes, and what it is.
fn card(look: &Look, key: &str, title: &str, level: Option<u8>, words: &str) -> El {
    let mut head = row().w_full().gap(8.0).items_center().child(
        text(title.to_owned())
            .font(type_::TITLE)
            .color(look.text)
            .grow(1.0)
            .truncate(),
    );
    if let Some(level) = level {
        head = head.child(
            text(fill(tr("Level {}"), &[&level]))
                .font(type_::SMALL)
                .color(look.secondary),
        );
    }
    grid::tile(look, format!("server-settings/perk/{key}"))
        .padding(16.0)
        .gap(12.0)
        .child(head)
        .child(
            text(words.to_owned())
                .font(type_::CONTEXT)
                .color(look.secondary)
                .w_full()
                .wrap(),
        )
}

fn progress(w: &Window, core: &ServerSettings, page: &BoostPage, boosts: u32) -> El {
    let look = &w.look;
    card(
        look,
        "progress-bar",
        tr("Boost progress bar"),
        None,
        tr("This progress bar will display in your channel list, attached to your server name (or server banner if you have one set)."),
    )
    // The pictures beside each other start level, however long the words.
    .child(el().grow(1.0))
    .child(
        row()
            .w_full()
            .aspect_ratio(16.0 / 9.0)
            .radius(8.0)
            .clip_rounded(8.0)
            .justify_center()
            .fill(look.field)
            .child(channel_list(w, core, page, boosts)),
    )
    .child(form::switch(
        look,
        "server-settings/progress-bar",
        tr("Show Boost progress bar"),
        None,
        page.progress_bar,
        (!core.saving).then(|| {
            form::act(SettingsToggle::ProgressBar, |value| {
                Action::Settings(SettingsAction::ToggleServerSetting(value))
            })
        }),
    ))
}

/// The top of the channel list as members see it: the banner, the
/// server's name, the bar while it's on, and a few channels.
fn channel_list(w: &Window, core: &ServerSettings, page: &BoostPage, boosts: u32) -> El {
    let look = &w.look;
    let app = &w.client.app;
    let name = app
        .state
        .servers
        .iter()
        .find(|known| known.id == core.server)
        .map(|known| known.name.clone())
        .unwrap_or_default();
    let title = text(name)
        .font(type_::NAME)
        .color(look.text)
        .w_full()
        .truncate();
    let mut list = col()
        .key("server-settings/progress-preview")
        .w_full()
        .max_w(LIST)
        .h_full()
        .padding(14.0)
        .gap(12.0)
        .fill(look.sidebar);
    let (url, new) = page.picture(ServerPicture::Banner);
    let banner = new.or_else(|| app.state.pictures.get(url?));
    if let Some(banner) = banner.and_then(|banner| image_fit(banner, SurfaceFit::Fill)) {
        list = list.child(banner.w_full().h(64.0).radius(6.0));
    }
    list = list.child(title);
    if page.progress_bar {
        let share = (boosts as f32 / GOAL as f32).clamp(0.0, 1.0);
        let mut bar = row()
            .w_full()
            .h(6.0)
            .radius(3.0)
            .clip_rounded(3.0)
            .fill(look.field);
        if share > 0.0 {
            bar = bar.child(el().grow(share).h_full().fill(rgb(PINK).alpha(0.6)));
        }
        if share < 1.0 {
            bar = bar.child(el().grow(1.0 - share));
        }
        list = list.child(
            col()
                .key("server-settings/progress-preview/bar")
                .w_full()
                .gap(6.0)
                .child(
                    row()
                        .w_full()
                        .child(
                            text(tr("Boost Goal").to_owned())
                                .font(type_::SMALL)
                                .color(look.text)
                                .grow(1.0),
                        )
                        .child(
                            text(fill(tr("{0}/{1} Boosts"), &[&boosts, &GOAL]))
                                .font(type_::SMALL)
                                .color(look.secondary),
                        ),
                )
                .child(bar),
        );
    }
    let channels = app.settings_channels(&core.server, false);
    list.children(channels.into_iter().take(3).map(|(_, name)| {
        row()
            .w_full()
            .gap(8.0)
            .items_center()
            .child(icons::draw(&icons::HASH, 16.0, look.muted))
            .child(text(name).font(type_::ROW).color(look.muted).truncate())
    }))
}

/// The banner or invite background at 16 by 9, with Upload and Remove.
fn background(w: &Window, page: &BoostPage, kind: ServerPicture, ready: bool) -> El {
    let look = &w.look;
    let (key, level, title, words) = if kind == ServerPicture::Banner {
        (
            "banner",
            2,
            tr("Server banner background"),
            tr(
                "This image will display at the top of your channels list. The recommended minimum size is 960x540 and recommended aspect ratio is 16:9.",
            ),
        )
    } else {
        (
            "splash",
            1,
            tr("Server invite background"),
            tr(
                "This image will display in server invites. The recommended minimum size is 1920x1080 and recommended aspect ratio is 16:9.",
            ),
        )
    };
    let (url, new) = page.picture(kind);
    let unlocked = page.unlocked(kind);
    let picture = match (new, url) {
        (Some(new), _) => Some(new),
        (None, Some(url)) => w.client.state().pictures.get(url),
        (None, None) => None,
    };
    let shown = picture
        .and_then(|picture| image_fit(picture, SurfaceFit::Fill))
        .unwrap_or_else(|| {
            row()
                .center()
                .gap(8.0)
                .fill(look.field)
                .child(icons::draw(
                    if unlocked {
                        &icons::IMAGE
                    } else {
                        &icons::LOCK
                    },
                    18.0,
                    look.secondary,
                ))
                .child(
                    text(if unlocked {
                        tr("No image").to_owned()
                    } else {
                        fill(tr("Needs Level {}"), &[&level])
                    })
                    .font(type_::CONTEXT)
                    .color(look.secondary),
                )
        })
        .w_full()
        .aspect_ratio(16.0 / 9.0)
        .radius(8.0);
    let mut buttons = row().gap(8.0);
    if ready && unlocked {
        buttons = buttons.child(small_button(
            look,
            format!("server-settings/{key}-upload"),
            tr("Upload Background"),
            Kind::Plain,
            move |w| w.pick_server_picture(kind),
        ));
    }
    if ready && (url.is_some() || new.is_some()) {
        buttons = buttons.child(small_button(
            look,
            format!("server-settings/{key}-remove"),
            tr("Remove Background"),
            Kind::Plain,
            move |w| w.dispatch(Action::Settings(SettingsAction::RemoveServerPicture(kind))),
        ));
    }
    card(look, key, title, Some(level), words)
        .child(el().grow(1.0))
        .child(shown)
        .child(buttons)
}

/// The custom invite link: a field once its level and Create Invite allow
/// it, and clearing one the server had before.
fn vanity(w: &Window, core: &ServerSettings, page: &BoostPage) -> El {
    let look = &w.look;
    let may = w.client.app.may(&core.server, Permission::CreateInvite);
    let card = card(
        look,
        "vanity",
        tr("Custom invite link"),
        Some(VANITY_LEVEL),
        tr(
            "Anyone with the link can join the server, whether or not it's shown anywhere. Once you change it, someone else may take the old one.",
        ),
    );
    let link = |code: &str| {
        text(format!("https://discord.gg/{code}"))
            .font(type_::ROW)
            .color(look.text)
            .w_full()
            .truncate()
    };
    if page.vanity_unlocked() && may {
        return card
            .child(
                row()
                    .w_full()
                    .gap(8.0)
                    .items_center()
                    .child(text("discord.gg/").font(type_::ROW).color(look.secondary))
                    .child(el().grow(1.0).min_w(0.0).child(form::field(
                        look,
                        &w.server_settings_ui.vanity.edit,
                        "server-settings/vanity",
                        tr("Custom invite link"),
                        tr("your-server"),
                        |w| &mut w.server_settings_ui.vanity.edit,
                    ))),
            )
            .child(form::note(
                look,
                tr("2 to 25 letters, numbers or hyphens. Leave it empty to have none."),
            ));
    }
    let why = if may {
        fill(tr("Needs Level {}"), &[&VANITY_LEVEL])
    } else {
        tr("You need the Create Invite permission to change this.").to_owned()
    };
    let mut locked = card.children((!page.vanity.is_empty()).then(|| link(&page.vanity)));
    locked = locked.child(
        row()
            .gap(8.0)
            .items_center()
            .child(icons::draw(&icons::LOCK, 16.0, look.secondary))
            .child(text(why).font(type_::CONTEXT).color(look.secondary)),
    );
    if may && !page.vanity.is_empty() && !core.saving {
        locked = locked.child(row().child(small_button(
            look,
            "server-settings/vanity-clear",
            tr("Remove link"),
            Kind::Plain,
            |w| {
                w.dispatch(Action::Settings(SettingsAction::WriteVanity(String::new())));
            },
        )));
    }
    locked
}
