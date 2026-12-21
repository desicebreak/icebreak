//! User Settings' Messages page.

use icebreak_app_state::Action;
use icebreak_text::i18n::{self, tr};
use rune::{El, col, row, text};

use super::{
    catalog::{Card, Key},
    desktop::flag_switch,
    form::{self, Words},
    voice::linked,
};
use icebreak_rune_kit::{widgets::avatar, window::Window};

/// Messages: how messages show, what sending one tells others, and the
/// shortcuts around them.
pub(super) fn messages_page(w: &Window) -> El {
    let look = &w.look;
    let prefs = &w.prefs;
    let sample = row()
        .key("settings/messages/sample")
        .w_full()
        .padding(14.0)
        .gap(12.0)
        .items_center()
        .radius(8.0)
        .fill(look.raised)
        .child(avatar(w, None, "Icebreak", 36.0, None, look.raised))
        .child(
            text(tr("Thinking co-op after nine, if people are up for it."))
                .font(super::accessibility::chat_font(w))
                .color(look.text)
                .grow(1.0)
                .wrap(),
        );
    let compact = prefs.message_display_compact;
    let avatars_on = prefs.flag("display_compact_avatars", false);
    let avatars = if compact {
        flag_switch(w, "settings/compact-avatars", Key::CompactAvatars)
    } else {
        form::setting_with(
            w,
            "settings/compact-avatars",
            Key::CompactAvatars,
            Words {
                hint: Some(tr(
                    "To hide avatars, go to Accessibility and select Compact under Chat Message Display.",
                )),
                ..Words::default()
            },
            Some(form::pill(w, !compact || avatars_on)),
            None,
        )
    };
    let display = vec![
        flag_switch(w, "settings/link-previews", Key::LinkPreviews),
        avatars,
        flag_switch(w, "settings/collapse-long", Key::CollapseLong),
        flag_switch(w, "settings/extra-formatting", Key::ExtraFormatting),
        flag_switch(w, "settings/code-line-numbers", Key::CodeLineNumbers),
        flag_switch(w, "settings/boost-gems", Key::BoostGems),
    ];
    let networks =
        if icebreak_app_state::signs_in(icebreak_model::network::Network::Matrix) && linked(w) {
            tr("Discord and Matrix show")
        } else if icebreak_app_state::signs_in(icebreak_model::network::Network::Matrix) {
            tr("Matrix shows")
        } else {
            tr("Discord shows")
        };
    let typing_hint = i18n::fill(
        tr("{} \"typing...\" while you write. Others still show here when they type."),
        &[&networks],
    );
    let sharing = prefs.flag("share_typing", true);
    let sending = vec![
        form::switch_with(
            w,
            "settings/share-typing",
            Key::ShareTyping,
            Words {
                hint: Some(&typing_hint),
                ..Words::default()
            },
            sharing,
            |w| {
                w.prefs.toggle("share_typing", true);
            },
        ),
        form::switch(
            w,
            "settings/reply-ping",
            Key::ReplyPing,
            prefs.reply_ping,
            |w| {
                let next = !w.prefs.reply_ping;
                w.prefs.set_reply_ping(next);
                w.dispatch(Action::ReplyPing(next));
            },
        ),
        form::switch(
            w,
            "settings/strip-tracking",
            Key::StripTracking,
            prefs.strip_tracking,
            |w| {
                let next = !w.prefs.strip_tracking;
                w.prefs.set_strip_tracking(next);
                w.dispatch(Action::StripTracking(next));
            },
        ),
    ];
    let shortcuts = vec![
        flag_switch(w, "settings/peek-channels", Key::PeekChannels),
        flag_switch(w, "settings/reaction-digits", Key::ReactionDigits),
        flag_switch(w, "settings/dm-search-switcher", Key::DmSearchSwitcher),
    ];
    col()
        .w_full()
        .gap(16.0)
        .child(sample)
        .child(form::card(w, Card::MessageDisplay, display))
        .child(form::card(w, Card::MessageSending, sending))
        .child(form::card(w, Card::MessageShortcuts, shortcuts))
}
