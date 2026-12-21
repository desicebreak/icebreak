//! Inline voice message playback card in the timeline: play/pause button,
//! clickable waveform progress bars, elapsed/total duration, speed cycle, and
//! mute toggle.

use icebreak_app_state::Action;
use icebreak_model::chat::{ChatMessage, VoiceMessage};
use icebreak_rune_kit::icons;
use icebreak_text::i18n::tr;
use rune::{El, col, el, row, text};

use icebreak_rune_kit::widgets::{Kind, small_button};
use icebreak_rune_kit::{look::type_, window::Window};

const BARS: usize = 28;
const MAX_BAR_H: f32 = 24.0;
const MIN_BAR_H: f32 = 4.0;

pub fn view(w: &Window, message: &ChatMessage, voice: &VoiceMessage) -> El {
    let look = &w.look;
    let state = w.client.state();
    let active = state
        .voice_message
        .as_ref()
        .filter(|p| p.item == message.item);
    let playing = active.is_some_and(|p| p.playing);
    let loading = active.is_some_and(|p| p.loading);
    let pos_ms = active.map_or(0, |p| p.position_ms);
    let duration_ms = voice.duration_ms.max(1);
    let progress = (pos_ms as f32 / duration_ms as f32).clamp(0.0, 1.0);
    let tuning = state.voice_tuning;

    let toggle_icon = if loading {
        &icons::ELLIPSIS
    } else if playing {
        &icons::PAUSE
    } else {
        &icons::PLAY
    };
    let toggle_item = message.item.clone();
    let play_btn = icons::icon_button(
        look,
        format!("voice-msg/toggle/{}", message.item),
        toggle_icon,
        if playing { tr("Pause") } else { tr("Play") },
        Kind::Primary,
        move |w| w.dispatch(Action::ToggleVoiceMessage(toggle_item.clone())),
    )
    .label(if playing { tr("Pause") } else { tr("Play") });

    let mut wave = row().gap(2.0).items_center().h(MAX_BAR_H);
    for bar in 0..BARS {
        let frac = (bar as f32 + 0.5) / BARS as f32;
        let sample = sample_wave(&voice.waveform, bar, BARS);
        let h = MIN_BAR_H + (MAX_BAR_H - MIN_BAR_H) * sample;
        let seek_item = message.item.clone();
        let seek_frac = bar as f32 / BARS as f32;
        let color = if frac <= progress && active.is_some() {
            look.accent
        } else {
            look.faint
        };
        wave = wave.child(
            el().key(format!("voice-msg/bar/{}/{bar}", message.item))
                .role("button")
                .label(tr("Seek"))
                .focusable(true)
                .w(4.0)
                .h(h)
                .radius(2.0)
                .fill(color)
                .hover(look.text)
                .on_press(move |w: &mut Window| {
                    w.dispatch(Action::MoveVoiceMessage(seek_item.clone(), seek_frac));
                }),
        );
    }

    let time_text = if active.is_some() {
        format!("{} / {}", format_ms(pos_ms), format_ms(voice.duration_ms))
    } else {
        format_ms(voice.duration_ms)
    };
    let speed_label = if (tuning.speed - 1.5).abs() < 0.05 {
        "1.5×"
    } else if (tuning.speed - 2.0).abs() < 0.05 {
        "2×"
    } else {
        "1×"
    };
    let muted = tuning.muted;

    let mut card = col()
        .key(format!("voice-msg/{}", message.item))
        .max_w(420.0)
        .px(12.0)
        .py(8.0)
        .gap(4.0)
        .radius(10.0)
        .fill(look.raised)
        .child(
            row()
                .gap(10.0)
                .items_center()
                .child(play_btn)
                .child(wave)
                .child(text(time_text).font(type_::SMALL).color(look.secondary))
                .child(small_button(
                    look,
                    format!("voice-msg/speed/{}", message.item),
                    speed_label,
                    Kind::Plain,
                    |w| w.dispatch(Action::CycleVoiceMessageSpeed),
                ))
                .child(
                    icons::icon_button(
                        look,
                        format!("voice-msg/mute/{}", message.item),
                        if muted {
                            &icons::VOLUME_OFF
                        } else {
                            &icons::VOICE
                        },
                        if muted { tr("Unmute") } else { tr("Mute") },
                        Kind::Plain,
                        move |w| w.dispatch(Action::MuteVoiceMessages(!muted)),
                    )
                    .label(if muted { tr("Unmute") } else { tr("Mute") }),
                ),
        );

    if let Some(err) = active.and_then(|p| p.error.as_deref()) {
        card = card.child(text(err.to_owned()).font(type_::SMALL).color(look.danger));
    }
    card
}

fn sample_wave(waveform: &[u8], bar: usize, total: usize) -> f32 {
    if waveform.is_empty() {
        return 0.45;
    }
    let idx = (bar * waveform.len()) / total.max(1);
    let value = waveform[idx.min(waveform.len() - 1)];
    f32::from(value) / 255.0
}

fn format_ms(ms: u64) -> String {
    let secs = ms / 1000;
    format!("{}:{:02}", secs / 60, secs % 60)
}
