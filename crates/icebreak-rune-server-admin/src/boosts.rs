//! What a server's Server Boosts row opens: its boost level, its boosts on
//! the way to the next level and each level's perks, as Discord's Server
//! Boost page shows them. Boosting itself is for Discord's own client, so
//! the dialog offers no button for it.

use icebreak_model::chat::ChatServer;
use icebreak_rune_kit::icons;
use icebreak_text::i18n::{fill, later, tr, trn};
use rune::{El, col, el, row, text};

use icebreak_rune_kit::widgets::{Kind, button};
use icebreak_rune_kit::{
    look::{Look, rgb, type_},
    window::Window,
};

/// The dialog's width.
const WIDTH: f32 = 480.0;
/// The boosts Level 3 takes, where the bar ends.
const TOP: u32 = 14;
/// Discord's boost pink.
pub const PINK: u32 = 0xff73fa;

/// A level of Discord's server boosting: the boosts it takes and what it
/// gives, as Discord's Server Boost page lists them.
struct Level {
    name: &'static str,
    needs: u32,
    perks: &'static [&'static str],
}

const LEVELS: [Level; 3] = [
    Level {
        name: later("Level 1"),
        needs: 2,
        perks: &[
            later("+50 emoji slots (100 total)"),
            later("+10 sticker slots (15 total)"),
            later("128 Kbps audio quality"),
            later("Animated server icon"),
            later("Custom server invite background"),
            later("720p 60 fps streams"),
        ],
    },
    Level {
        name: later("Level 2"),
        needs: 7,
        perks: &[
            later("+50 emoji slots (150 total)"),
            later("+15 sticker slots (30 total)"),
            later("256 Kbps audio quality"),
            later("Server banner"),
            later("50 MB upload limit for all members"),
            later("1080p 60 fps streams"),
            later("Custom role icons"),
        ],
    },
    Level {
        name: later("Level 3"),
        needs: 14,
        perks: &[
            later("+100 emoji slots (250 total)"),
            later("+30 sticker slots (60 total)"),
            later("384 Kbps audio quality"),
            later("Animated server banner"),
            later("100 MB upload limit for all members"),
            later("Custom invite link"),
        ],
    },
];

/// The level `boosts` reach, 0 to 3.
fn reached(boosts: u32) -> u8 {
    LEVELS.iter().filter(|level| boosts >= level.needs).count() as u8
}

/// What the dialog says the next level takes, from the boosts: none past
/// Level 3.
fn still_needed(boosts: u32) -> String {
    let Some(next) = LEVELS.iter().find(|level| level.needs > boosts) else {
        return tr("This server has every boost perk.").to_owned();
    };
    let more = trn(
        "{n} more Boost to reach {0}.",
        "{n} more Boosts to reach {0}.",
        (next.needs - boosts) as usize,
    );
    fill(&more, &[&tr(next.name)])
}

/// The open server's boosts dialog.
pub fn dialog(w: &Window) -> Option<El> {
    let look = &w.look;
    let state = w.client.state();
    let server: &ChatServer = match &state.navigation {
        icebreak_app_state::Navigation::Server(id) => {
            state.servers.iter().find(|server| server.id == *id)?
        }
        _ => return None,
    };
    // Discord's level, or the one its boosts reach where it lags behind
    // them (the preview sets only the boosts).
    let boosts = server.boost_count.max(server.boosts.unwrap_or(0));
    let level = server.premium_tier.unwrap_or(0).min(3).max(reached(boosts));
    let mut card = col()
        .key("boosts/dialog")
        .w(w.card_width(WIDTH))
        .padding(20.0)
        .gap(12.0)
        .radius(10.0)
        .fill(look.raised)
        .child(
            row()
                .w_full()
                .gap(8.0)
                .items_center()
                .child(rune::icon(&icons::GEM, 18.0).color(rgb(0xff73fa)))
                .child(
                    text(tr("Server Boost"))
                        .font(type_::TITLE)
                        .color(look.text)
                        .grow(1.0),
                ),
        )
        .child(
            text(server.name.clone())
                .font(type_::ROW)
                .color(look.secondary)
                .truncate(),
        )
        .child(
            row()
                .w_full()
                .child(
                    text(if level == 0 {
                        tr("No Level").to_owned()
                    } else {
                        fill(tr("Level {}"), &[&level])
                    })
                    .font(type_::NAME)
                    .color(look.text)
                    .grow(1.0),
                )
                .child(
                    text(trn("{n} Boost", "{n} Boosts", boosts as usize))
                        .font(type_::SMALL)
                        .color(look.secondary),
                ),
        )
        .child(track(look, boosts))
        .child(
            text(still_needed(boosts))
                .font(type_::ROW)
                .color(look.secondary)
                .w_full()
                .wrap(),
        );
    // The levels scroll on a phone, between the progress and Close.
    let levels = LEVELS.iter().enumerate();
    let levels = levels.map(|(index, tier)| level_card(look, tier, usize::from(level) > index));
    card = w.scrolling(card, "boosts", levels.collect());
    card = card.child(row().w_full().child(el().grow(1.0)).child(button(
        look,
        "boosts/close",
        tr("Close"),
        Kind::Plain,
        Some(|w| w.areas.server_admin.boosts_open = false),
    )));
    Some(icebreak_rune_kit::motion::layer(
        col()
            .key("boosts/backdrop")
            .absolute(0.0, 0.0)
            .w_full()
            .h_full()
            .fill(look.rail.alpha(0.75))
            .center()
            .child(icebreak_rune_kit::motion::dialog(w.clear(card))),
    ))
}

/// The way to Level 3: the share of it the boosts reach.
fn track(look: &Look, boosts: u32) -> El {
    let share = (boosts as f32 / TOP as f32).clamp(0.0, 1.0);
    let mut bar = row().w_full().h(8.0).radius(4.0).fill(look.hover);
    if share > 0.0 {
        bar = bar.child(el().grow(share).h(8.0).radius(4.0).fill(rgb(PINK)));
    }
    if share < 1.0 {
        bar = bar.child(el().grow(1.0 - share));
    }
    bar
}

/// A level's perks on the raised ground, those reached in pink.
fn level_card(look: &Look, level: &'static Level, unlocked: bool) -> El {
    let accent = rgb(PINK);
    let mut lines = col().w_full().gap(4.0).child(
        row()
            .w_full()
            .gap(8.0)
            .child(
                text(tr(level.name))
                    .font(type_::NAME)
                    .color(look.text)
                    .grow(1.0),
            )
            .child(
                text(if unlocked {
                    tr("Unlocked").to_owned()
                } else {
                    trn("{n} Boost", "{n} Boosts", level.needs as usize)
                })
                .font(type_::SMALL)
                .color(if unlocked { accent } else { look.muted }),
            ),
    );
    for perk in level.perks {
        lines = lines.child(
            row()
                .w_full()
                .gap(8.0)
                .child(rune::icon(&icons::CHECK, 14.0).color(if unlocked {
                    accent
                } else {
                    look.faint
                }))
                .child(
                    text(tr(perk))
                        .font(type_::ROW)
                        .color(if unlocked { look.text } else { look.secondary })
                        .grow(1.0),
                ),
        );
    }
    el().w_full()
        .padding(12.0)
        .radius(8.0)
        .fill(look.raised)
        .child(lines)
}

#[cfg(test)]
mod tests {
    use super::{reached, still_needed};

    #[test]
    fn the_next_level_is_counted_from_the_boosts() {
        assert_eq!(still_needed(1), "1 more Boost to reach Level 1.");
        assert_eq!(still_needed(3), "4 more Boosts to reach Level 2.");
        assert_eq!(still_needed(14), "This server has every boost perk.");
        assert_eq!(
            (reached(0), reached(2), reached(7), reached(20)),
            (0, 1, 2, 3)
        );
    }
}
