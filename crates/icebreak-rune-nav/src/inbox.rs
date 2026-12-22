//! Inbox side panel: Unreads across channels, Recent Mentions with filters,
//! and For Later.

use icebreak_app_state::{Action, DmScreen, Navigation, OverlayAction, SavedAction};
use icebreak_model::chat::MentionsQuery;
use icebreak_rune_kit::icons;
use icebreak_text::i18n::tr;
use rune::{El, col, el, row, text};

pub use icebreak_rune_kit::ui::inbox::InboxTab;
use icebreak_rune_kit::widgets::{Kind, line, small_button};
use icebreak_rune_kit::{look::type_, window::Window};

pub trait WindowInbox {
    fn toggle_inbox(&mut self);
    fn close_inbox(&mut self);
    fn switch_inbox_tab(&mut self, tab: InboxTab);
    fn refresh_inbox(&mut self, tab: InboxTab);
}

impl WindowInbox for Window {
    fn toggle_inbox(&mut self) {
        if self.inbox_ui.open {
            self.close_inbox();
        } else {
            self.inbox_ui.open = true;
            let tab = self.inbox_ui.tab;
            self.refresh_inbox(tab);
        }
    }

    fn close_inbox(&mut self) {
        if self.inbox_ui.open {
            self.inbox_ui.open = false;
            self.dispatch(Action::ForgetUnreads);
        }
    }

    fn switch_inbox_tab(&mut self, tab: InboxTab) {
        self.inbox_ui.tab = tab;
        self.refresh_inbox(tab);
    }

    fn refresh_inbox(&mut self, tab: InboxTab) {
        match tab {
            InboxTab::Unreads => {
                let ids = super::chrome::unreads::first_ids(self);
                if !ids.is_empty() {
                    self.dispatch(Action::LoadUnreads(ids));
                }
            }
            InboxTab::Mentions => {
                let server = if self.inbox_ui.mentions_server_only {
                    match &self.client.state().navigation {
                        Navigation::Server(id) => Some(id.clone()),
                        _ => None,
                    }
                } else {
                    None
                };
                self.dispatch(Action::LoadRecentMentions(MentionsQuery {
                    everyone: self.inbox_ui.mentions_everyone,
                    roles: self.inbox_ui.mentions_roles,
                    server,
                }));
            }
            InboxTab::ForLater => self.dispatch(Action::Saved(SavedAction::Load)),
        }
    }
}

/// Right-hand Inbox side panel showing Unreads and Recent Mentions.
pub fn panel(w: &Window) -> El {
    let look = &w.look;
    let tab = w.inbox_ui.tab;
    let header = row()
        .w_full()
        .h(48.0)
        .px(12.0)
        .items_center()
        .children(w.back_lead())
        .gap(6.0)
        .child(text(tr("Inbox")).font(type_::TITLE).color(look.text))
        .child(el().grow(1.0))
        .child(head_buttons(w, tab))
        .child(icons::icon_button(
            look,
            "inbox/close",
            &icons::X,
            tr("Close"),
            Kind::Plain,
            |w| {
                w.close_inbox();
            },
        ));
    let tabs = row()
        .w_full()
        .px(12.0)
        .pb(8.0)
        .gap(6.0)
        .child(small_button(
            look,
            "inbox/tab-unreads",
            tr("Unreads"),
            if tab == InboxTab::Unreads {
                Kind::Primary
            } else {
                Kind::Plain
            },
            |w| w.switch_inbox_tab(InboxTab::Unreads),
        ))
        .child(small_button(
            look,
            "inbox/tab-mentions",
            tr("Mentions"),
            if tab == InboxTab::Mentions {
                Kind::Primary
            } else {
                Kind::Plain
            },
            |w| w.switch_inbox_tab(InboxTab::Mentions),
        ))
        .child(small_button(
            look,
            "inbox/tab-for-later",
            tr("For Later"),
            if tab == InboxTab::ForLater {
                Kind::Primary
            } else {
                Kind::Plain
            },
            |w| w.switch_inbox_tab(InboxTab::ForLater),
        ));

    let body = match tab {
        InboxTab::Unreads => super::chrome::unreads::body(w),
        InboxTab::Mentions => mentions_body(w),
        InboxTab::ForLater => crate::for_later::body(w),
    };

    col()
        .key("inbox/panel")
        .w(w.side(360.0))
        .h_full()
        .min_h(0.0)
        .fill(look.sidebar)
        .child(header)
        .child(tabs)
        .child(line(look))
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(rune::ScrollSpec::default())
                .padding(12.0)
                .gap(10.0)
                .child(body),
        )
}

fn mentions_body(w: &Window) -> El {
    let look = &w.look;
    let state = w.client.state();
    let ui = &w.inbox_ui;
    let filters = row()
        .w_full()
        .gap(6.0)
        .flex_wrap()
        .child(small_button(
            look,
            "inbox/filter-everyone",
            "@everyone",
            if ui.mentions_everyone {
                Kind::Primary
            } else {
                Kind::Plain
            },
            |w| {
                w.inbox_ui.mentions_everyone = !w.inbox_ui.mentions_everyone;
                w.refresh_inbox(InboxTab::Mentions);
            },
        ))
        .child(small_button(
            look,
            "inbox/filter-roles",
            "Roles",
            if ui.mentions_roles {
                Kind::Primary
            } else {
                Kind::Plain
            },
            |w| {
                w.inbox_ui.mentions_roles = !w.inbox_ui.mentions_roles;
                w.refresh_inbox(InboxTab::Mentions);
            },
        ))
        .child(small_button(
            look,
            "inbox/filter-server",
            "This Server",
            if ui.mentions_server_only {
                Kind::Primary
            } else {
                Kind::Plain
            },
            |w| {
                w.inbox_ui.mentions_server_only = !w.inbox_ui.mentions_server_only;
                w.refresh_inbox(InboxTab::Mentions);
            },
        ));

    let mut list = col().w_full().gap(8.0);
    if w.areas.chrome.filter_open {
        list = list.child(filters);
    }
    let more = super::chrome::unreads::more_with_mentions(w);
    if state.recent_mentions.is_empty() && more.is_empty() {
        return list.child(super::chrome::unreads::made_it_through(w));
    }

    for (room_id, msg) in state.recent_mentions.iter() {
        let rname = state
            .rooms
            .iter()
            .find(|r| &r.id == room_id)
            .map(|r| r.name.as_str())
            .unwrap_or("channel");
        let rid = room_id.clone();
        let item = msg.item.clone();
        list = list.child(
            col()
                .key(format!("inbox/mention/{room_id}/{}", msg.item))
                .role("button")
                .label(&msg.author)
                .focusable(true)
                .w_full()
                .padding(10.0)
                .gap(4.0)
                .radius(8.0)
                .fill(look.chat)
                .hover(look.hover)
                .child(
                    row()
                        .w_full()
                        .gap(6.0)
                        .child(
                            text(msg.author.clone())
                                .font(type_::HEADING)
                                .color(look.text),
                        )
                        .child(
                            text(format!("#{rname}"))
                                .font(type_::SMALL)
                                .color(look.muted)
                                .truncate(),
                        ),
                )
                .child(
                    text(msg.body.clone())
                        .font(type_::ROW)
                        .color(look.secondary)
                        .wrap(),
                )
                .on_press(move |w: &mut Window| {
                    w.dispatch(Action::JumpInRoom {
                        room: rid.clone(),
                        item: item.clone(),
                    });
                }),
        );
    }
    if !more.is_empty() {
        list = list.child(
            text(tr("More channels with mentions"))
                .font(type_::SMALL)
                .color(look.muted),
        );
        for entry in more {
            list = list.child(entry);
        }
    }
    list
}

/// The head's buttons, as Discord's: Mark All as Read on Unreads, the
/// Filter on Mentions, then View Friend Requests with how many wait.
fn head_buttons(w: &Window, tab: InboxTab) -> El {
    let look = &w.look;
    let mut buttons = row().gap(4.0).items_center();
    match tab {
        InboxTab::ForLater => {}
        InboxTab::Unreads => {
            let any = !super::chrome::unreads::blocks(w).is_empty();
            let mut mark = row()
                .key("inbox/mark-all")
                .role("button")
                .label(tr("Mark All as Read"))
                .help(tr("Mark All as Read"))
                .size(28.0, 28.0)
                .center()
                .radius(6.0)
                .child(rune::icon(&icons::CHECK_DOUBLE, 14.0).color(if any {
                    look.secondary
                } else {
                    look.faint
                }));
            if any {
                mark = mark
                    .focusable(true)
                    .hover(look.hover)
                    .on_press(|w: &mut Window| w.areas.chrome.confirm_all = true);
            }
            buttons = buttons.child(mark);
        }
        InboxTab::Mentions => {
            let open = w.areas.chrome.filter_open;
            buttons = buttons.child(
                row()
                    .key("inbox/filter")
                    .role("button")
                    .label(tr("Filter"))
                    .help(tr("Filter"))
                    .focusable(true)
                    .size(28.0, 28.0)
                    .center()
                    .radius(6.0)
                    .fill(if open { look.active } else { look.sidebar })
                    .hover(look.hover)
                    .on_press(|w: &mut Window| {
                        w.areas.chrome.filter_open = !w.areas.chrome.filter_open;
                    })
                    .child(icons::draw(
                        &icons::FILTERS_HORIZONTAL,
                        18.0,
                        look.secondary,
                    )),
            );
        }
    }
    let waiting = icebreak_rune_people::requests::waiting(w.client.state()) as u64;
    let mut friends = row()
        .key("inbox/friend-requests")
        .role("button")
        .label(tr("View Friend Requests"))
        .help(tr("View Friend Requests"))
        .focusable(true)
        .size(28.0, 28.0)
        .center()
        .radius(6.0)
        .hover(look.hover)
        .on_press(|w: &mut Window| {
            w.close_inbox();
            w.dispatch(Action::Overlay(OverlayAction::OpenDmScreen(
                DmScreen::Requests,
            )));
        })
        .child(rune::icon(&icons::USERS, 16.0).color(look.secondary));
    if waiting > 0 {
        friends = friends
            .w(28.0 + 20.0)
            .child(icebreak_rune_kit::widgets::count_pill(look, waiting));
    }
    buttons.child(friends)
}
