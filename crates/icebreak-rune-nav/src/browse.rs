//! Discord's Browse Channels for a Community server, in place of a
//! conversation: a search of the channels' names, then the channels under
//! their categories' headings, each with a box ticked while the channel
//! list follows it and a button that opens it; a category's Follow category
//! switch follows every channel in it, whose boxes then change only with it.

use icebreak_app_state::{Action, BrowseChannels, BrowsedChannel, BrowsedKind, OverlayAction};
use icebreak_text::i18n::tr;
use rune::{El, ScrollSpec, col, el, row, text, text_input};

use icebreak_rune_kit::widgets::{Kind, line, small_button};
use icebreak_rune_kit::{look::type_, window::Window};

const ROW: f32 = 56.0;

pub fn view(w: &Window, browse: &BrowseChannels) -> El {
    let look = &w.look;
    let has_onboarding = w
        .client
        .state()
        .servers
        .iter()
        .any(|server| server.id == browse.server && server.onboarding);
    let mut header = row()
        .key("browse/header")
        .w_full()
        .h(48.0)
        .px(16.0)
        .gap(8.0)
        .items_center()
        .child(
            text(tr("Browse Channels"))
                .font(type_::TITLE)
                .color(look.text)
                .grow(1.0)
                .truncate(),
        );
    if has_onboarding {
        let server = browse.server.clone();
        header = header.child(small_button(
            look,
            "browse/customize",
            tr("Customize"),
            Kind::Plain,
            move |w| {
                w.dispatch(Action::Overlay(OverlayAction::OpenOnboarding {
                    server: server.clone(),
                    edit_prompts: true,
                }));
            },
        ));
    }
    let filter = &w.areas.menus.browse_filter;
    let query = filter.text.trim().to_lowercase();
    let mut list = col().w_full().gap(2.0);
    let mut heading: Option<&BrowsedChannel> = None;
    let mut shown = 0;
    for channel in &browse.rows {
        if channel.kind == BrowsedKind::Category {
            heading = Some(channel);
            continue;
        }
        if !channel.name.to_lowercase().contains(&query) {
            continue;
        }
        if let Some(category) = heading.take() {
            list = list.child(category_heading(w, category, shown > 0));
        }
        list = list.child(channel_row(w, channel));
        shown += 1;
    }
    let mut page = col().w_full().padding(16.0).gap(8.0).child(
        text_input(filter, type_::BODY)
            .key("browse/filter")
            .label(tr("Search channels"))
            .placeholder(tr("Search channels"), look.faint)
            .w_full()
            .padding(10.0)
            .fill(look.field)
            .radius(8.0)
            .color(look.text)
            .on_edit(|w: &mut Window| &mut w.areas.menus.browse_filter),
    );
    if shown == 0 {
        page = page.child(
            text(if query.is_empty() {
                tr("There are no channels to browse.")
            } else {
                tr("No channel's name matches that.")
            })
            .font(type_::ROW)
            .color(look.secondary),
        );
    }
    col()
        .key("browse/screen")
        .grow(1.0)
        .shrink()
        .min_w(0.0)
        .h_full()
        .min_h(0.0)
        .fill(look.chat)
        .child(header)
        .child(line(look))
        .child(
            col()
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(page)
                .child(el().w_full().px(16.0).pb(16.0).child(list)),
        )
}

/// A category's heading with its Follow category switch.
fn category_heading(w: &Window, category: &BrowsedChannel, gap: bool) -> El {
    let look = &w.look;
    let (id, follow) = (category.id.clone(), !category.followed);
    row()
        .w_full()
        .h(44.0)
        .mt(if gap { 16.0 } else { 0.0 })
        .px(12.0)
        .gap(12.0)
        .items_center()
        .child(
            text(category.name.as_str())
                .font(type_::TITLE)
                .color(look.text)
                .grow(1.0)
                .truncate(),
        )
        .child(
            row()
                .key(format!("browse/follow/{}", category.id))
                .role("switch")
                .label(tr("Follow category"))
                .focusable(true)
                .gap(8.0)
                .items_center()
                .on_press(move |w: &mut Window| {
                    w.dispatch(Action::Overlay(OverlayAction::BrowseFollow {
                        room: id.clone(),
                        follow,
                    }));
                })
                .child(
                    text(if category.followed { "☑" } else { "☐" })
                        .font(type_::ROW)
                        .color(look.accent),
                )
                .child(
                    text(tr("Follow category"))
                        .font(type_::ROW)
                        .color(look.secondary),
                ),
        )
}

/// A channel: its icon, name and topic, its button, and its box; a click
/// ticks the box or clears it, unless its category follows it.
fn channel_row(w: &Window, channel: &BrowsedChannel) -> El {
    let look = &w.look;
    let glyph = match channel.kind {
        BrowsedKind::Voice => "🔊",
        BrowsedKind::Forum => "💬",
        _ => "#",
    };
    let mut words = col().grow(1.0).min_w(0.0).gap(2.0).child(
        text(channel.name.as_str())
            .font(type_::NAME)
            .color(if channel.by_category {
                look.muted
            } else {
                look.text
            })
            .truncate(),
    );
    if !channel.topic.is_empty() {
        words = words.child(
            text(channel.topic.as_str())
                .font(type_::SMALL)
                .color(look.muted)
                .truncate(),
        );
    }
    let label = match channel.kind {
        BrowsedKind::Voice => tr("Join"),
        BrowsedKind::Forum => tr("Open"),
        _ => tr("View"),
    };
    let (view_id, follow_id, follow) = (channel.id.clone(), channel.id.clone(), !channel.followed);
    let mut face = row()
        .key(format!("browse/row/{}", channel.id))
        .w_full()
        .h(ROW)
        .px(12.0)
        .gap(12.0)
        .items_center()
        .radius(8.0)
        .child(text(glyph).font(type_::ROW).color(look.muted))
        .child(words)
        .child(small_button(
            look,
            format!("browse/view/{}", channel.id),
            label,
            Kind::Plain,
            // As a click on the channel in the list: a voice channel's Join
            // joins its call.
            move |w| w.dispatch(Action::SelectRoom(view_id.clone())),
        ))
        .child(
            text(if channel.followed { "☑" } else { "☐" })
                .font(type_::ROW)
                .color(look.accent),
        );
    if channel.by_category {
        face = face.help(tr(
            "You must unfollow this category to add or remove specific channels.",
        ));
    } else {
        face = face
            .role("checkbox")
            .label(channel.name.as_str())
            .focusable(true)
            .hover(look.raised)
            .on_press(move |w: &mut Window| {
                w.dispatch(Action::Overlay(OverlayAction::BrowseFollow {
                    room: follow_id.clone(),
                    follow,
                }));
            });
    }
    face
}
