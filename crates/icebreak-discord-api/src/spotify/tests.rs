use std::sync::Mutex;

use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpListener,
};
use tokio_tungstenite::{
    accept_hdr_async,
    tungstenite::handshake::server::{Request, Response as Answer},
};

use super::*;

const WAIT: Duration = Duration::from_secs(10);

/// `GET /v1/me/player` as Spotify answers it, cut to what's read.
fn song() -> Value {
    json!({
        "is_playing": true,
        "progress_ms": 10_000,
        "device": {"id": "d", "is_private_session": false},
        "context": {"type": "album", "uri": "spotify:album:al"},
        "item": {
            "type": "track", "id": "song", "name": "A Song", "duration_ms": 180_000,
            "album": {"id": "al", "name": "An Album", "type": "album",
                "images": [{"url": "https://i.scdn.co/image/cover"}, {"url": "https://i.scdn.co/image/small"}]},
            "artists": [{"id": "a1", "name": "One;"}, {"id": "a2", "name": "Two"}, {"id": null, "name": "Local"}],
        },
    })
}

/// A cover Spotify names on its `spotifycdn.com` host is shared as the
/// client shares it, `spotify:<image id>`, and reaches a plugin's player
/// as the `i.scdn.co` picture that id is.
#[test]
fn a_cover_on_a_spotifycdn_host_is_shared_and_reaches_plugins() {
    let mut state = song();
    state["item"]["album"]["images"] =
        json!([{"url": "https://image-cdn-ak.spotifycdn.com/image/ab67616d0000b273abc"}]);
    let shared = Player::default().apply("7", &state, 100_000).unwrap();
    assert_eq!(
        shared["assets"]["large_image"],
        "spotify:ab67616d0000b273abc"
    );
    assert_eq!(
        now_of_activity(Some(&shared), 100_000)["album_art"],
        "https://i.scdn.co/image/ab67616d0000b273abc"
    );
}

/// Word for word what Discord's client's `getActivity` puts together,
/// with the `type` its LocalActivityStore adds.
#[test]
fn a_song_is_shared_as_discords_client_shares_it() {
    let mut player = Player::default();
    let shared = player.apply("7", &song(), 100_000).unwrap();
    assert_eq!(
        shared,
        json!({
            "type": 2,
            "name": "Spotify",
            "assets": {"large_image": "spotify:cover", "large_text": "An Album"},
            "details": "A Song",
            "state": "One; Two",
            "timestamps": {"start": 90_000, "end": 270_000},
            "party": {"id": "spotify:7"},
            "sync_id": "song",
            "flags": 48,
            "metadata": {
                "context_uri": "spotify:album:al",
                "album_id": "al",
                "artist_ids": ["a1", "a2"],
                "type": "track",
                "button_urls": [],
            },
        })
    );
    assert_eq!(player.ends_in, Some(Duration::from_secs(170)));
    // As other people's cards read it.
    let read = icebreak_discord_proto::activity::activities(&json!([shared]));
    assert!(read[0].spotify());
    assert_eq!(read[0].heading().as_deref(), Some("Listening to Spotify"));
    assert_eq!(
        read[0].large_image.as_deref(),
        Some("https://i.scdn.co/image/cover")
    );
    assert_eq!(
        read[0].link.as_deref(),
        Some("https://open.spotify.com/track/song")
    );
}

#[test]
fn other_kinds_of_item_follow_discords_client() {
    let mut player = Player::default();
    let mut state = song();
    state["item"]["linked_from"] = json!({"id": "asked"});
    state["item"]["album"]["type"] = json!("single");
    state["context"] = json!({"type": "playlist", "uri": "spotify:playlist:p"});
    let shared = player.apply("7", &state, 100_000).unwrap();
    assert_eq!(shared["sync_id"], "asked", "the id it was asked for by");
    assert!(shared["assets"].get("large_text").is_none());
    assert!(shared["metadata"].get("context_uri").is_none());

    // A local file offers no playing along.
    let mut state = song();
    state["item"]["is_local"] = json!(true);
    let shared = player.apply("7", &state, 100_000).unwrap();
    for field in ["sync_id", "flags", "metadata"] {
        assert!(shared.get(field).is_none(), "{field}");
    }

    let episode = json!({
        "is_playing": true, "progress_ms": 0,
        "context": {"type": "show", "uri": "spotify:show:sh"},
        "item": {"type": "episode", "id": "ep", "name": "Episode", "duration_ms": 1000,
            "show": {"id": "sh", "name": "Show", "images": [{"url": "https://i.scdn.co/image/art"}]}},
    });
    let shared = player.apply("7", &episode, 100_000).unwrap();
    assert_eq!(shared["sync_id"], "ep");
    assert!(shared.get("state").is_none());
    assert_eq!(shared["metadata"]["type"], "episode");
    assert_eq!(shared["metadata"]["album_id"], "sh");
    assert_eq!(shared["assets"]["large_text"], "Show");

    let mut state = song();
    state["item"]["artists"] = (0..7)
        .map(|n| json!({"id": n.to_string(), "name": n.to_string()}))
        .collect();
    let shared = player.apply("7", &state, 100_000).unwrap();
    assert_eq!(shared["state"], "0; 1; 2; 3; 4", "the first five artists");
}

#[test]
fn a_pause_an_advert_or_a_private_session_shares_nothing() {
    let mut player = Player::default();
    assert!(player.apply("7", &song(), 100_000).is_some());
    let mut paused = song();
    paused["is_playing"] = json!(false);
    assert_eq!(player.apply("7", &paused, 110_000), None);
    assert_eq!(player.ends_in, None);
    let advert = json!({"is_playing": true, "item": null, "currently_playing_type": "ad"});
    assert_eq!(player.apply("7", &advert, 110_000), None);
    let mut private = song();
    private["device"]["is_private_session"] = json!(true);
    assert_eq!(player.apply("7", &private, 110_000), None);
    // Spotify's 204, no player at all.
    assert_eq!(player.apply("7", &Value::Null, 110_000), None);
}

#[test]
fn the_start_holds_until_the_song_is_really_moved() {
    let mut player = Player::default();
    let mut start = |position: u64, now: u64| {
        let mut state = song();
        state["progress_ms"] = json!(position);
        player.apply("7", &state, now).unwrap()["timestamps"]["start"].as_u64()
    };
    assert_eq!(start(10_000, 100_000), Some(90_000));
    assert_eq!(start(20_000, 111_000), Some(90_000), "said a moment late");
    assert_eq!(start(5_000, 112_000), Some(107_000), "someone seeked");
}

#[test]
fn long_text_is_cut_as_javascript_counts() {
    assert_eq!(clip(&"a".repeat(128)), "a".repeat(128));
    assert_eq!(clip(&"a".repeat(129)), format!("{}...", "a".repeat(125)));
    // An emoji counts as two, and isn't split.
    let cut = clip(&format!("{}{}", "a".repeat(124), "🎵".repeat(10)));
    assert_eq!(cut, format!("{}...", "a".repeat(124)));
    // Every text of the activity, not only the song's name.
    let mut state = song();
    let long = "b".repeat(200);
    state["item"]["album"]["name"] = json!(long);
    state["item"]["artists"] = (0..5)
        .map(|n| json!({"id": n.to_string(), "name": long}))
        .collect();
    let shared = Player::default().apply("7", &state, 100_000).unwrap();
    for text in [&shared["state"], &shared["assets"]["large_text"]] {
        assert_eq!(text.as_str().unwrap().len(), 128);
    }
}

#[test]
fn only_a_shared_spotify_link_is_watched() {
    let mut accounts = Accounts::default();
    for unwatched in [
        json!([{"type": "github", "id": "x", "show_activity": true}]),
        json!([{"type": "spotify", "id": "x", "show_activity": false}]),
        json!([{"type": "spotify", "id": "x", "show_activity": true, "revoked": true}]),
    ] {
        assert!(!accounts.keep("", &unwatched), "{unwatched}");
    }
    assert!(accounts.keep("7", &json!([])), "this account is known now");
    let linked =
        json!([{"type": "spotify", "id": "x", "show_activity": true, "access_token": "t"}]);
    assert!(accounts.keep("7", &linked));
    assert_eq!(accounts.linked[0].token.as_deref(), Some("t"));
    // A new token alone leaves the socket as it is.
    let mut renewed = linked.clone();
    renewed[0]["access_token"] = json!("u");
    assert!(!accounts.keep("7", &renewed));
    assert!(accounts.keep("8", &linked), "another account");
    assert!(accounts.keep("8", &json!([])), "unlinked");
}

#[test]
fn backing_off_grows_to_its_limit_and_starts_over() {
    let mut backoff = Backoff::default();
    let mut last = BACKOFF_MIN;
    for _ in 0..200 {
        let wait = backoff.fail();
        assert!(wait >= last && wait <= BACKOFF_MAX && wait <= last * 3);
        last = wait;
    }
    assert_eq!(last, BACKOFF_MAX);
    backoff.succeed();
    assert_eq!((backoff.current, backoff.fails), (BACKOFF_MIN, 0));
}

/// A fake of Discord's and Spotify's HTTP, answering each request by its
/// first line and `authorization`, and keeping both.
type Seen = Arc<Mutex<Vec<(String, String)>>>;

async fn fake_http(
    answer: impl Fn(&str, &str) -> (u16, String) + Send + Sync + 'static,
) -> (String, Seen) {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let seen = Seen::default();
    let answer = Arc::new(answer);
    let keep = seen.clone();
    tokio::spawn(async move {
        loop {
            let (mut socket, _) = listener.accept().await.unwrap();
            let (answer, keep) = (answer.clone(), keep.clone());
            tokio::spawn(async move {
                let mut read = vec![];
                let head = loop {
                    let mut chunk = [0; 4096];
                    let got = socket.read(&mut chunk).await.unwrap();
                    if got == 0 {
                        return;
                    }
                    read.extend_from_slice(&chunk[..got]);
                    let text = String::from_utf8_lossy(&read).into_owned();
                    if let Some((head, _)) = text.split_once("\r\n\r\n") {
                        break head.to_owned();
                    }
                };
                let line = head.lines().next().unwrap().to_owned();
                let authorization = head
                    .lines()
                    .find_map(|line| {
                        let (name, value) = line.split_once(": ")?;
                        name.eq_ignore_ascii_case("authorization")
                            .then(|| value.to_owned())
                    })
                    .unwrap_or_default();
                let (status, body) = answer(&line, &authorization);
                keep.lock().unwrap().push((line, authorization));
                let response = format!(
                    "HTTP/1.1 {status} X\r\ncontent-length: {}\r\ncontent-type: application/json\r\nconnection: close\r\n\r\n{body}",
                    body.len()
                );
                socket.write_all(response.as_bytes()).await.unwrap();
            });
        }
    });
    (format!("http://{address}"), seen)
}

/// Takes the next connection to a fake dealer, and the address it asked for.
#[allow(
    clippy::result_large_err,
    reason = "tungstenite fixes the callback error type, and Clippy may flag its size"
)]
async fn dealer_connects(listener: &TcpListener) -> (WebSocketStream<TcpStream>, String) {
    let (stream, _) = timeout(WAIT, listener.accept()).await.unwrap().unwrap();
    let asked = Arc::new(Mutex::new(String::new()));
    let keep = asked.clone();
    let socket = accept_hdr_async(stream, move |request: &Request, answer: Answer| {
        *keep.lock().unwrap() = request.uri().to_string();
        Ok(answer)
    })
    .await
    .unwrap();
    let asked = asked.lock().unwrap().clone();
    (socket, asked)
}

fn dealer_event(kind: &str, event: Value) -> Message {
    let message = json!({"type": "message", "payloads": [{"events": [
        {"type": kind, "event": event},
    ]}]});
    Message::text(message.to_string())
}

struct Started {
    accounts: watch::Sender<Accounts>,
    shown: watch::Receiver<Activity>,
    task: tokio::task::JoinHandle<()>,
}

fn follow(
    http: &str,
    dealer: &TcpListener,
    connections: Value,
    tweak: impl FnOnce(&mut Endpoints),
) -> Started {
    let mut api = Api::new("discord-token".to_owned()).unwrap();
    api.base = format!("{http}/api/v9");
    let mut endpoints = Endpoints {
        api: format!("{http}/v1"),
        dealer: format!("ws://{}", dealer.local_addr().unwrap()),
        ping: PING,
        grace: GRACE,
    };
    tweak(&mut endpoints);
    let mut kept = Accounts::default();
    kept.keep("7", &connections);
    let (accounts, receiver) = watch::channel(kept);
    let (sender, shown) = watch::channel(None);
    let task = tokio::spawn(run(Arc::new(api), endpoints, receiver, sender));
    Started {
        accounts,
        shown,
        task,
    }
}

async fn next_shown(shown: &mut watch::Receiver<Activity>) -> Activity {
    timeout(WAIT, shown.changed()).await.unwrap().unwrap();
    shown.borrow_and_update().clone()
}

async fn until_seen(seen: &Seen, wanted: impl Fn(&str) -> bool) {
    timeout(WAIT, async {
        while !seen.lock().unwrap().iter().any(|(line, _)| wanted(line)) {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .unwrap();
}

fn count(seen: &Seen, prefix: &str) -> usize {
    let seen = seen.lock().unwrap();
    seen.iter()
        .filter(|(line, _)| line.starts_with(prefix))
        .count()
}

const PLAYER: &str = "GET /v1/me/player?additional_types=track%2Cepisode ";
const TOKEN: &str = "GET /api/v9/users/@me/connections/spotify/x/access-token ";

/// A whole run, over sockets: a token that has expired is renewed, a
/// song shows, a pause clears it, another song shows, a device change
/// asks the player again, and a lost socket comes back.
#[tokio::test]
async fn follows_the_player_through_a_lost_token_and_socket() {
    let tokens = Arc::new(Mutex::new(vec!["fresh", "stale"]));
    let plays = Arc::new(Mutex::new(vec![(200, song().to_string())]));
    let (http, seen) = fake_http(move |line, authorization| {
        if line.starts_with(TOKEN) {
            let token = tokens.lock().unwrap().pop().unwrap();
            return (200, json!({"access_token": token}).to_string());
        }
        if authorization == "Bearer stale" {
            return (401, String::new());
        }
        if line.starts_with(PLAYER) {
            // Spotify's 204 once nothing plays.
            return plays.lock().unwrap().pop().unwrap_or((204, String::new()));
        }
        (200, String::new())
    })
    .await;
    let dealer = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut started = follow(
        &http,
        &dealer,
        json!([{"type": "spotify", "id": "x", "show_activity": true}]),
        |_| {},
    );

    let shown = next_shown(&mut started.shown).await.unwrap();
    assert_eq!(shown["sync_id"], "song");
    let (mut socket, asked) = dealer_connects(&dealer).await;
    assert_eq!(asked, "/?access_token=fresh", "the renewed token");
    // Spotify says which connection this is; Icebreak asks for its changes.
    let hello = json!({"type": "message", "uri": "hm://pusher/v1/connections/abc%3D"});
    socket.send(Message::text(hello.to_string())).await.unwrap();
    until_seen(&seen, |line| {
        line.starts_with("PUT /v1/me/notifications/player?connection_id=abc%3D ")
    })
    .await;

    let mut paused = song();
    paused["is_playing"] = json!(false);
    let changed = |state| json!({"state": state});
    socket
        .send(dealer_event("PLAYER_STATE_CHANGED", changed(paused)))
        .await
        .unwrap();
    assert_eq!(next_shown(&mut started.shown).await, None);
    let mut next = song();
    next["item"]["id"] = json!("another");
    socket
        .send(dealer_event("PLAYER_STATE_CHANGED", changed(next)))
        .await
        .unwrap();
    let shown = next_shown(&mut started.shown).await.unwrap();
    assert_eq!(shown["sync_id"], "another");

    // The player went away with its device.
    socket
        .send(dealer_event("DEVICE_STATE_CHANGED", json!({})))
        .await
        .unwrap();
    assert_eq!(next_shown(&mut started.shown).await, None);
    assert_eq!(count(&seen, PLAYER), 3);

    // The socket goes; the player is asked again before the next one.
    socket.close(None).await.unwrap();
    drop(socket);
    let (_socket, asked) = dealer_connects(&dealer).await;
    assert_eq!(asked, "/?access_token=fresh");
    assert_eq!(count(&seen, PLAYER), 4);
    assert_eq!(count(&seen, TOKEN), 2, "renewed only when refused");
    for (line, authorization) in seen.lock().unwrap().iter() {
        if line.contains("/api/v9/") {
            assert_eq!(authorization, "discord-token");
        } else {
            assert!(authorization.starts_with("Bearer "), "{line}");
        }
    }

    // The session going ends it.
    drop(started.accounts);
    timeout(WAIT, started.task).await.unwrap().unwrap();
}

/// READY's token goes unasked; a song that ends with no word clears, and
/// a socket gone silent is left for a new one.
#[tokio::test]
async fn a_song_that_runs_out_clears_and_a_silent_socket_is_replaced() {
    let (http, seen) = fake_http(|line, _| {
        if line.starts_with(PLAYER) {
            let mut short = song();
            short["item"]["duration_ms"] = json!(10_000);
            return (200, short.to_string());
        }
        (500, String::new())
    })
    .await;
    let dealer = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut started = follow(
        &http,
        &dealer,
        json!([{"type": "spotify", "id": "x", "show_activity": true, "access_token": "ready"}]),
        |endpoints| {
            endpoints.ping = Duration::from_millis(100);
            endpoints.grace = Duration::from_millis(50);
        },
    );
    assert!(next_shown(&mut started.shown).await.is_some());
    // Held, but never read, so no ping is answered.
    let (_first, asked) = dealer_connects(&dealer).await;
    assert_eq!(asked, "/?access_token=ready");
    assert_eq!(next_shown(&mut started.shown).await, None, "it ran out");
    let (_second, _) = dealer_connects(&dealer).await;
    assert_eq!(count(&seen, TOKEN), 0, "READY's token was good");
}

/// The fakes here speak `ws://`, which never needs a certificate; this
/// reaches the real dealer over TLS with no token, which it refuses with
/// 401 only once the TLS handshake and the request got through. Needs
/// the network: `cargo test -p icebreak-discord -- --ignored
/// reaches_spotifys_real_dealer`.
#[tokio::test]
#[ignore = "reaches dealer.spotify.com"]
async fn reaches_spotifys_real_dealer() {
    let refused = open(format!("{DEALER}/?access_token=")).await.err();
    assert_eq!(refused, Some(Some(StatusCode::UNAUTHORIZED)));
}

#[tokio::test]
async fn a_revoked_link_stops_asking_and_no_link_never_asks() {
    let (http, seen) = fake_http(|_, _| {
        let refusal = json!({"code": REVOKED, "message": "Connection revoked"});
        (400, refusal.to_string())
    })
    .await;
    let dealer = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let started = follow(
        &http,
        &dealer,
        json!([{"type": "github", "id": "x"}]),
        |_| {},
    );
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert!(seen.lock().unwrap().is_empty(), "nothing to watch");
    // Linking one starts it, and being refused ends it, for good.
    let linked = json!([{"type": "spotify", "id": "x", "show_activity": true}]);
    started.accounts.send_modify(|accounts| {
        accounts.keep("7", &linked);
    });
    until_seen(&seen, |line| line.starts_with(TOKEN)).await;
    tokio::time::sleep(BACKOFF_MIN * 3).await;
    assert_eq!(seen.lock().unwrap().len(), 1, "asked once");
    assert!(started.shown.borrow().is_none());
}
