//! A TURN client's connection to its server over TCP or TLS (`turns:`),
//! for networks that block UDP. The relay beyond the server is UDP all the
//! same: only the hop to the server is a stream, which carries STUN
//! messages and ChannelData back to back, each saying its own length
//! (RFC 8656 §12.5, ChannelData padded to four bytes).

use std::net::SocketAddr;
use std::sync::{Arc, OnceLock};
use std::time::Duration;

use rustls::pki_types::ServerName;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio::sync::mpsc;
use tracing::debug;

/// How long a connection to a TURN server may take to open, TLS included.
const CONNECT: Duration = Duration::from_secs(5);
/// Messages waiting to go to one server.
pub(crate) const QUEUE: usize = 256;

/// Something one server's connection read, by the index of its client.
pub(crate) struct Received {
    pub(crate) turn: usize,
    pub(crate) data: Vec<u8>,
}

/// How to reach a TURN server over a stream.
pub(crate) enum Stream {
    Tcp,
    /// TLS, checking the server's certificate against `name` with what the
    /// system trusts.
    Tls {
        name: String,
    },
}

/// Connects to `server` in the background, and returns what writes to it:
/// each message from the TURN client whole. What it reads goes to
/// `received` under `turn`. Dropping the writer closes the connection.
pub(crate) fn open(
    server: SocketAddr,
    stream: Stream,
    turn: usize,
    received: mpsc::Sender<Received>,
) -> mpsc::Sender<Vec<u8>> {
    let (writer, messages) = mpsc::channel(QUEUE);
    tokio::spawn(async move {
        match tokio::time::timeout(CONNECT, connect(server, &stream)).await {
            Ok(Ok(connection)) => run(connection, server, turn, messages, received).await,
            Ok(Err(error)) => debug!(%server, %error, "TURN connection failed"),
            Err(_) => debug!(%server, "TURN connection timed out"),
        }
    });
    writer
}

trait Connection: AsyncRead + AsyncWrite + Unpin + Send {}
impl<T: AsyncRead + AsyncWrite + Unpin + Send> Connection for T {}

async fn connect(server: SocketAddr, stream: &Stream) -> std::io::Result<Box<dyn Connection>> {
    let tcp = TcpStream::connect(server).await?;
    let _ = tcp.set_nodelay(true);
    let Stream::Tls { name } = stream else {
        debug!(%server, "TURN over TCP connected");
        return Ok(Box::new(tcp));
    };
    let invalid = |error: String| std::io::Error::new(std::io::ErrorKind::InvalidInput, error);
    let name = ServerName::try_from(name.clone()).map_err(|error| invalid(error.to_string()))?;
    let config = tls_config().map_err(invalid)?;
    let tls = tokio_rustls::TlsConnector::from(config)
        .connect(name, tcp)
        .await?;
    debug!(%server, "TURN over TLS connected");
    Ok(Box::new(tls))
}

/// The TLS setup every TURN connection shares: the system's trust, as
/// Discord's WebSockets have it, with aws-lc-rs, which rustls links here
/// already.
fn tls_config() -> Result<Arc<rustls::ClientConfig>, String> {
    use rustls_platform_verifier::BuilderVerifierExt;
    static CONFIG: OnceLock<Arc<rustls::ClientConfig>> = OnceLock::new();
    if let Some(config) = CONFIG.get() {
        return Ok(config.clone());
    }
    let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
    let config = rustls::ClientConfig::builder_with_provider(provider)
        .with_safe_default_protocol_versions()
        .and_then(|builder| builder.with_platform_verifier())
        .map_err(|error| format!("TLS couldn't be set up: {error}"))?
        .with_no_client_auth();
    Ok(CONFIG.get_or_init(|| Arc::new(config)).clone())
}

async fn run(
    connection: Box<dyn Connection>,
    server: SocketAddr,
    turn: usize,
    mut messages: mpsc::Receiver<Vec<u8>>,
    received: mpsc::Sender<Received>,
) {
    let (mut reader, mut writer) = tokio::io::split(connection);
    let read = async move {
        let mut header = [0; 4];
        while reader.read_exact(&mut header).await.is_ok() {
            let Some(length) = message_length(header) else {
                debug!(%server, "the TURN server sent something unframed");
                break;
            };
            let mut data = vec![0; length];
            data[..4].copy_from_slice(&header);
            if reader.read_exact(&mut data[4..]).await.is_err() {
                break;
            }
            if received.send(Received { turn, data }).await.is_err() {
                break;
            }
        }
    };
    let write = async move {
        while let Some(message) = messages.recv().await {
            if writer.write_all(&message).await.is_err() {
                break;
            }
        }
    };
    tokio::select! {
        () = read => {}
        () = write => {}
    }
    debug!(%server, "TURN connection closed");
}

/// The whole length of the message a stream's next four bytes start: a
/// STUN message (its first two bits 0) has a 20-byte header and its
/// attributes' length; ChannelData (01) a 4-byte one and its data's,
/// padded to four. Anything else can't be framed.
fn message_length(header: [u8; 4]) -> Option<usize> {
    let length = usize::from(u16::from_be_bytes([header[2], header[3]]));
    match header[0] >> 6 {
        0b00 => Some(20 + length),
        0b01 => Some(4 + length.next_multiple_of(4)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::message_length;

    #[test]
    fn frames_stun_and_channel_data() {
        // An allocate response with 32 bytes of attributes.
        assert_eq!(message_length([0x01, 0x03, 0x00, 0x20]), Some(52));
        // ChannelData on channel 0x4000 with 5 bytes, padded to 8.
        assert_eq!(message_length([0x40, 0x00, 0x00, 0x05]), Some(12));
        assert_eq!(message_length([0x7f, 0xff, 0x00, 0x08]), Some(12));
        // RTP or DTLS isn't framed on a TURN connection.
        assert_eq!(message_length([0x80, 0x6f, 0x00, 0x01]), None);
    }
}
