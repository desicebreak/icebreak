//! A message's reactions under it, sized and coloured as Discord's: a chip
//! each with the emoji and how many, then Add Reaction.

use icebreak_app_state::Action;
use icebreak_model::chat::ChatMessage;
use icebreak_rune_kit::{look::rgb, window::Window};
#[cfg(not(feature = "plugins"))]
use icebreak_rune_plugins_ui::look::WindowPluginsLook;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::surfaces::WindowPluginsLookSurfaces4;
use icebreak_text::i18n::tr;
use rune::{El, TextStyle, row, text};

/// The grey a chip tints what's behind it with.
const GREY: u32 = 0x97979f;

pub(super) fn view(w: &Window, message: &ChatMessage) -> El {
    let look = &w.look;
    let mut chips = row().w_full().flex_wrap().gap(4.0).py(4.0);
    let emoji_pictures = (message.reactions.len() > 2 && message.emoji.len() > 2).then(|| {
        let mut map = std::collections::HashMap::with_capacity(message.emoji.len());
        for emoji in &message.emoji {
            map.entry(emoji.text.as_str())
                .or_insert(emoji.picture.as_str());
        }
        map
    });
    for reaction in &message.reactions {
        // One of your own keeps its tint under the pointer.
        let (ground, hovered, edge, ink) = if reaction.mine {
            (
                look.accent.alpha(0.24),
                look.accent.alpha(0.32),
                look.accent,
                look.text,
            )
        } else {
            (
                rgb(GREY).alpha(0.12),
                rgb(GREY).alpha(0.2),
                rgb(GREY).alpha(0.0),
                look.secondary,
            )
        };
        let picture = match &emoji_pictures {
            Some(map) => map.get(reaction.key.as_str()).copied(),
            None => message
                .emoji
                .iter()
                .find(|emoji| emoji.text == reaction.key)
                .map(|emoji| emoji.picture.as_str()),
        };
        let face = picture
            .and_then(|picture| w.icon(Some(picture), 20.0, 2.0))
            .unwrap_or_else(|| {
                text(reaction_label(&reaction.key))
                    .font(w.look.size.body())
                    .color(look.text)
            });
        let mut chip = row()
            .h(30.0)
            .px(7.0)
            .gap(6.0)
            .items_center()
            .radius(8.0)
            .fill(ground)
            .border(1.0, edge)
            .child(face)
            .child(
                text(reaction.count.to_string())
                    .font(w.look.size.scaled(TextStyle::new(14.0, 600.0)))
                    .color(ink),
            );
        if message.can_react && !message.deleted {
            let item = message.item.clone();
            let key = reaction.key.clone();
            chip = chip
                .key(format!("reaction/{item}/{key}"))
                .role("button")
                .label(reaction_label(&key))
                .focusable(true)
                .hover(hovered)
                .on_press(move |w: &mut Window, tx: &mut rune::Tx| {
                    w.felt(tx);
                    w.areas.messages.quick_cache = None;
                    w.dispatch(Action::React {
                        item: item.clone(),
                        key: key.clone(),
                    });
                });
        }
        let chip = icebreak_rune_kit::motion::pop(w.plugin_emoji_chip(chip, &reaction.key));
        chips = chips.child(super::reaction_tip::on_chip(
            w,
            chip,
            &message.item,
            &reaction.key,
        ));
    }
    if !message.deleted && super::actions::can_add_reaction(w, message) {
        use icebreak_rune_composer::picker::{PickerTarget, WindowPicker2};
        use icebreak_rune_kit::icons;
        let item = message.item.clone();
        chips = chips.child(
            icons::ghost_button(
                look,
                format!("reaction-add/{item}"),
                &icons::SMILE_PLUS,
                tr("Add Reaction"),
                (30., 20.),
                look.secondary,
                Some(move |w: &mut Window| {
                    w.open_emoji_picker_for(PickerTarget::React(item.clone()));
                }),
            )
            .w(34.)
            .radius(8.0)
            .fill(rgb(GREY).alpha(0.12))
            .hover(rgb(GREY).alpha(0.2)),
        );
    }
    chips
}

/// A reaction's emoji, or a custom emoji's name until its picture is
/// ported (`name:id`).
fn reaction_label(key: &str) -> String {
    match key.split_once(':') {
        Some((name, _)) => format!(":{name}:"),
        None => key.to_owned(),
    }
}
