//! What the peer reads from and writes into SDP beyond str0m: stereo Opus
//! on the m-lines of stereo tracks, and the track an offered m-line carries.

use std::collections::HashSet;

use str0m::media::Mid;

/// `sdp` with Opus marked stereo in the m-lines of `stereo`:
/// `stereo=1;sprop-stereo=1` on its format line, which tells receivers to
/// decode both channels (RFC 7587). str0m's codec settings are the whole
/// peer's, so the publisher marks its offers here instead.
pub(crate) fn mark_stereo(sdp: &str, stereo: &HashSet<Mid>) -> String {
    if stereo.is_empty() {
        return sdp.to_owned();
    }
    let mut marked = String::with_capacity(sdp.len() + 64 * stereo.len());
    for section in sections(sdp) {
        if !mid(section).is_some_and(|mid| stereo.contains(&mid)) {
            marked.push_str(section);
            continue;
        }
        let opus: Vec<&str> = section
            .lines()
            .filter_map(|line| line.strip_prefix("a=rtpmap:"))
            .filter_map(|rest| rest.split_once(' '))
            .filter(|(_, codec)| codec.to_ascii_lowercase().starts_with("opus/"))
            .map(|(payload, _)| payload)
            .collect();
        for line in section.split_inclusive("\r\n") {
            let format = line
                .strip_prefix("a=fmtp:")
                .and_then(|rest| rest.split_once(' '))
                .filter(|(payload, _)| opus.contains(payload));
            match format {
                Some((payload, parameters)) if !parameters.contains("stereo=") => {
                    let parameters = parameters.trim_end();
                    marked.push_str("a=fmtp:");
                    marked.push_str(payload);
                    marked.push(' ');
                    marked.push_str(parameters);
                    marked.push_str(";stereo=1;sprop-stereo=1\r\n");
                }
                _ => marked.push_str(line),
            }
        }
    }
    marked
}

/// Each offered m-line's mid and msid, stream id then track id, if it
/// names one. str0m
/// keeps an m-line's first msid, but LiveKit moves a new track onto an
/// m-line an old one left, so the offer is what says which it carries.
pub(crate) fn offered_tracks(sdp: &str) -> Vec<(Mid, Option<(&str, &str)>)> {
    sections(sdp)
        .into_iter()
        .filter_map(|section| {
            let track = section
                .lines()
                .find_map(|line| line.strip_prefix("a=msid:"))
                .and_then(|msid| msid.trim().split_once(' '));
            Some((mid(section)?, track))
        })
        .collect()
}

fn mid(section: &str) -> Option<Mid> {
    section
        .lines()
        .find_map(|line| line.strip_prefix("a=mid:"))
        .map(|mid| Mid::from(mid.trim()))
}

/// The session part, then each media section, each with its line ends.
fn sections(sdp: &str) -> Vec<&str> {
    let mut starts: Vec<usize> = sdp.match_indices("\r\nm=").map(|(at, _)| at + 2).collect();
    starts.insert(0, 0);
    starts.push(sdp.len());
    starts
        .windows(2)
        .map(|pair| &sdp[pair[0]..pair[1]])
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const OFFER: &str = "v=0\r\ns=-\r\n\
        m=audio 9 UDP/TLS/RTP/SAVPF 111\r\na=mid:0\r\na=rtpmap:111 opus/48000/2\r\n\
        a=fmtp:111 minptime=10;useinbandfec=1\r\n\
        m=audio 9 UDP/TLS/RTP/SAVPF 111\r\na=mid:1\r\na=rtpmap:111 opus/48000/2\r\n\
        a=fmtp:111 minptime=10;useinbandfec=1\r\n";

    #[test]
    fn marks_only_the_stereo_tracks_opus() {
        let marked = mark_stereo(OFFER, &HashSet::from([Mid::from("1")]));
        let lines: Vec<&str> = marked.split("\r\n").collect();
        assert_eq!(lines[5], "a=fmtp:111 minptime=10;useinbandfec=1");
        assert_eq!(
            lines[9],
            "a=fmtp:111 minptime=10;useinbandfec=1;stereo=1;sprop-stereo=1"
        );
        assert_eq!(marked.len(), OFFER.len() + ";stereo=1;sprop-stereo=1".len());
        // Marking again changes nothing; no stereo tracks, nothing at all.
        assert_eq!(
            mark_stereo(&marked, &HashSet::from([Mid::from("1")])),
            marked
        );
        assert_eq!(mark_stereo(OFFER, &HashSet::new()), OFFER);
    }

    #[test]
    fn reads_each_m_lines_track() {
        let offer = OFFER.replacen("a=mid:1\r\n", "a=mid:1\r\na=msid:PA_x|TR_new TR_new\r\n", 1);
        assert_eq!(
            offered_tracks(&offer),
            [
                (Mid::from("0"), None),
                (Mid::from("1"), Some(("PA_x|TR_new", "TR_new")))
            ]
        );
    }
}
