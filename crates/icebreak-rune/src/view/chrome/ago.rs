//! How long ago, as Discord words it.

use icebreak_core::i18n::{self, tr};

/// How long ago `at_ms` was at `now_ms`: seconds, minutes, hours or days,
/// then `>30d ago` and `>1y ago`.
pub(crate) fn ago(at_ms: u64, now_ms: u64) -> String {
    let seconds = now_ms.saturating_sub(at_ms) / 1000;
    match seconds {
        seconds if seconds < 60 => i18n::fill(tr("{}s ago"), &[&seconds]),
        seconds if seconds < 3600 => i18n::fill(tr("{}m ago"), &[&(seconds / 60)]),
        seconds if seconds < 86400 => i18n::fill(tr("{}h ago"), &[&(seconds / 3600)]),
        seconds if seconds <= 30 * 86400 => i18n::fill(tr("{}d ago"), &[&(seconds / 86400)]),
        seconds if seconds < 365 * 86400 => tr(">30d ago").into(),
        _ => tr(">1y ago").into(),
    }
}

#[cfg(test)]
mod tests {
    use super::ago;

    #[test]
    fn a_threads_time_reads_as_discords() {
        let now = 400 * 86_400_000;
        assert_eq!(ago(now - 5_000, now), "5s ago");
        assert_eq!(ago(now - 120_000, now), "2m ago");
        assert_eq!(ago(now - 3 * 3_600_000, now), "3h ago");
        assert_eq!(ago(now - 30 * 86_400_000, now), "30d ago");
        assert_eq!(ago(now - 31 * 86_400_000, now), ">30d ago");
        assert_eq!(ago(0, now), ">1y ago");
    }
}
