//! Friends navigation spans both the roster and Active Now.
use super::FriendTab;
use icebreak_app_state::{Action, DmScreen, OverlayAction, SettingsAction};
use icebreak_rune_kit::{icons, look::type_, widgets::Kind, window::Window};
use icebreak_text::i18n::tr;
use rune::{El, TextEdit, el, row, text};

fn select(w: &mut Window, tab: FriendTab) {
    if w.client.state().add_friend.is_some() {
        w.dispatch(Action::Settings(SettingsAction::CloseAddFriend));
    }
    w.friends.tab = tab;
}

pub(super) fn view(w: &Window) -> El {
    let look = &w.look;
    let state = w.client.state();
    let adding = state.add_friend.is_some();
    let compact = w.compact() || w.mobile.layout().width < 850.;
    let tab = |key: &str, label: &str, which: FriendTab| {
        let active = !adding && w.friends.tab == which;
        row()
            .key(key)
            .role("button")
            .label(label)
            .focusable(true)
            .h(w.tap(32.))
            .px(if compact { 6. } else { 14. })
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
        .px(if compact { 4. } else { 16. })
        .gap(if compact { 2. } else { 8. })
        .items_center();
    if let Some(back) = w.back_lead() {
        bar = bar.child(back);
    }
    if !compact {
        bar = bar
            .child(
                row()
                    .pl(6.)
                    .gap(6.)
                    .items_center()
                    .child(icons::draw(&icons::USERS, 20., look.secondary))
                    .child(text(tr("Friends")).font(type_::TITLE).color(look.text)),
            )
            .child(el().w(1.).h(22.).mx(6.).fill(look.line));
    }
    bar = bar
        .child(tab("friends/tab-online", tr("Online"), FriendTab::Online))
        .child(tab("friends/tab-all", tr("All"), FriendTab::All));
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
    bar = bar
        .child(el().grow(1.))
        .child(
            icon(icons::icon_button(
                look,
                "friends/tab-blocked",
                &icons::BAN,
                tr("Blocked"),
                Kind::Plain,
                |w| select(w, FriendTab::Blocked),
            ))
            .fill(if !adding && w.friends.tab == FriendTab::Blocked {
                look.active
            } else {
                look.chat
            }),
        )
        .child(icon(icons::icon_button(
            look,
            "friends/tab-pending",
            &icons::INBOX,
            tr("Pending"),
            Kind::Plain,
            |w| {
                w.dispatch(Action::Overlay(OverlayAction::OpenDmScreen(
                    DmScreen::Requests,
                )));
            },
        )));
    if !state.preview {
        bar = bar.child(icon(icons::icon_button(
            look,
            "friends/new-group-dm",
            &icons::MESSAGE_CIRCLE_PLUS,
            tr("New Group DM"),
            Kind::Plain,
            |w| w.dispatch(Action::OpenNewDm),
        )));
    }
    bar
}
