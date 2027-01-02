//! Accessibility, laid out as Discord's page: a preview, the text size in
//! chat and the scroll speed, Discord's Chat Message Display and Space
//! Between Message Groups, and reduced motion with when GIFs, emoji and
//! stickers play. Kept in `layout.toml`.

use icebreak_text::i18n::tr;
use rune::{El, Haptic, ImpactStrength, TextStyle, col, row, text};

use super::{
    catalog::{Card, Key},
    desktop::flag_switch,
    form::{self, Words},
};
use icebreak_rune_kit::{
    look::type_,
    mobile::Vibration,
    prefs::applied::{GROUP_SPACINGS, SCROLL_SPEEDS, TEXT_SIZES},
    window::Window,
};

/// When animated images play, as `animate` keeps it.
const ANIMATES: [&str; 4] = ["focused", "always", "never", "hover"];

/// Messages' text size in pixels, as the window draws it.
pub(super) fn text_px(w: &Window) -> u8 {
    w.prefs.chat_text_px()
}

/// The font messages are drawn in at the size chosen.
pub(super) fn chat_font(w: &Window) -> TextStyle {
    w.look.size.body()
}

/// Whether motion is reduced: the desktop's wish while synced to it, the
/// person's choice otherwise.
pub(super) fn reduced_motion(w: &Window) -> bool {
    if w.prefs.flag("sync_reduced_motion", w.touch()) {
        w.around.reduced_motion()
    } else {
        w.prefs.flag("reduce_motion", false)
    }
}

/// Reduced motion chosen here or on Themes: the person's own choice,
/// which stops following the desktop.
pub(super) fn choose_reduced_motion(w: &mut Window, on: bool) {
    w.prefs.put("reduce_motion", &on);
    if w.prefs.flag("sync_reduced_motion", w.touch()) {
        w.prefs.put("sync_reduced_motion", &false);
    }
    w.prefs.put("animate_stilled", &reduced_motion(w));
}

pub(super) fn page(w: &Window) -> El {
    let look = &w.look;
    let font = chat_font(w);
    let preview = col()
        .key("settings/accessibility/preview")
        .w_full()
        .gap(6.0)
        .child(text(tr("Preview")).font(type_::HEADING).color(look.muted))
        .child(
            col()
                .w_full()
                .padding(14.0)
                .gap(4.0)
                .radius(8.0)
                .fill(look.raised)
                .child(
                    text(tr("what happened to all the beans"))
                        .font(font)
                        .color(look.text),
                )
                .child(
                    row()
                        .w_full()
                        .child(text(tr("here's a link ")).font(font).color(look.text))
                        .child(
                            text("https://discord.com/accessibility")
                                .font(font)
                                .color(look.accent)
                                .truncate(),
                        ),
                ),
        );
    col()
        .w_full()
        .gap(16.0)
        .child(preview)
        .child(form::card(w, Card::Reading, reading(w)))
        .child(form::card(w, Card::Density, density(w)))
        .child(form::card(w, Card::Motion, motion(w)))
        .child(form::card(w, Card::Animations, animations(w)))
}

fn reading(w: &Window) -> Vec<El> {
    let px = text_px(w);
    let at = TEXT_SIZES.iter().position(|size| *size == px).unwrap_or(2);
    let size = form::setting(
        w,
        "settings/text-size",
        Key::TextSize,
        Some(
            form::stepper(
                w,
                "settings/text-size",
                format!("{px}px"),
                move |w| {
                    let to = TEXT_SIZES[at.saturating_sub(1)];
                    w.prefs.put("chat_text_size", &to);
                },
                move |w| {
                    let to = TEXT_SIZES[(at + 1).min(TEXT_SIZES.len() - 1)];
                    w.prefs.put("chat_text_size", &to);
                },
            )
            .label(tr("Text size in chat")),
        ),
    );
    let speed = w
        .prefs
        .get::<u16>("scroll_speed")
        .filter(|speed| SCROLL_SPEEDS.contains(speed))
        .unwrap_or(100);
    let labels: Vec<String> = SCROLL_SPEEDS.iter().map(|s| format!("{s}%")).collect();
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    let scroll = form::setting_below(
        w,
        "settings/scroll-speed",
        Key::ScrollSpeed,
        None,
        Some(
            form::choice_wide(
                w,
                "settings/scroll-speed",
                &labels,
                SCROLL_SPEEDS.iter().position(|s| *s == speed),
                |w, at| w.prefs.put("scroll_speed", &SCROLL_SPEEDS[at]),
            )
            .label(tr("Scroll speed")),
        ),
    );
    vec![size, scroll]
}

fn density(w: &Window) -> Vec<El> {
    let compact = w.prefs.message_display_compact;
    let display = form::setting(
        w,
        "settings/chat-display",
        Key::ChatDisplay,
        Some(form::choice(
            w,
            "settings/chat-display",
            &[tr("Default"), tr("Compact")],
            Some(usize::from(compact)),
            |w, at| w.prefs.set_compact(at == 1),
        )),
    );
    let spacing = w
        .prefs
        .get::<u8>("message_group_spacing")
        .filter(|px| GROUP_SPACINGS.contains(px))
        .unwrap_or(if compact { 0 } else { 16 });
    let labels: Vec<String> = GROUP_SPACINGS.iter().map(|px| format!("{px}px")).collect();
    let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
    let groups = form::setting_below(
        w,
        "settings/group-spacing",
        Key::GroupSpacing,
        None,
        Some(
            form::choice_wide(
                w,
                "settings/group-spacing",
                &labels,
                GROUP_SPACINGS.iter().position(|px| *px == spacing),
                |w, at| w.prefs.put("message_group_spacing", &GROUP_SPACINGS[at]),
            )
            .label(tr("Space between message groups")),
        ),
    );
    let mut rows = vec![display];
    if compact && w.prefs.theme.as_deref().is_some_and(|id| id.contains('/')) {
        rows.push(form::note(
            w,
            tr("Your theme lays messages out its own way, so they keep its layout."),
        ));
    }
    rows.push(groups);
    rows
}

fn motion(w: &Window) -> Vec<El> {
    let reduced = w.prefs.flag("reduce_motion", false);
    let mut rows = vec![
        form::switch(
            w,
            "settings/reduced-motion",
            Key::ReducedMotion,
            reduced,
            move |w| {
                choose_reduced_motion(w, !reduced);
            },
        ),
        flag_switch(w, "settings/sync-reduced-motion", Key::SyncReducedMotion),
    ];
    if w.touch() {
        let chosen = w.vibration();
        rows.push(form::setting_below(
            w,
            "settings/vibration",
            Key::Vibration,
            None,
            Some(
                form::choice_wide(
                    w,
                    "settings/vibration",
                    &[tr("Off"), tr("Basic"), tr("More")],
                    Vibration::ALL.iter().position(|(v, _)| *v == chosen),
                    |w, at| {
                        w.prefs.put(Vibration::KEY, &Vibration::ALL[at].1);
                        w.mobile.feels = (at > 0).then_some(Haptic::Impact(ImpactStrength::Light));
                    },
                )
                .label(tr("Vibration")),
            ),
        ));
    }
    rows
}

fn animations(w: &Window) -> Vec<El> {
    let stilled = w.prefs.flag("animate_stilled", false) && reduced_motion(w);
    let current = w.prefs.get::<String>("animate");
    let at = ANIMATES
        .iter()
        .position(|kind| current.as_deref().unwrap_or("focused") == *kind);
    let mut rows = vec![form::setting_with(
        w,
        "settings/animations",
        Key::Animations,
        Words {
            hint: stilled.then_some(tr(
                "This setting has been automatically disabled because of your Reduced Motion setting.",
            )),
            ..Words::default()
        },
        None,
        Some(form::choice_wide(
            w,
            "settings/animations",
            &[
                tr("While Icebreak is focused"),
                tr("Always"),
                tr("Never"),
                tr("On hover"),
            ],
            at,
            |w, at| w.prefs.put("animate", &ANIMATES[at]),
        )),
    )];
    for (id, key) in [
        ("settings/animate-gifs", Key::AnimateGifs),
        ("settings/animate-stickers", Key::AnimateStickers),
        ("settings/animate-emoji", Key::AnimateEmoji),
        ("settings/animate-other", Key::AnimateOther),
    ] {
        rows.push(flag_switch(w, id, key));
    }
    rows
}
