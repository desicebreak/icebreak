//! The open conversation: its header, its messages, who is typing and the
//! composer (docs/client/timeline.md, docs/client/writing.md).

use icebreak_rune_kit::theme_art::WindowThemeArt;
#[cfg(not(feature = "plugins"))]
use icebreak_rune_plugins_ui::look::WindowPluginsLook;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::look::on::WindowPluginsLookOn;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::row_drag::WindowPluginsRowDrag;
#[cfg(feature = "plugins")]
use icebreak_rune_plugins_ui::tabs::WindowPluginsTabs;
use icebreak_text::i18n::tr;
use rune::{El, col, el, row, text};

use super::timeline;
use icebreak_rune_kit::widgets::line;
use icebreak_rune_kit::{look::type_, window::Window};
use icebreak_rune_plugins_ui::look::Part;

pub fn view(w: &Window, members: bool, roster: Option<El>) -> El {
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
    let conversation = col()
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
    let body = body(w, room);
    match roster {
        Some(list) => conversation.child(
            row()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .child(body)
                .child(el().w(1.0).h_full().fill(look.line.alpha(0.5)))
                .child(list),
        ),
        None => conversation.child(body),
    }
}

fn body(w: &Window, room: &icebreak_model::chat::ChatRoom) -> El {
    let look = &w.look;
    let state = w.client.state();
    let mut conversation = col()
        .key("conversation")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .min_h(0.0);
    if let Some(bar) = icebreak_rune_settings::verify::verify_banner(w) {
        conversation = conversation.child(bar);
    }
    if let Some(bar) = super::forum::post_bar(w) {
        conversation = conversation.child(bar);
    }
    if let Some(banners) = icebreak_rune_settings::mfa::global_banners(w) {
        conversation = conversation.child(banners);
    }
    if let Some(banner) = icebreak_rune_server_admin::onboarding::banner(w) {
        conversation = conversation.child(banner);
    }
    if let Some(banner) = icebreak_rune_plugins_ui::plugin_banner(w) {
        conversation = conversation.child(banner);
    }
    if state.preview {
        conversation = conversation.child(
            row()
                .key("preview/banner")
                .w_full()
                .px(16.0)
                .py(8.0)
                .items_center()
                .gap(10.0)
                .fill(look.raised)
                .child(icebreak_rune_kit::icons::draw(
                    &icebreak_rune_kit::icons::TRIANGLE_ALERT,
                    16.0,
                    look.accent,
                ))
                .child(
                    text(tr(
                        "Local preview: sample data. Nothing leaves this device.",
                    ))
                    .font(rune::TextStyle::new(14.0, 500.0))
                    .shrink()
                    .min_w(0.0)
                    .color(look.secondary)
                    .wrap(),
                ),
        );
    }
    if room.voice && !room.direct && !state.voice_chat {
        return conversation.child(icebreak_rune_calls::voice::stage(w, room));
    }
    if room.forum
        && let Some(forum) = state.forum()
    {
        return conversation.child(super::forum::view(w, room, forum));
    }
    if let Some(call) = icebreak_rune_calls::call::dm::panel(w) {
        conversation = conversation.child(call);
    }
    conversation = conversation.child(timeline::view(w));
    if state.detached {
        conversation = conversation.child(detached_bar(w));
    }
    // A phone asks over the whole window instead: a panel may have the page.
    conversation = if let Some(url) = w.leaving.as_ref().filter(|_| !w.compact()) {
        conversation.child(icebreak_rune_kit::link_tip::leaving(w, url))
    } else {
        conversation.child(super::actions::reply(
            w,
            icebreak_rune_composer::chrome::composer::view(w, room),
        ))
    };
    conversation
        .children(w.plugin_strip(true))
        .children(w.plugin_row_zone())
}

fn detached_bar(w: &Window) -> El {
    use icebreak_rune_kit::widgets::{Kind, small_button};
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
            |w| {
                w.dispatch(icebreak_app_state::Action::JumpToPresent);
                w.areas.messages.place.to_end = true;
            },
        ))
}
