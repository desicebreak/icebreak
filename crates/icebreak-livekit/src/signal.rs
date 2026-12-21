//! What LiveKit's signal messages carry that str0m reads differently:
//! trickled candidates as browser JSON, and where the server is.

use std::net::{IpAddr, SocketAddr};

use serde::{Deserialize, Serialize};
use str0m::Candidate;

use crate::Error;

/// A trickled candidate as LiveKit sends it: the browser's
/// `RTCIceCandidateInit`, as JSON.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
struct CandidateInit {
    candidate: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sdp_mid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    sdp_m_line_index: Option<u32>,
}

/// Parses a trickled candidate. `None` for the end-of-candidates marker,
/// which is an empty candidate.
pub(crate) fn parse_candidate(candidate_init: &str) -> Result<Option<Candidate>, Error> {
    let init: CandidateInit = serde_json::from_str(candidate_init)
        .map_err(|error| Error::Protocol(format!("trickled candidate: {error}")))?;
    let line = init.candidate.trim();
    if line.is_empty() {
        return Ok(None);
    }
    let line = line.strip_prefix("a=").unwrap_or(line);
    Candidate::from_sdp_string(line)
        .map(Some)
        .map_err(|error| Error::Protocol(format!("trickled candidate {line:?}: {error}")))
}

/// A local candidate as a trickle for LiveKit. Every m-line shares one
/// transport (BUNDLE), so the first one stands for all.
pub(crate) fn candidate_init(candidate: &Candidate) -> String {
    let init = CandidateInit {
        candidate: format!("candidate:{}", candidate_sdp(candidate)),
        sdp_mid: Some("0".to_owned()),
        sdp_m_line_index: Some(0),
    };
    serde_json::to_string(&init).unwrap_or_default()
}

/// str0m's SDP form of a candidate starts with `candidate:` already, or
/// with `a=candidate:` in older versions; LiveKit wants the bare attribute.
fn candidate_sdp(candidate: &Candidate) -> String {
    let line = candidate.to_sdp_string();
    let line = line.trim();
    let line = line.strip_prefix("a=").unwrap_or(line);
    line.strip_prefix("candidate:").unwrap_or(line).to_owned()
}

/// The server's address, from the signal URL, preferring IPv4: LiveKit's
/// media candidates are usually IPv4, and `localhost` resolves to `::1`
/// first on many systems.
pub(crate) async fn server_address(url: &str) -> Result<SocketAddr, Error> {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let authority = rest.split(['/', '?']).next().unwrap_or(rest);
    let secure = url.starts_with("wss:") || url.starts_with("https:");
    let host_port = if authority.rsplit_once(':').is_some_and(|(host, port)| {
        !host.ends_with(':') && port.chars().all(|c| c.is_ascii_digit())
    }) {
        authority.to_owned()
    } else {
        format!("{authority}:{}", if secure { 443 } else { 80 })
    };
    let addresses: Vec<SocketAddr> = tokio::net::lookup_host(&host_port).await?.collect();
    addresses
        .iter()
        .find(|address| address.is_ipv4())
        .or(addresses.first())
        .copied()
        .ok_or_else(|| Error::Protocol(format!("{host_port} has no address")))
}

/// The local address the system would send to `server` from: the interface
/// the host candidate goes on.
pub(crate) fn local_address_towards(server: SocketAddr) -> Result<IpAddr, Error> {
    let unspecified: SocketAddr = if server.is_ipv4() {
        ([0, 0, 0, 0], 0).into()
    } else {
        (std::net::Ipv6Addr::UNSPECIFIED, 0).into()
    };
    let probe = std::net::UdpSocket::bind(unspecified)?;
    probe.connect(server)?;
    Ok(probe.local_addr()?.ip())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_livekit_trickles() {
        let json = r#"{"candidate":"candidate:3150627271 1 udp 2130706431 127.0.0.1 50100 typ host","sdpMid":"","sdpMLineIndex":0,"usernameFragment":"abc"}"#;
        let candidate = parse_candidate(json).unwrap().unwrap();
        assert_eq!(candidate.addr(), "127.0.0.1:50100".parse().unwrap());
        assert!(parse_candidate(r#"{"candidate":""}"#).unwrap().is_none());
    }

    #[test]
    fn writes_trickles_livekit_reads() {
        let candidate = Candidate::host("127.0.0.1:4000".parse().unwrap(), "udp").unwrap();
        let json = candidate_init(&candidate);
        let init: CandidateInit = serde_json::from_str(&json).unwrap();
        assert!(init.candidate.starts_with("candidate:"), "{json}");
        assert!(
            !init.candidate.starts_with("candidate:candidate:"),
            "{json}"
        );
        assert_eq!(
            parse_candidate(&json).unwrap().unwrap().addr(),
            candidate.addr()
        );
    }

    #[tokio::test]
    async fn finds_the_server_from_its_url() {
        let address = server_address("ws://localhost:17880").await.unwrap();
        assert_eq!(address, "127.0.0.1:17880".parse().unwrap());
        let address = server_address("ws://127.0.0.1/rtc?x=1").await.unwrap();
        assert_eq!(address.port(), 80);
    }
}
