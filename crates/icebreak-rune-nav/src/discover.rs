//! Server Discovery screen (`DmScreen::Discover`) and Browse Channels screen
//! (`AppState::browse`) for Community servers.

use icebreak_app_state::{Action, DiscoverState, OverlayAction};
use icebreak_model::chat::DiscoverableServer;
use icebreak_text::i18n::{self, later, tr};
use rune::{Align, El, ScrollSpec, col, row, text, text_input};

use icebreak_rune_kit::widgets::{Kind, initials, line, small_button};
use icebreak_rune_kit::{look::type_, window::Window};

const CATEGORIES: &[(u32, &str)] = &[
    (0, later("All")),
    (1, later("Gaming")),
    (2, later("Music")),
    (3, later("Entertainment")),
    (5, later("Science & Tech")),
    (6, later("Education")),
];

pub trait WindowDiscover {
    fn sync_discover(&mut self);
}

impl WindowDiscover for Window {
    fn sync_discover(&mut self) {
        if self.client.state().discover.is_some()
            && self.discover_ui.query.text != self.discover_ui.told_query
        {
            let q = self.discover_ui.query.text.clone();
            self.discover_ui.told_query.clone_from(&q);
            self.client
                .dispatch(Action::Overlay(OverlayAction::DiscoverQuery(q)));
        }
    }
}

/// Main-area Server Discovery screen.
pub fn discover_view(w: &Window, discover: Option<&DiscoverState>) -> El {
    let look = &w.look;
    let Some(discover) = discover else {
        return col()
            .key("discover/screen")
            .grow(1.0)
            .shrink()
            .min_w(0.0)
            .h_full()
            .min_h(0.0)
            .fill(look.chat)
            .padding(24.0)
            .child(
                text(tr("Loading discoverable servers..."))
                    .font(type_::ROW)
                    .color(look.muted),
            );
    };
    let header = row()
        .key("discover/header")
        .w_full()
        .h(48.0)
        .px(16.0)
        .gap(12.0)
        .items_center()
        .child(
            text(tr("Discover"))
                .font(type_::TITLE)
                .color(look.text)
                .grow(1.0),
        )
        .child(
            text_input(&w.discover_ui.query, type_::SMALL)
                .key("discover/search")
                .label(tr("Search"))
                .placeholder(tr("Explore communities"), look.faint)
                .align_y(Align::Center)
                .color(look.text)
                .w(240.0)
                .h(30.0)
                .px(10.0)
                .radius(6.0)
                .fill(look.field)
                .on_edit(|w: &mut Window| &mut w.discover_ui.query)
                .on_submit(|w: &mut Window, _| {
                    w.sync_discover();
                    w.dispatch(Action::Overlay(OverlayAction::DiscoverSearch));
                }),
        )
        .child(small_button(
            look,
            "discover/search-go",
            tr("Search"),
            Kind::Primary,
            |w| {
                w.sync_discover();
                w.dispatch(Action::Overlay(OverlayAction::DiscoverSearch));
            },
        ));

    let mut cats = row().w_full().px(16.0).py(10.0).gap(6.0).flex_wrap();
    for &(id, label) in CATEGORIES {
        cats = cats.child(small_button(
            look,
            format!("discover/cat/{id}"),
            tr(label),
            if discover.category == id {
                Kind::Primary
            } else {
                Kind::Plain
            },
            move |w| w.dispatch(Action::Overlay(OverlayAction::DiscoverCategory(id))),
        ));
    }

    let mut content = col().w_full().padding(16.0).gap(10.0);
    if let Some(err) = &discover.error {
        content = content.child(text(err.clone()).font(type_::ROW).color(look.danger));
    }
    if discover.loading && discover.guilds.is_empty() {
        content = content.child(
            text(tr("Loading public servers..."))
                .font(type_::ROW)
                .color(look.muted),
        );
    } else if discover.guilds.is_empty() {
        if discover.error.is_none() {
            content = content.child(
                text(tr("No servers matched your search."))
                    .font(type_::ROW)
                    .color(look.muted),
            );
        }
    } else {
        for guild in &discover.guilds {
            content = content.child(guild_card(w, guild));
        }
        if (discover.guilds.len() as u64) < discover.total {
            let loading = discover.loading;
            content = content.child(small_button(
                look,
                "discover/more",
                if loading {
                    tr("Loading...")
                } else {
                    tr("Load more servers")
                },
                Kind::Plain,
                move |w| {
                    if !loading {
                        w.dispatch(Action::Overlay(OverlayAction::DiscoverMore));
                    }
                },
            ));
        }
    }

    col()
        .key("discover/screen")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .h_full()
        .min_h(0.0)
        .fill(look.chat)
        .child(header)
        .child(line(look))
        .child(cats)
        .child(line(look))
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(content),
        )
}

fn guild_card(w: &Window, guild: &DiscoverableServer) -> El {
    let look = &w.look;
    let id = guild.id.clone();
    let badge = if guild.verified {
        "Verified"
    } else if guild.partnered {
        "Partnered"
    } else {
        ""
    };
    let mut title_row = row().gap(8.0).items_center().child(
        text(guild.name.clone())
            .font(type_::NAME)
            .color(look.text)
            .truncate(),
    );
    if !badge.is_empty() {
        title_row = title_row.child(text(badge).font(type_::SMALL).color(look.accent));
    }
    let joined = w
        .client
        .state()
        .servers
        .iter()
        .any(|s| s.id == icebreak_rune_kit::discord::server_id(&guild.id));
    let open = id.clone();
    let icon = w
        .icon(guild.icon.as_deref(), 40.0, 12.0)
        .unwrap_or_else(|| initials(look, &guild.name, 40.0));
    row()
        .key(format!("discover/guild/{}", guild.id))
        .role("button")
        .label(&guild.name)
        .focusable(true)
        .w_full()
        .padding(12.0)
        .gap(12.0)
        .items_center()
        .radius(10.0)
        .fill(look.raised)
        .hover(look.hover)
        .on_press(move |w: &mut Window| {
            w.dispatch(Action::Overlay(OverlayAction::OpenDiscoveredServer(
                id.clone(),
            )));
        })
        .child(icon)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(4.0)
                .child(title_row)
                .child(
                    text(guild.description.clone())
                        .font(type_::SMALL)
                        .color(look.secondary)
                        .truncate(),
                )
                .child(
                    text(format!(
                        "{} · {}",
                        i18n::fill(tr("{} Online"), &[&guild.online]),
                        i18n::fill(tr("{} Members"), &[&guild.members]),
                    ))
                    .font(type_::SMALL)
                    .color(look.muted),
                ),
        )
        .child(small_button(
            look,
            format!("discover/join/{}", guild.id),
            if joined { tr("Open") } else { tr("Join") },
            if joined { Kind::Plain } else { Kind::Primary },
            move |w| {
                w.dispatch(Action::Overlay(OverlayAction::OpenDiscoveredServer(
                    open.clone(),
                )));
            },
        ))
}
