//! Plugin sprite overlays (`AppState::plugin_overlays`).
//!
//! Renders positioned sprites from each plugin's `OverlaySet`, dispatching
//! `Input::OverlayClick` for sprites marked `clickable`.

use icebreak_app_state::{Action, OverlayAction};
use icebreak_plugins_ui::Input;
use rune::{El, el, text};

use icebreak_rune_kit::{look::type_, window::Window};

pub fn has_any(w: &Window) -> bool {
    w.client
        .state()
        .plugin_overlays
        .values()
        .any(|set| !set.sprites.is_empty())
}

pub fn layer(w: &Window) -> Option<El> {
    if !has_any(w) {
        return None;
    }
    let look = &w.look;
    let mut root = el()
        .key("plugin-overlays")
        .absolute(0.0, 0.0)
        .w_full()
        .h_full();
    for (plugin_id, set) in &w.client.state().plugin_overlays {
        for sprite in &set.sprites {
            let width = sprite.width.unwrap_or(32.0).max(8.0);
            let height = sprite.height.unwrap_or(32.0).max(8.0);
            let alpha = sprite.opacity.unwrap_or(1.0).clamp(0.0, 1.0);
            let key = format!("plugin-overlay/{plugin_id}/{}", sprite.id);
            let mut node = el()
                .key(key)
                .absolute(sprite.x, sprite.y)
                .size(width, height)
                .radius(4.0)
                .fill(look.accent.alpha(0.18 * alpha))
                .border(1.0, look.accent.alpha(0.55 * alpha))
                .center()
                .child(
                    text(&sprite.id)
                        .font(type_::SMALL)
                        .color(look.text.alpha(alpha))
                        .truncate(),
                );
            if sprite.clickable {
                let p = plugin_id.clone();
                let id = sprite.id.clone();
                node = node.on_press(move |w: &mut Window| {
                    w.dispatch(Action::Overlay(OverlayAction::PluginInput(
                        Input::OverlayClick {
                            plugin: p.clone(),
                            id: id.clone(),
                        },
                    )));
                });
            }
            root = root.child(node);
        }
    }
    Some(root)
}
