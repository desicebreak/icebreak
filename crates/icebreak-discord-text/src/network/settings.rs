//! What the person sets for Discord under Settings → Networks, and what
//! applying each does: how voice packets are marked, what is sent before a
//! call finds its address, and the proxy Discord's connections go through.

use std::sync::{Mutex, PoisonError};

use icebreak_protocol::backend::{SettingKind, SettingSpec, SettingValue};
use icebreak_text::i18n::later;

use crate::discord_network::Connection;

const fn text(
    key: &'static str,
    label: &'static str,
    help: &'static str,
    placeholder: &'static str,
) -> SettingSpec {
    SettingSpec {
        key,
        label,
        help,
        kind: SettingKind::Text { placeholder },
        restart: false,
    }
}

const fn toggle(key: &'static str, label: &'static str, help: &'static str) -> SettingSpec {
    SettingSpec {
        key,
        label,
        help,
        kind: SettingKind::Toggle { default: false },
        restart: false,
    }
}

pub(super) static SETTINGS: &[SettingSpec] = &[
    #[cfg(any(windows, target_os = "linux"))]
    toggle(
        "voice_priority",
        later("Quality of Service high packet priority"),
        later(
            "Hints to your router that voice packets are high priority. Some routers or internet service providers may misbehave when this is set. Takes effect when you rejoin the call.",
        ),
    ),
    toggle(
        "voice_prime",
        later("Send packets before joining a call"),
        later(
            "Some networks that block calls let them through after a few small packets. Before a call connects, sends the packets below to the voice server, then waits, as Discord Drover does. Joining a call takes the wait longer.",
        ),
    ),
    text(
        "prime_packets",
        later("Packets"),
        later("In hex, each set apart by a comma. Empty sends 00, 01, as Drover does."),
        "00, 01",
    ),
    text(
        "prime_extra",
        later("A packet of your own"),
        later("In hex, sent before the packets above."),
        "",
    ),
    text(
        "prime_delay_ms",
        later("Wait before the call finds its address"),
        later("In milliseconds, at most 500. Empty waits 50, as Drover does."),
        "50",
    ),
    SettingSpec {
        restart: true,
        ..text(
            "proxy",
            later("Proxy"),
            later(
                "For Discord's messages, pictures, captchas and the connections calls start with: http://, socks5:// or socks5h://, with a login if it needs one. A call's sound and video don't go through it. Use only a proxy you trust. socks5h:// lets the proxy look up Discord's addresses, where your network's lookups are blocked. Empty connects directly.",
            ),
            "socks5://127.0.0.1:1080",
        )
    },
];

/// What has been applied so far, so one setting's change keeps the rest.
static CURRENT: Mutex<Connection> = Mutex::new(Connection {
    voice_prime: false,
    prime_packets: None,
    prime_extra: String::new(),
    prime_delay_ms: None,
    proxy: String::new(),
});

/// Applies one setting; refused, with why, when it can't be used.
pub(super) fn apply(key: &str, value: &SettingValue) -> Result<(), String> {
    let mut current = CURRENT.lock().unwrap_or_else(PoisonError::into_inner);
    let mut next = current.clone();
    let optional = |text: &str| (!text.trim().is_empty()).then(|| text.trim().to_owned());
    match (key, value) {
        ("voice_priority", SettingValue::Toggle(on)) => {
            icebreak_discord_voice_net::voice_qos::set_enabled(*on);
            return Ok(());
        }
        ("voice_prime", SettingValue::Toggle(on)) => next.voice_prime = *on,
        ("prime_packets", SettingValue::Text(text)) => next.prime_packets = optional(text),
        ("prime_extra", SettingValue::Text(text)) => text.trim().clone_into(&mut next.prime_extra),
        ("prime_delay_ms", SettingValue::Text(text)) => {
            next.prime_delay_ms = match optional(text) {
                None => None,
                Some(ms) => Some(ms.parse().map_err(|_| "A number of milliseconds")?),
            };
        }
        ("proxy", SettingValue::Text(text)) => text.trim().clone_into(&mut next.proxy),
        _ => return Err(format!("Discord has no setting {key} that takes that")),
    }
    next.check()?;
    next.apply();
    *current = next;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(key: &str, value: &str) -> Result<(), String> {
        apply(key, &SettingValue::Text(value.into()))
    }

    #[test]
    fn each_text_setting_is_checked_before_it_is_kept() {
        assert!(text("prime_extra", "zz").is_err());
        assert!(text("prime_delay_ms", "9999").is_err());
        assert!(text("prime_delay_ms", "soon").is_err());
        assert!(text("proxy", "bogus").is_err());
        assert!(text("prime_extra", "de ad").is_ok());
        assert!(text("prime_extra", "").is_ok());
        assert!(text("proxy", "").is_ok());
        assert!(apply("prime_extra", &SettingValue::Toggle(true)).is_err());
        assert!(apply("nothing", &SettingValue::Toggle(true)).is_err());
    }

    #[test]
    fn every_spec_takes_the_value_it_defaults_to() {
        for spec in SETTINGS {
            assert!(
                spec.kind.accepts(&spec.kind.default_value()),
                "{}",
                spec.key
            );
        }
    }
}
