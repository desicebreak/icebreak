//! Friends navigation spans both the roster and Active Now.
use super::FriendTab;
use icebreak_app_state::{Action, DmScreen, OverlayAction, SettingsAction};
use icebreak_rune_kit::{
    icons,
    look::type_,
    widgets::{Kind, count_pill},
    window::Window,
};
use icebreak_text::i18n::tr;
use rune::{El, TextEdit, TextStyle, col, el, row, text};

/// The page's title beside its icon, smaller than other headers' titles.
const TITLE: TextStyle = TextStyle::new(14.0, 600.0);

/// Back to the friends list from Pending, which shares its header.
fn show_list(w: &mut Window) {
    if w.client.state().dm_screen != Some(DmScreen::Friends) {
        w.dispatch(Action::Overlay(OverlayAction::OpenDmScreen(
            DmScreen::Friends,
        )));
    }
}

/// Friend requests waiting for an answer, which the Pending tab counts.
fn incoming(w: &Window) -> u64 {
    w.client
        .state()
        .discord()
        .friend_requests
        .iter()
        .filter(|request| request.incoming && !request.spam)
        .count() as u64
}

/// Discord shows the Pending tab while there's something on it.
fn pending_tab(w: &Window) -> bool {
    w.client.state().dm_screen == Some(DmScreen::Requests) || incoming(w) > 0
}

fn select(w: &mut Window, tab: FriendTab) {
    show_list(w);
    if w.client.state().add_friend.is_some() {
        w.dispatch(Action::Settings(SettingsAction::CloseAddFriend));
    }
    w.friends.menu_open = false;
    w.friends.tab = tab;
}

pub(super) fn view(w: &Window) -> El {
    let look = &w.look;
    let state = w.client.state();
    let adding = state.add_friend.is_some();
    let requests = state.dm_screen == Some(DmScreen::Requests);
    let compact = w.compact() || w.mobile.layout().width < 850.;
    let tab = |key: &str, label: &str, which: FriendTab| {
        let active = !adding && !requests && w.friends.tab == which;
        row()
            .key(key)
            .role("button")
            .label(label)
            .focusable(true)
            .h(w.tap(32.))
            .px(if compact { 6. } else { 13. })
            .min_w(if compact { 0. } else { 60. })
            .radius(8.)
            .center()
            .fill(if active { look.active } else { look.chat })
            .hover(look.hover)
            .child(text(label).font(type_::MENU).color(if active {
                look.text
            } else {
                look.secondary
            }))
            .on_press(move |w: &mut Window| select(w, which))
    };
    let mut bar = row()
        .key("friends/header")
        .w_full()
        .h(49.)
        .pt(1.)
        .px(if compact { 4. } else { 16. })
        .gap(if compact { 2. } else { 8. })
        .items_center();
    if let Some(back) = w.back_lead() {
        bar = bar.child(back);
    }
    if !compact {
        let label = if !adding && !requests && w.friends.tab == FriendTab::Blocked {
            tr("Blocked")
        } else {
            tr("Friends")
        };
        bar = bar.child(
            row()
                .key("friends/menu")
                .role("button")
                .focusable(true)
                .label(label)
                .h(32.)
                .pl(6.)
                .pr(5.)
                .gap(6.)
                .items_center()
                .radius(6.)
                .hover(look.hover)
                .child(icons::draw(&icons::FRIENDS, 20., look.secondary))
                .child(text(label).font(TITLE).color(look.text))
                .child(el().size(4., 4.).ml(7.).radius(2.).fill(look.faint))
                .on_press(|w: &mut Window| w.friends.menu_open = !w.friends.menu_open),
        );
    }
    bar = bar
        .child(tab("friends/tab-online", tr("Online"), FriendTab::Online))
        .child(tab("friends/tab-all", tr("All"), FriendTab::All));
    if !compact && pending_tab(w) {
        let count = incoming(w);
        let mut item = row()
            .key("friends/tab-pending")
            .role("button")
            .label(tr("Pending"))
            .focusable(true)
            .h(w.tap(32.))
            .px(13.)
            .gap(6.)
            .radius(8.)
            .center()
            .fill(if requests { look.active } else { look.chat })
            .hover(look.hover)
            .child(text(tr("Pending")).font(type_::MENU).color(if requests {
                look.text
            } else {
                look.secondary
            }))
            .on_press(pending);
        if count > 0 {
            item = item.child(count_pill(look, count));
        }
        bar = bar.child(item);
    }
    if state.discord().user.is_some() {
        let label = tr("Add Friend");
        let add = row()
            .key("friends/add-open")
            .role("button")
            .focusable(true)
            .label(label)
            .help(label)
            .h(w.tap(32.))
            .px(if compact { 8. } else { 14. })
            .center()
            .radius(8.)
            .fill(look.accent)
            .hover(look.accent.mix(look.text, 0.12))
            .on_press(|w: &mut Window| {
                show_list(w);
                w.friends.add_name = TextEdit::new("");
                w.dispatch(Action::Settings(SettingsAction::OpenAddFriend));
            });
        bar = bar.child(if compact {
            add.child(icons::draw(&icons::USER_PLUS, 18., look.on_accent))
        } else {
            add.child(text(label).font(type_::MENU).color(look.on_accent))
        });
    }
    let side = if compact { 32. } else { 30. };
    let icon = |button: El| {
        button
            .size(side, w.tap(32.))
            .radius(8.)
            .fill(look.chat)
            .hover(look.hover)
    };
    bar = bar.child(el().grow(1.));
    if compact {
        bar = bar
            .child(
                icon(icons::icon_button(
                    look,
                    "friends/tab-blocked",
                    &icons::BAN,
                    tr("Blocked"),
                    Kind::Plain,
                    |w| select(w, FriendTab::Blocked),
                ))
                .fill(
                    if !adding && !requests && w.friends.tab == FriendTab::Blocked {
                        look.active
                    } else {
                        look.chat
                    },
                ),
            )
            .child(
                icon(icons::icon_button(
                    look,
                    "friends/tab-pending",
                    &icons::INBOX,
                    tr("Pending"),
                    Kind::Plain,
                    pending,
                ))
                .fill(if requests { look.active } else { look.chat }),
            );
    }
    if !state.preview && (compact || w.mobile.layout().width > 900.) {
        bar = bar.child(icon(icons::ghost_button(
            look,
            "friends/new-group-dm",
            &icons::MESSAGE_CIRCLE_PLUS,
            tr("New Group DM"),
            (side, 20.),
            look.secondary,
            Some(|w: &mut Window| w.dispatch(Action::OpenNewDm)),
        )));
    }
    bar
}

fn pending(w: &mut Window) {
    w.friends.menu_open = false;
    w.dispatch(Action::Overlay(OverlayAction::OpenDmScreen(
        DmScreen::Requests,
    )));
}

pub(super) fn menu(w: &Window) -> Option<El> {
    if !w.friends.menu_open || w.compact() || w.mobile.layout().width < 850. {
        return None;
    }
    let look = &w.look;
    let untabbed = !pending_tab(w);
    let item = |key: &str, label: &str, action: fn(&mut Window)| {
        row()
            .key(key)
            .role("button")
            .label(label)
            .focusable(true)
            .w_full()
            .h(36.)
            .px(10.)
            .items_center()
            .radius(6.)
            .hover(look.hover)
            .child(text(label).font(type_::MENU).color(look.text))
            .on_press(action)
    };
    Some(
        el().absolute(0., 0.)
            .w_full()
            .h_full()
            .child(
                el().w_full()
                    .h_full()
                    .on_press(|w: &mut Window| w.friends.menu_open = false),
            )
            .child(
                col()
                    .absolute(16., 46.)
                    .w(196.)
                    .padding(6.)
                    .radius(10.)
                    .fill(look.raised)
                    .border(1., look.line)
                    .children(untabbed.then(|| item("friends/tab-pending", tr("Pending"), pending)))
                    .child(item("friends/tab-blocked", tr("Blocked"), |w| {
                        select(w, FriendTab::Blocked);
                    })),
            ),
    )
}
