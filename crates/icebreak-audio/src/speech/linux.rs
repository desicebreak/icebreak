//! Speech Dispatcher, through its socket (SSIP) with no library of its own,
//! so Icebreak starts without it. The socket starts the daemon where systemd
//! activates it; elsewhere it's started as `libspeechd` would.

use std::{
    io::ErrorKind,
    os::unix::net::UnixStream,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
        mpsc::{Receiver, RecvTimeoutError, channel},
    },
    time::Duration,
};

use ssip_client::{
    Client, ClientError, ClientName, ClientResult, EventType, MessageScope, NotificationType,
    OK_CANCELED, OK_NOTIFICATION_SET, fifo,
};

use super::{SpeechError, Voice};

/// How long the daemon may take to answer.
const TIMEOUT: Duration = Duration::from_secs(5);

/// Speech Dispatcher, reading one text at a time.
#[derive(Default)]
pub(super) struct Dispatcher {
    /// A socket to use instead of the person's own; no daemon is started
    /// for it.
    socket: Option<PathBuf>,
    reading: Option<Reading>,
}

struct Reading {
    /// Which of the daemon's clients asked, to cancel it by.
    client: u32,
    done: Receiver<()>,
    /// Lets the thread listening for the end go, should none come.
    stopped: Arc<AtomicBool>,
}

impl Dispatcher {
    fn connect(&self) -> ClientResult<Client<UnixStream>> {
        let path = match &self.socket {
            Some(path) => path.clone(),
            None => default_socket()
                .ok_or_else(|| ClientError::Io(std::io::Error::from(ErrorKind::NotFound)))?,
        };
        let open = || fifo::Builder::new().path(&path).timeout(TIMEOUT).build();
        let mut client = match open() {
            Ok(client) => client,
            Err(_) if self.socket.is_none() => {
                start_daemon(&path);
                open()?
            }
            Err(error) => return Err(error.into()),
        };
        let user = std::env::var("USER").unwrap_or_else(|_| "icebreak".to_owned());
        client
            .set_client_name(ClientName::new(&user, "icebreak"))?
            .check_client_name_set()?;
        Ok(client)
    }

    fn start(&self, mut client: Client<UnixStream>, text: &str) -> ClientResult<Reading> {
        let id = client.history_get_client_id()?.receive_client_id()?;
        for ending in [NotificationType::End, NotificationType::Cancel] {
            client
                .set_notification(ending, true)?
                .check_status(OK_NOTIFICATION_SET)?;
        }
        client
            .speak()?
            .check_receiving_data()?
            .send_lines(&lines(text))?
            .receive_message_id()?;
        let (ended, done) = channel();
        let stopped = Arc::new(AtomicBool::new(false));
        let stop = stopped.clone();
        std::thread::Builder::new()
            .name("speech-end".into())
            .spawn(move || {
                await_end(client, &stop);
                // Nobody listens once the reading is replaced.
                let _ = ended.send(());
            })?;
        Ok(Reading {
            client: id,
            done,
            stopped,
        })
    }
}

impl Voice for Dispatcher {
    fn speak(&mut self, text: &str) -> Result<(), SpeechError> {
        let client = self.connect().map_err(|error| {
            tracing::warn!(%error, "no speech dispatcher");
            SpeechError::Unavailable
        })?;
        let reading = self.start(client, text).map_err(|error| {
            tracing::warn!(%error, "speech dispatcher didn't take a message");
            SpeechError::Failed
        })?;
        self.reading = Some(reading);
        Ok(())
    }

    fn stop(&mut self) {
        let Some(reading) = self.reading.take() else {
            return;
        };
        reading.stopped.store(true, Ordering::Relaxed);
        let cancelled = self.connect().and_then(|mut client| {
            client
                .cancel(MessageScope::Message(reading.client))?
                .check_status(OK_CANCELED)?;
            Ok(())
        });
        if let Err(error) = cancelled {
            tracing::warn!(%error, "speech dispatcher didn't stop");
        }
    }

    fn finished(&mut self, wait: Duration) -> bool {
        let ended = self.reading.as_ref().is_none_or(|reading| {
            !matches!(
                reading.done.recv_timeout(wait),
                Err(RecvTimeoutError::Timeout)
            )
        });
        if ended {
            self.reading = None;
        }
        ended
    }
}

/// Returns once the daemon says the message ended or was cancelled, or is
/// gone.
fn await_end(mut client: Client<UnixStream>, stopped: &AtomicBool) {
    loop {
        match client.receive_event() {
            Ok(event) if matches!(event.ntype, EventType::End | EventType::Cancel) => return,
            Ok(_) => {}
            // A long message says nothing for longer than the read waits.
            Err(ClientError::Io(error))
                if matches!(error.kind(), ErrorKind::WouldBlock | ErrorKind::TimedOut)
                    && !stopped.load(Ordering::Relaxed) => {}
            Err(_) => return,
        }
    }
}

/// `text` as SSIP's data lines: a line starting with a dot gets another, so
/// that none ends the message early.
fn lines(text: &str) -> Vec<String> {
    text.lines()
        .map(|line| {
            let line = line.replace('\r', " ");
            if line.starts_with('.') {
                format!(".{line}")
            } else {
                line
            }
        })
        .collect()
}

fn default_socket() -> Option<PathBuf> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR")?;
    Some(PathBuf::from(runtime).join("speech-dispatcher/speechd.sock"))
}

/// Starts the person's daemon; it returns once the daemon takes clients.
fn start_daemon(socket: &Path) {
    let started = Command::new("speech-dispatcher")
        .args(["--spawn", "--communication-method", "unix_socket"])
        .arg("--socket-path")
        .arg(socket)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .status();
    if let Err(error) = started {
        tracing::warn!(%error, "speech-dispatcher didn't start");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader, Write},
        os::unix::net::UnixListener,
        sync::mpsc::Sender,
    };

    /// Answers as the daemon does, telling what it's sent; a message ends
    /// when `end` sends to the one that's listening.
    fn daemon(listener: UnixListener, heard: Sender<String>, end: Receiver<()>) {
        let mut end = Some(end);
        for stream in listener.incoming() {
            let Ok(stream) = stream else { return };
            let mut out = stream.try_clone().unwrap();
            let heard = heard.clone();
            let mut lines = BufReader::new(stream).lines();
            let mut data = false;
            while let Some(Ok(line)) = lines.next() {
                heard.send(line.clone()).unwrap();
                let answer = if data {
                    if line != "." {
                        continue;
                    }
                    data = false;
                    "225-21\r\n225 OK MESSAGE QUEUED\r\n"
                } else if line.starts_with("SET self CLIENT_NAME") {
                    "208 OK CLIENT NAME SET\r\n"
                } else if line == "HISTORY GET CLIENT_ID" {
                    "245-7\r\n245 OK CLIENT ID SENT\r\n"
                } else if line.starts_with("SET self NOTIFICATION") {
                    "220 OK NOTIFICATION SET\r\n"
                } else if line == "SPEAK" {
                    data = true;
                    "230 OK RECEIVING DATA\r\n"
                } else {
                    "213 OK CANCELED\r\n"
                };
                out.write_all(answer.as_bytes()).unwrap();
                if line == "." {
                    if let Some(end) = end.take() {
                        let mut out = out.try_clone().unwrap();
                        std::thread::spawn(move || {
                            if end.recv().is_ok() {
                                let _ = out.write_all(b"702-21\r\n702-7\r\n702 END\r\n");
                            }
                        });
                    }
                    // The listener now waits for the end; serve others.
                    break;
                }
                if line.starts_with("CANCEL") {
                    break;
                }
            }
        }
    }

    #[test]
    fn speaks_and_cancels_over_the_socket() {
        let folder = std::env::temp_dir().join(format!("icebreak-ssip-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let socket = folder.join("speechd.sock");
        let _ = std::fs::remove_file(&socket);
        let listener = UnixListener::bind(&socket).unwrap();
        let (heard, told) = channel();
        let (end, ends) = channel();
        std::thread::spawn(move || daemon(listener, heard, ends));
        let mut voice = Dispatcher {
            socket: Some(socket),
            reading: None,
        };
        let sent = |count: usize| -> Vec<String> {
            (0..count)
                .map(|_| told.recv_timeout(TIMEOUT).unwrap())
                .collect()
        };

        voice.speak("Hello\n.\nthere").unwrap();
        let lines = sent(9);
        assert!(lines[0].starts_with("SET self CLIENT_NAME "), "{lines:?}");
        assert_eq!(
            lines[1..],
            [
                "HISTORY GET CLIENT_ID",
                "SET self NOTIFICATION end on",
                "SET self NOTIFICATION cancel on",
                "SPEAK",
                "Hello",
                "..",
                "there",
                ".",
            ]
        );
        assert!(!voice.finished(Duration::from_millis(20)));
        end.send(()).unwrap();
        assert!(voice.finished(TIMEOUT));

        voice.speak("again").unwrap();
        sent(7);
        voice.stop();
        assert_eq!(sent(2)[1], "CANCEL 7");

        let mut gone = Dispatcher {
            socket: Some(folder.join("nothing")),
            reading: None,
        };
        assert_eq!(gone.speak("anyone?"), Err(SpeechError::Unavailable));
        std::fs::remove_dir_all(&folder).unwrap();
    }
}
