//! The other person's profile beside a one-to-one DM, where the window has
//! room: who they are on their own colours, then what they're doing, what
//! they did lately, their games and wishlist, the dates, their connections
//! and this account's note, down to View Full Profile at its foot. The
//! header's profile button shows or hides it, kept in `layout.toml`.

use icebreak_app_account::prelude::*;
use icebreak_app_state::{Action, ProfileView};
use icebreak_model::chat::{Profile, ProfileGame, Wishlist, WishlistItem};
use icebreak_rune_kit::{
    look::{Look, type_},
    profile_look::{Tab, friends_since, own},
    window::Window,
};
use icebreak_text::i18n::tr;
use rune::{El, ScrollSpec, col, el, row, text};

use super::{
    profile::{self, WindowProfile},
    profile_actions::{self, bio, enlarge},
    profile_card,
    profile_head::{PAD, names, roles, top},
    profile_private,
    profile_tabs::{activity_cards, recent, showcase},
    profile_theme::Ground,
};

/// What `layout.toml` keeps the choice under.
const KEY: &str = "profile_panel";
/// The narrowest window it shows in without being asked for, as the member
/// list's.
const OPEN_FROM: f32 = 1100.0;
/// How wide it is, by the window's width.
const SHARE: f32 = 0.14;
const LEAST: f32 = 320.0;
const MOST: f32 = 440.0;
/// The room around the card.
const AROUND: f32 = 8.0;
/// A game or a wish in its row, and the gap between two.
const THUMB: f32 = 52.0;
const GAP: f32 = 8.0;
/// How many of what they did lately it lists; the Activity tab has the rest.
const LATELY: usize = 4;

fn width(w: &Window) -> f32 {
    (w.mobile.layout().width * SHARE).clamp(LEAST, MOST)
}

/// The profile it shows, while it does.
pub fn open(w: &Window) -> Option<&ProfileView> {
    let view = w.client.state().panel_profile.as_deref();
    view.filter(|_| !w.compact())
}

fn wanted(w: &Window) -> bool {
    !w.compact() && w.prefs.flag(KEY, w.mobile.layout().width >= OPEN_FROM)
}

/// Shows or hides it, for every DM.
pub fn toggle(w: &mut Window) {
    w.save_profile_note();
    let next = !wanted(w);
    w.prefs.put(KEY, &next);
    w.dispatch(Action::ShowProfilePanel(next));
}

/// Tells the core whether it shows: it fetches the profile only then. True
/// when that changed.
pub fn sync(w: &mut Window) -> bool {
    let wanted = wanted(w);
    let changed = w.client.state().profile_panel != wanted;
    if changed {
        w.dispatch(Action::ShowProfilePanel(wanted));
    }
    changed
}

pub fn view(w: &Window, view: &ProfileView) -> El {
    let profile = &view.profile;
    let ground = Ground::of(&w.look, profile);
    let look = &ground.look;
    let card = col()
        .key(format!("profile-panel/{}", profile.id))
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .radius(10.0)
        .clip_rounded(10.0)
        .children(
            profile_private::is(w.client.state(), profile).then(|| profile_private::bar(look)),
        )
        .child(
            col()
                .key("profile-panel/scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(person(w, look, view)),
        )
        .child(row().w_full().px(PAD).py(12.0).child(full_button(look)));
    col()
        .key("profile-panel")
        .w(width(w))
        .h_full()
        .min_h(0.0)
        .padding(AROUND)
        .child(ground.under(card))
}

fn full_button(look: &Look) -> El {
    row()
        .key("profile-panel/full")
        .role("button")
        .label(tr("View Full Profile"))
        .focusable(true)
        .w_full()
        .h(40.0)
        .center()
        .radius(8.0)
        .fill(look.raised)
        .border(1.0, look.line)
        .hover(look.active)
        .child(
            text(tr("View Full Profile"))
                .font(type_::NAME)
                .color(look.text),
        )
        .on_press(|w: &mut Window| enlarge(w, None))
}

fn person(w: &Window, look: &Look, view: &ProfileView) -> El {
    let profile = &view.profile;
    let state = w.client.state();
    let me = own(state, profile);
    let choices = w.client.app.person_choices(&profile.id);
    let mut body = col()
        .w_full()
        .px(PAD)
        .pb(4.0)
        .gap(12.0)
        .child(names(w, look, profile, true))
        .children(profile_actions::request(w, profile, &choices))
        .children(profile_card::mutual(w, look, view));
    if let Some(badges) = icebreak_rune_plugins_ui::plugin_profile_badges(w, &profile.id) {
        body = body.child(
            row()
                .key("plugin-slot/profile-badges")
                .w_full()
                .child(badges),
        );
    }
    if profile_private::is(state, profile) {
        body = body.child(profile_private::note(state, look, profile));
    } else {
        if !profile.bio.is_empty() {
            body = body.child(bio(w, look, profile, Some(bio_lines(w))));
        }
        body = body
            .children(dates(w, look, profile))
            .children(activity_cards(w, look, profile, true))
            .children(lately(w, look, profile))
            .children(games(w, look, profile))
            .children(wishes(w, look, profile));
    }
    if view.loading && !view.kept {
        body = body.child(
            text(tr("Loading the profile..."))
                .font(type_::SMALL)
                .color(look.muted),
        );
    }
    if let Some(note) = &view.note {
        body = body.child(text(note).font(type_::SMALL).color(look.muted).wrap());
    }
    body = body
        .children(roles(w, look, profile))
        .children(profile::connections(look, profile));
    if let Some(section) = icebreak_rune_plugins_ui::plugin_profile_section(w, &profile.id) {
        body = body.child(
            col()
                .key("plugin-slot/profile-section")
                .w_full()
                .child(section),
        );
    }
    if !me && profile::keeps_note(w, profile) {
        body = profile::note_editor(w, look, profile, "profile-panel/note", body);
    }
    let banner = (width(w) - 2.0 * AROUND) * 0.36;
    col()
        .w_full()
        .child(top(
            w,
            look,
            profile,
            (banner, 80.0),
            profile::status_line(w, profile).map(|line| profile_card::bubble(w, look, &line)),
            Some(profile_card::buttons(w, profile, &choices, false)),
        ))
        .child(body)
}

/// How many lines of the bio show: more in a taller window, where they'd
/// leave nothing but room.
fn bio_lines(w: &Window) -> usize {
    match w.mobile.layout().height {
        tall if tall >= 1200.0 => 16,
        tall if tall >= 900.0 => 8,
        _ => 3,
    }
}

fn heading(look: &Look, words: &str) -> El {
    text(words.to_owned())
        .font(type_::HEADING)
        .color(look.secondary)
}

/// The account's date and when they became friends, side by side.
fn dates(w: &Window, look: &Look, profile: &Profile) -> Option<El> {
    let since = friends_since(w.client.state(), profile);
    let dates = [
        (tr("Member Since"), profile.created.as_deref().unwrap_or("")),
        (tr("Friends Since"), since.as_str()),
    ];
    if dates.iter().all(|(_, date)| date.is_empty()) {
        return None;
    }
    let shown = dates.into_iter().filter(|(_, date)| !date.is_empty());
    Some(
        row()
            .key("profile-panel/dates")
            .w_full()
            .gap(12.0)
            .children(shown.map(|(title, date)| {
                col()
                    .grow(1.0)
                    .flex_basis(0.0)
                    .min_w(0.0)
                    .gap(4.0)
                    .child(heading(look, title))
                    .child(text(date).font(type_::ROW).color(look.text))
            })),
    )
}

fn lately(w: &Window, look: &Look, profile: &Profile) -> Vec<El> {
    let mut rows = recent(w, look, profile);
    rows.truncate(1 + LATELY);
    rows
}

/// A card whose press opens the full profile on `tab`.
fn shelf(look: &Look, key: &str, title: &str, tab: Tab, things: El) -> El {
    col()
        .key(key)
        .role("button")
        .label(title)
        .focusable(true)
        .w_full()
        .padding(10.0)
        .gap(8.0)
        .radius(8.0)
        .fill(look.raised)
        .hover(look.active)
        .child(heading(look, title))
        .child(things)
        .on_press(move |w: &mut Window| enlarge(w, Some(tab)))
}

/// How many of `count` things fit in a shelf's row, and how many more the
/// last place says there are.
fn fitting(room: f32, count: usize) -> (usize, usize) {
    let places = (((room + GAP) / (THUMB + GAP)) as usize).max(1);
    if count <= places {
        (count, 0)
    } else {
        (places - 1, count - (places - 1))
    }
}

fn things<'a>(
    w: &Window,
    look: &Look,
    all: impl ExactSizeIterator<Item = (&'a str, Option<&'a str>)>,
) -> El {
    let room = width(w) - 2.0 * (AROUND + PAD + 10.0);
    let (shown, more) = fitting(room, all.len());
    let mut line = row().w_full().gap(GAP);
    for (name, picture) in all.take(shown) {
        line = line.child(
            showcase(w, look, picture, name, (THUMB, THUMB), 20.0)
                .label(name)
                .help(name),
        );
    }
    if more > 0 {
        line = line.child(
            el().size(THUMB, THUMB)
                .center()
                .radius(8.0)
                .fill(look.field)
                .child(text(format!("+{more}")).font(type_::NAME).color(look.text)),
        );
    }
    line
}

/// The games on their board, each once.
fn board_games(profile: &Profile) -> Vec<&ProfileGame> {
    let mut games: Vec<&ProfileGame> = Vec::new();
    for game in profile.widgets.iter().flat_map(|widget| &widget.games) {
        if games.iter().all(|listed| listed.id != game.id) {
            games.push(game);
        }
    }
    games
}

fn games(w: &Window, look: &Look, profile: &Profile) -> Option<El> {
    let games = board_games(profile);
    // Till they're named there's nothing but their ids to show.
    if games.is_empty() || (profile.board_asked && !profile.board_named) {
        return None;
    }
    let shown = games
        .iter()
        .map(|game| (game.name.as_str(), game.icon.as_deref()));
    Some(shelf(
        look,
        "profile-panel/games",
        tr("Game Collection"),
        Tab::Board,
        things(w, look, shown),
    ))
}

fn wishes(w: &Window, look: &Look, profile: &Profile) -> Option<El> {
    let Wishlist::Loaded(items) = &profile.wishlist else {
        return None;
    };
    if items.is_empty() {
        return None;
    }
    let shown = items
        .iter()
        .map(|item: &WishlistItem| (item.name.as_str(), item.picture.as_deref()));
    Some(shelf(
        look,
        "profile-panel/wishlist",
        tr("Wishlist"),
        Tab::Wishlist,
        things(w, look, shown),
    ))
}

#[cfg(test)]
mod tests {
    use icebreak_model::chat::ProfileWidget;

    use super::*;

    #[test]
    fn a_shelf_says_how_many_more_there_are_in_its_last_place() {
        // Four places.
        let room = 4.0 * THUMB + 3.0 * GAP;
        assert_eq!(fitting(room, 3), (3, 0));
        assert_eq!(fitting(room, 4), (4, 0));
        assert_eq!(fitting(room, 9), (3, 6));
        assert_eq!(fitting(0.0, 2), (0, 2));
    }

    #[test]
    fn a_game_on_two_widgets_shows_once() {
        let widget = |ids: &[&str]| ProfileWidget {
            games: ids
                .iter()
                .map(|id| ProfileGame {
                    id: (*id).into(),
                    ..Default::default()
                })
                .collect(),
            ..Default::default()
        };
        let profile = Profile {
            widgets: vec![widget(&["1"]), widget(&["2", "1"])],
            ..Default::default()
        };
        let ids: Vec<&str> = board_games(&profile)
            .iter()
            .map(|game| game.id.as_str())
            .collect();
        assert_eq!(ids, ["1", "2"]);
    }
}
