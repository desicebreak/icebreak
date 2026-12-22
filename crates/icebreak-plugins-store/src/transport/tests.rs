use super::*;

/// A file body goes as the bytes before it, the file in pieces and the
/// bytes after, and no more of the file than the size it was given.
#[test]
fn a_file_body_streams_its_form_around_the_file() {
    let folder = tempfile::tempdir().expect("a folder");
    let path = folder.path().join("big.bin");
    let file: Vec<u8> = (0..FILE_PIECE * 2 + 10).map(|n| n as u8).collect();
    std::fs::write(&path, &file).expect("a file");
    let body = std::sync::Arc::new(crate::network::FileBody {
        path,
        size: (FILE_PIECE * 2 + 5) as u64,
        before: b"<".to_vec(),
        after: b">".to_vec(),
        content_type: None,
    });
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    let pieces: Vec<Vec<u8>> = runtime.block_on(async {
        file_stream(body)
            .map(|piece| piece.expect("a piece"))
            .collect()
            .await
    });
    let sent: Vec<u8> = pieces.concat();
    assert_eq!(sent.len(), FILE_PIECE * 2 + 5 + 2);
    assert_eq!(sent[0], b'<');
    assert_eq!(&sent[1..sent.len() - 1], &file[..FILE_PIECE * 2 + 5]);
    assert_eq!(*sent.last().unwrap(), b'>');
    assert!(pieces.iter().all(|piece| piece.len() <= FILE_PIECE));
}

// Every address a plan has, tried in turn and across families. The server
// below speaks TLS for `pinned.test` and `localhost` under a CA made for
// these tests alone; its key signs nothing else. `pinned.test` has no DNS
// anywhere, so a request to it that succeeds was never looked up.

use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
#[cfg(target_os = "linux")]
use std::time::{Duration, Instant};

use tokio::io::{AsyncReadExt, AsyncWriteExt};

const TEST_CA: &str = "\
-----BEGIN CERTIFICATE-----
MIIBmzCCAUKgAwIBAgIUVmTTBPLQgFXxyIgftYdYVTOjH/UwCgYIKoZIzj0EAwIw
KzEpMCcGA1UEAwwgeWFwZmFzdCBwbHVnaW4gdHJhbnNwb3J0IHRlc3QgQ0EwIBcN
MjYxMjAzMjM0MjA5WhgPMjEyNjExMDkyMzQyMDlaMCsxKTAnBgNVBAMMIHlhcGZh
c3QgcGx1Z2luIHRyYW5zcG9ydCB0ZXN0IENBMFkwEwYHKoZIzj0CAQYIKoZIzj0D
AQcDQgAEpeaMswyQWCUU4BwWR3RhmUT2vw4+UaHSBIRIpTr4H8TXrbGqyaCr7HmN
+Ai8nlQ176dqqaugPvDUs9Y+nktQgqNCMEAwHQYDVR0OBBYEFMPGg5Qjeb94L10+
Hk4stckKOCAxMA8GA1UdEwEB/wQFMAMBAf8wDgYDVR0PAQH/BAQDAgEGMAoGCCqG
SM49BAMCA0cAMEQCICEDmhZlLqKflaSgFhpBhJRinW+NU0erZGgeyA1feWLNAiBk
x6k501lg2MolaSnXepUmsZx89YJK/mgI6jno0NIGvg==
-----END CERTIFICATE-----
";

const TEST_CERT: &str = "\
-----BEGIN CERTIFICATE-----
MIIBnTCCAUOgAwIBAgIUBklE1P/W0E7mXnHz02FcDsp2Bp8wCgYIKoZIzj0EAwIw
KzEpMCcGA1UEAwwgeWFwZmFzdCBwbHVnaW4gdHJhbnNwb3J0IHRlc3QgQ0EwIBcN
MjYxMjAzMjM0MjEwWhgPMjEyNjExMDkyMzQyMTBaMBYxFDASBgNVBAMMC3Bpbm5l
ZC50ZXN0MFkwEwYHKoZIzj0CAQYIKoZIzj0DAQcDQgAE9I9lvGwOKkAs1EuCT3Wr
M9ffDQoxTqcJqpxOKExFUZ1Tul5kjgJnkjn6McuCnloO8/HUFoVAC79TE2rTBL7v
KKNYMFYwDAYDVR0TAQH/BAIwADAOBgNVHQ8BAf8EBAMCB4AwEwYDVR0lBAwwCgYI
KwYBBQUHAwEwIQYDVR0RBBowGIILcGlubmVkLnRlc3SCCWxvY2FsaG9zdDAKBggq
hkjOPQQDAgNIADBFAiEAlZnV8tR6t7OiNFEe5H6cmM/4LKaREHy3RxFAvEsV2n4C
IGUANrvEc2YbFephoyV/J1eiiO5LBpPns0Q7ActM2B4r
-----END CERTIFICATE-----
";

const TEST_KEY: &str = "\
-----BEGIN PRIVATE KEY-----
MIGHAgEAMBMGByqGSM49AgEGCCqGSM49AwEHBG0wawIBAQQgIUsBWMvyiLvAiMAG
/kICrHEs5dZgseaWM8uWrm+dQYuhRANCAAT0j2W8bA4qQCzUS4JPdasz198NCjFO
pwmqnE4oTEVRnVO6XmSOAmeSOfoxy4KeWg7z8dQWhUALv1MTatMEvu8o
-----END PRIVATE KEY-----
";

const ANOTHER_LOOPBACK: IpAddr = IpAddr::V4(Ipv4Addr::new(127, 0, 0, 2));

fn runtime() -> tokio::runtime::Runtime {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .expect("a runtime")
}

fn roots() -> Vec<reqwest::Certificate> {
    vec![reqwest::Certificate::from_pem(TEST_CA.as_bytes()).expect("the test CA")]
}

fn plan(host: &str, port: u16, addresses: &[IpAddr]) -> ConnectPlan {
    ConnectPlan {
        method: "GET".to_owned(),
        host: host.to_owned(),
        port,
        path: "/cover".to_owned(),
        addresses: addresses.to_vec(),
        headers: Vec::new(),
        body: None,
        file: None,
    }
}

/// A TLS server on 127.0.0.1 and nowhere else, answering every request
/// `200 ok`. Its port, and how many connections it has taken.
async fn serve() -> (u16, Arc<AtomicUsize>) {
    use rustls::pki_types::pem::PemObject;
    let certs = vec![
        rustls::pki_types::CertificateDer::from_pem_slice(TEST_CERT.as_bytes())
            .expect("the test certificate"),
    ];
    let key = rustls::pki_types::PrivateKeyDer::from_pem_slice(TEST_KEY.as_bytes())
        .expect("the test key");
    let provider = rustls::crypto::aws_lc_rs::default_provider();
    let config = rustls::ServerConfig::builder_with_provider(Arc::new(provider))
        .with_safe_default_protocol_versions()
        .expect("test server protocol versions")
        .with_no_client_auth()
        .with_single_cert(certs, key)
        .expect("a server config");
    let acceptor = tokio_rustls::TlsAcceptor::from(Arc::new(config));
    let listener = tokio::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))
        .await
        .expect("a listener");
    let port = listener.local_addr().expect("its address").port();
    let taken = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&taken);
    tokio::spawn(async move {
        while let Ok((tcp, _)) = listener.accept().await {
            count.fetch_add(1, Ordering::SeqCst);
            let acceptor = acceptor.clone();
            tokio::spawn(async move {
                let Ok(mut tls) = acceptor.accept(tcp).await else {
                    return;
                };
                let mut read = Vec::new();
                let mut piece = [0; 1024];
                while !read.windows(4).any(|end| end == b"\r\n\r\n") {
                    match tls.read(&mut piece).await {
                        Ok(0) | Err(_) => return,
                        Ok(n) => read.extend_from_slice(&piece[..n]),
                    }
                }
                let _ = tls
                    .write_all(
                        b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok",
                    )
                    .await;
                let _ = tls.shutdown().await;
            });
        }
    });
    (port, taken)
}

async fn body_of(served: Served) -> Vec<u8> {
    let pieces: Vec<Vec<u8>> = served
        .body
        .map(|piece| piece.expect("a piece"))
        .collect()
        .await;
    pieces.concat()
}

/// The Windows tester's case with a refusal: the first address answers
/// nobody is there, and the request goes to the next one instead of
/// failing.
#[test]
fn the_next_address_is_tried_when_the_first_refuses() {
    runtime().block_on(async {
        let (port, taken) = serve().await;
        let addresses = [ANOTHER_LOOPBACK, IpAddr::V4(Ipv4Addr::LOCALHOST)];
        let served = send_pinned(plan("pinned.test", port, &addresses), roots())
            .await
            .expect("the second address answers");
        assert_eq!(served.status, 200);
        assert_eq!(body_of(served).await, b"ok");
        assert_eq!(taken.load(Ordering::SeqCst), 1);
    });
}

/// The Windows tester's case as it happens: an IPv6 address first that
/// never answers at all, as with an AAAA record and no working IPv6
/// route. The IPv4 address is started a moment later, not after the
/// IPv6 one has used up its time.
#[cfg(target_os = "linux")]
#[test]
fn the_other_family_is_tried_when_the_first_never_answers() {
    runtime().block_on(async {
        let (port, taken) = serve().await;
        // A listener whose queue is full drops every new SYN, which is
        // what a black hole looks like from here. Linux queues one
        // connection past a backlog of zero.
        let Ok(socket) = tokio::net::TcpSocket::new_v6() else {
            eprintln!("no IPv6 on this computer; skipped");
            return;
        };
        if socket
            .bind(SocketAddr::new(IpAddr::V6(Ipv6Addr::LOCALHOST), port))
            .is_err()
        {
            eprintln!("[::1]:{port} is taken or there is no IPv6 loopback; skipped");
            return;
        }
        let hole = socket.listen(0).expect("a listener that never accepts");
        let mut fillers = Vec::new();
        loop {
            let connect = tokio::net::TcpStream::connect((Ipv6Addr::LOCALHOST, port));
            match tokio::time::timeout(Duration::from_millis(300), connect).await {
                Ok(Ok(stream)) => fillers.push(stream),
                Ok(Err(error)) => panic!("the black hole refused: {error}"),
                Err(_) => break,
            }
            assert!(fillers.len() < 64, "the queue never filled");
        }

        let addresses = [
            IpAddr::V6(Ipv6Addr::LOCALHOST),
            IpAddr::V4(Ipv4Addr::LOCALHOST),
        ];
        let started = Instant::now();
        let served = send_pinned(plan("pinned.test", port, &addresses), roots())
            .await
            .expect("the IPv4 address answers");
        let took = started.elapsed();
        assert_eq!(served.status, 200);
        assert_eq!(body_of(served).await, b"ok");
        assert_eq!(taken.load(Ordering::SeqCst), 1);
        // Before, this waited out CONNECT_TIMEOUT and failed. Now the
        // IPv4 attempt starts 300 ms in.
        assert!(took < Duration::from_secs(3), "took {took:?}");
        drop((hole, fillers));
    });
}

/// When no address answers, the request fails as it did with one: a
/// connection error under "the request failed", and no other kind.
#[test]
fn every_address_failing_fails_as_one_address_did() {
    runtime().block_on(async {
        // A port nothing on 127.0.0.2 or 127.0.0.3 listens on.
        let (port, _taken) = serve().await;
        let one = [ANOTHER_LOOPBACK];
        let all = [ANOTHER_LOOPBACK, IpAddr::V4(Ipv4Addr::new(127, 0, 0, 3))];
        for addresses in [&one[..], &all[..]] {
            let error = match send_pinned(plan("pinned.test", port, addresses), roots()).await {
                Ok(_) => panic!("nothing listens there"),
                Err(error) => error,
            };
            assert_eq!(error.to_string(), "the request failed");
            let cause = error
                .downcast_ref::<reqwest::Error>()
                .expect("reqwest's own error underneath");
            assert!(cause.is_connect(), "{error:#}");
        }
    });
}

/// The client's only resolver answers the plan's name with the plan's
/// addresses, and any other name with an error rather than a lookup.
#[test]
fn a_name_the_plan_did_not_check_is_never_looked_up() {
    use reqwest::dns::Resolve;
    let address = SocketAddr::new(IpAddr::V4(Ipv4Addr::new(93, 184, 216, 34)), 443);
    let names = PinnedNames {
        host: "i.scdn.co".to_owned(),
        addresses: vec![address],
    };
    runtime().block_on(async {
        let found: Vec<SocketAddr> = names
            .resolve("I.SCDN.CO".parse().expect("a name"))
            .await
            .expect("the plan's own name")
            .collect();
        assert_eq!(found, vec![address]);
        assert!(
            names
                .resolve("example.com".parse().expect("a name"))
                .await
                .is_err()
        );
    });
}

#[test]
fn an_ipv6_host_is_written_in_brackets() {
    let address = IpAddr::V6(Ipv6Addr::LOCALHOST);
    assert_eq!(
        plan_url(&plan("::1", 8443, &[address])),
        "https://[::1]:8443/cover"
    );
    assert_eq!(
        plan_url(&plan("i.scdn.co", 443, &[address])),
        "https://i.scdn.co:443/cover"
    );
}

/// The real transport, trusting the test CA.
struct Trusting;

impl Transport for Trusting {
    fn send(&self, plan: ConnectPlan) -> BoxFuture<'static, Result<Served>> {
        Box::pin(send_pinned(plan, roots()))
    }
}

/// `localhost` as a computer with a stale second loopback entry would
/// resolve it.
struct TwoLoopbacks;

impl crate::network::Resolver for TwoLoopbacks {
    fn resolve(&self, _host: String, _port: u16) -> BoxFuture<'static, Result<Vec<IpAddr>>> {
        Box::pin(async { Ok(vec![ANOTHER_LOOPBACK, IpAddr::V4(Ipv4Addr::LOCALHOST)]) })
    }
}

/// From the gate to the socket: the gate checks both addresses (loopback,
/// through `network.local` on its one port), hands them over, and the
/// answer comes from the second.
#[test]
fn the_gate_s_second_checked_address_answers_end_to_end() {
    use icebreak_plugin_api::capability::{Capability, Permissions};
    let folder = tempfile::tempdir().expect("a folder");
    let grants =
        Arc::new(crate::grants::Grants::load(folder.path().join("grants.toml")).expect("grants"));
    let gate =
        crate::network::NetworkGate::new(grants, Arc::new(Trusting), folder.path().join("scratch"))
            .with_resolver(Arc::new(TwoLoopbacks));
    let plugin = icebreak_plugin_api::PluginId::parse("com.example.cover").expect("an id");
    runtime().block_on(async {
        let (port, taken) = serve().await;
        gate.declare(
            &plugin,
            Permissions {
                capabilities: vec![Capability::NetworkLocal],
                local_port: Some(port),
                ..Permissions::default()
            },
        );
        let url = format!("https://localhost:{port}/cover");
        let outcome = gate
            .fetch(&plugin, icebreak_plugin_api::call::HttpRequest::get(url), 0)
            .await
            .expect("the second address answers");
        let crate::network::Outcome::Done(answer) = outcome else {
            panic!("no question to ask about loopback");
        };
        assert_eq!(answer.response.status, 200);
        use base64::Engine;
        let body = base64::engine::general_purpose::STANDARD
            .decode(answer.response.body_base64.expect("a small body"))
            .expect("base64");
        assert_eq!(body, b"ok");
        assert_eq!(taken.load(Ordering::SeqCst), 1);
    });
}
