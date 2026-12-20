//! The open conversation: its header, its messages, who is typing and the
//! composer (docs/client/timeline.md, docs/client/writing.md).

#[cfg(not(feature = "plugins"))]
use crate::plugins::look::WindowPluginsLook;
#[cfg(feature = "plugins")]
use crate::plugins::look::on::WindowPluginsLookOn;
#[cfg(feature = "plugins")]
use crate::plugins::row_drag::WindowPluginsRowDrag;
#[cfg(feature = "plugins")]
use crate::plugins::tabs::WindowPluginsTabs;
use crate::theme_art::WindowThemeArt;
use icebreak_core::i18n::tr;
use rune::{El, col, el, row, text};

use super::{kit::line, timeline};
use crate::{look::type_, plugins::look::Part, window::Window};

pub fn view(w: &Window, members: bool) -> El {
    let look = &w.look;
    let state = w.client.state();
    let Some(room) = state
        .selected
        .as_deref()
        .and_then(|id| state.rooms.iter().find(|room| room.id == id))
    else {
        return col()
            .key("conversation")
            .grow(1.0)
            .h_full()
            .center()
            .fill(look.chat)
            .child(
                text("Pick a conversation")
                    .font(type_::TITLE)
                    .color(look.muted),
            );
    };
    let header = if w.plugin_hides(Part::Header) {
        el().h(0.0)
    } else {
        super::header::bar(w, room, members)
    };
    let mut conversation = col()
        .key("conversation")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .h_full()
        .min_h(0.0)
        .fill(look.chat)
        .children(w.art_under(icebreak_themes::themes::package::art::ArtSurface::Chat))
        .children(w.plugin_strip(false))
        .child(header)
        .child(line(look));
    if let Some(bar) = super::signin_matrix::verify_banner(w) {
        conversation = conversation.child(bar);
    }
    if let Some(bar) = super::forum::post_bar(w) {
        conversation = conversation.child(bar);
    }
    if let Some(banners) = super::mfa::global_banners(w) {
        conversation = conversation.child(banners);
    }
    if let Some(banner) = super::onboarding::banner(w) {
        conversation = conversation.child(banner);
    }
    if let Some(banner) = crate::plugins::plugin_banner(w) {
        conversation = conversation.child(banner);
    }
    if state.preview {
        conversation = conversation.child(
            row()
                .key("preview/banner")
                .w_full()
                .px(16.0)
                .py(8.0)
                .fill(look.raised)
                .child(
                    text(tr(
                        "Local preview: sample data. Nothing leaves this computer.",
                    ))
                    .font(type_::SMALL)
                    .color(look.secondary)
                    .wrap(),
                ),
        );
    }
    if room.voice && !room.direct && !state.voice_chat {
        return conversation.child(super::voice::stage(w, room));
    }
    if room.forum
        && let Some(forum) = state.forum()
    {
        return conversation.child(super::forum::view(w, room, forum));
    }
    if let Some(call) = super::call::dm::panel(w) {
        conversation = conversation.child(call);
    }
    conversation = conversation.child(timeline::view(w));
    if state.detached {
        conversation = conversation.child(detached_bar(w));
    }
    conversation = if let Some(url) = &w.leaving {
        conversation.child(super::link_tip::leaving(w, url))
    } else {
        conversation.child(super::actions::reply(
            w,
            super::chrome::composer::view(w, room),
        ))
    };
    conversation
        .children(w.plugin_strip(true))
        .children(w.plugin_row_zone())
}

fn detached_bar(w: &Window) -> El {
    use super::kit::{Kind, small_button};
    let look = &w.look;
    row()
        .key("timeline/detached")
        .w_full()
        .px(16.0)
        .py(8.0)
        .gap(12.0)
        .items_center()
        .fill(look.raised)
        .child(
            text(tr("You're viewing older messages"))
                .font(type_::SMALL)
                .color(look.secondary)
                .grow(1.0)
                .truncate(),
        )
        .child(small_button(
            look,
            "timeline/jump-present",
            tr("Jump to present"),
            Kind::Primary,
            |w| w.dispatch(icebreak_core::application::Action::JumpToPresent),
        ))
}
