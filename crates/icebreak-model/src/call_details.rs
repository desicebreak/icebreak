//! The call's connection in words and lines, as the voice details popout
//! shows it: the pings, the loss, the graph's levels, the privacy code's
//! groups, how a shared screen goes out and how a watched one comes in,
//! and all of it as text to paste into a bug report. No toolkit in it.

mod stream;
pub use stream::{Words, diagnostics, engine_words, english, rate, sharing_rows, watching_rows};

use crate::voice::LinkStats;

/// The most pings the graph shows: five minutes of them, as the call keeps.
const SPAN: usize = 60;

/// A ping as people read it: "42 ms".
pub fn milliseconds(ping: u32) -> String {
    format!("{ping} ms")
}

/// The last ping, as the signal's tooltip and the popout say it.
pub fn last_ping(stats: &LinkStats) -> Option<String> {
    stats.pings.last().map(|&ping| milliseconds(ping.into()))
}

/// The share of packets lost, as "1.2%".
pub fn loss(stats: &LinkStats) -> Option<String> {
    stats.loss.map(|loss| format!("{loss:.1}%"))
}

pub fn average(pings: &[u16]) -> Option<u32> {
    let sum: u32 = pings.iter().copied().map(u32::from).sum();
    (!pings.is_empty()).then(|| sum / pings.len() as u32)
}

/// The last pings as parts of the ping at the graph's top, oldest first, and
/// that ping: the smallest 1, 2 or 5 times a power of ten above them all.
pub fn graph(pings: &[u16]) -> (Vec<f32>, u32) {
    let pings = &pings[pings.len().saturating_sub(SPAN)..];
    let highest = pings.iter().copied().max().map_or(0, u32::from);
    let top = [1, 2, 5]
        .into_iter()
        .flat_map(|step| (1..6).map(move |power| step * 10u32.pow(power)))
        .filter(|&top| top >= highest)
        .min()
        .unwrap_or(highest);
    let levels = pings
        .iter()
        .map(|&ping| f32::from(ping) / top as f32)
        .collect();
    (levels, top)
}

/// A privacy code in the groups of five digits it's read in.
pub fn groups(code: &str) -> Vec<String> {
    code.as_bytes()
        .chunks(5)
        .map(|group| String::from_utf8_lossy(group).into_owned())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn graphs_the_pings_up_to_a_round_top() {
        assert_eq!(graph(&[]), (Vec::new(), 10));
        assert_eq!(graph(&[25, 75]), (vec![0.25, 0.75], 100));
        assert_eq!(graph(&[10; SPAN + 5]).0.len(), SPAN);
        assert_eq!(graph(&[260]).1, 500);
        assert_eq!(graph(&[1500]).1, 2000);
    }

    #[test]
    fn reads_the_code_in_groups_of_five() {
        let groups = groups("123456789012345678901234567890");
        assert_eq!(groups.len(), 6);
        assert_eq!(groups[1], "67890");
        assert_eq!(average(&[10, 20, 31]), Some(20));
        assert_eq!(average(&[]), None);
    }
}
