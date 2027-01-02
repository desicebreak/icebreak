//! What else one can do with someone, on the full profile beside its main
//! button: what their menu offers that's worth a press of its own, each an
//! icon with a tip. The rest stays under More.

use icebreak_app_conversation::prelude::*;
use icebreak_app_state::MenuChoice;
use icebreak_model::chat::Profile;
use icebreak_rune_kit::{icons, look::Look, window::Window};
use rune::{El, Icon, Tx};

use crate::{
    menu::{
        Menu, Row,
        labels::label,
        person::{PROFILE, WindowMenuPerson, pressed_at, submenu},
    },
    profile_actions::square,
};

/// The choices shown, in order, each with its icon.
const TOOLS: [(MenuChoice, &Icon); 6] = [
    (MenuChoice::Call, &icons::PHONE),
    (MenuChoice::InviteToServer, &icons::USER_PLUS),
    (MenuChoice::AddNickname, &icons::PENCIL),
    (MenuChoice::EditNickname, &icons::PENCIL),
    (MenuChoice::Mute, &icons::BELL_OFF),
    (MenuChoice::Unmute, &icons::BELL),
];

/// The buttons, drawn as their icons on the line of the main ones.
pub(super) fn tools(w: &Window, look: &Look, profile: &Profile) -> Vec<El> {
    let choices = w.client.app.person_choices(&profile.id);
    TOOLS
        .iter()
        .filter(|(choice, _)| choices.contains(choice))
        .filter_map(|(choice, icon)| tool(w, look, &profile.id, *choice, icon))
        .collect()
}

fn tool(
    w: &Window,
    look: &Look,
    user: &str,
    choice: MenuChoice,
    icon: &'static Icon,
) -> Option<El> {
    let opens = matches!(choice, MenuChoice::InviteToServer | MenuChoice::Mute);
    if choice == MenuChoice::InviteToServer && listed(w, user, choice).is_empty() {
        return None;
    }
    let key = format!("profile/tool/{choice:?}");
    let user = user.to_owned();
    Some(square(look, &key, icon, label(choice), |_| {}).on_press(
        move |w: &mut Window, tx: &mut Tx| {
            if !opens {
                w.choose_person(user.clone(), PROFILE, choice);
                return;
            }
            let at = pressed_at(w, tx);
            let rows = listed(w, &user, choice);
            if !rows.is_empty() {
                w.areas.menus.menu = Some(Menu {
                    location: PROFILE,
                    ..Menu::new(at, &user, rows)
                });
            }
        },
    ))
}

/// What a choice opens: the servers to invite them to, or how long to mute
/// their DM for.
fn listed(w: &Window, user: &str, choice: MenuChoice) -> Vec<Row> {
    let mut from = Row::plain(crate::menu::Act::Person(choice), label(choice));
    submenu(&w.client.app, &mut from, choice, Some(user), None);
    from.submenu
}
