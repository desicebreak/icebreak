use futures_util::{SinkExt, StreamExt};
use serde_json::json;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    time::timeout,
};
use tokio_tungstenite::{WebSocketStream, accept_async, tungstenite::Message};

use super::*;
use crate::spotify::Accounts;

const WAIT: Duration = Duration::from_secs(10);

/// The activities of the next presence this session sends Discord.
async fn sent_activities(peer: &mut WebSocketStream<TcpStream>) -> Value {
    loop {
        let message = timeout(WAIT, peer.next()).await.unwrap().unwrap().unwrap();
        if let Message::Text(text) = message {
            let mut command: Value = serde_json::from_str(text.as_str()).unwrap();
            if command["op"] == 3 {
                return command["d"]["activities"].take();
            }
        }
    }
}

async fn dispatch(peer: &mut WebSocketStream<TcpStream>, sequence: u64, name: &str, data: Value) {
    let dispatch = json!({"op": 0, "s": sequence, "t": name, "d": data});
    peer.send(Message::text(dispatch.to_string()))
        .await
        .unwrap();
}

/// Over sockets, from READY's links and the song to what Discord hears.
#[tokio::test]
async fn the_song_joins_the_presence_and_the_links_follow_discord() {
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("ws://{}", listener.local_addr().unwrap());
    let presence = json!({"status": "online", "since": 0, "activities": [], "afk": false});
    let ready = json!({
        "session_id": "mine",
        "user": {"id": "7", "username": "me"},
        "connected_accounts": [{"type": "spotify", "id": "x", "show_activity": true}],
    });
    let (connected, mut peer) = tokio::join!(Gateway::connect_at(&url, presence.clone()), async {
        let (stream, _) = listener.accept().await.unwrap();
        let mut peer = accept_async(stream).await.unwrap();
        let hello = json!({"op": 10, "d": {"heartbeat_interval": 45_000}});
        peer.send(Message::text(hello.to_string())).await.unwrap();
        // The identify.
        peer.next().await.unwrap().unwrap();
        dispatch(&mut peer, 1, "READY", ready).await;
        peer
    });
    let (gateway, ready) = connected.unwrap();
    // Where the session asks for the links again.
    let http = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let mut api = Api::anonymous().unwrap();
    api.base = format!("http://{}", http.local_addr().unwrap());

    let (snapshots, _watcher) = watch::channel(Arc::new(Snapshot::default()));
    let (live, _) = broadcast::channel(16);
    let names = Arc::new(RwLock::new(Names::default()));
    let (_game, activity) = watch::channel(None);
    let (show_game, _shown) = watch::channel(true);
    let (music, music_seen) = watch::channel(None);
    let (spotify, mut accounts) = watch::channel(Accounts::default());
    let mut shared = Shared {
        snapshots,
        live: live.clone(),
        names: names.clone(),
        notes: super::super::Notes::default(),
        api: Arc::new(api),
        lists: MemberLists::new(vec![], live, names, Presence::Online),
        presence,
        activity,
        show_game,
        music: music_seen,
        spotify,
        plugin_activity: None,
        presence_filter: None,
        inactive: None,
        viewing: None,
        beside: None,
        heard: None,
        client_state: ready::ClientState::default(),
        saved_unreads: icebreak_discord_proto::unread::SavedUnreads::default(),
    };
    let (requests, mut received) = mpsc::unbounded_channel();
    let session = tokio::spawn(async move {
        connected_session(gateway, ready, &mut received, &mut shared).await;
    });
    timeout(WAIT, accounts.changed()).await.unwrap().unwrap();

    let song = json!({"type": 2, "name": "Spotify", "details": "A Song"});
    music.send_replace(Some(Arc::new(song.clone())));
    let mut sent = sent_activities(&mut peer).await;
    while sent != json!([song]) {
        sent = sent_activities(&mut peer).await;
    }
    // Invisible shares none of it, as Discord's client doesn't.
    requests.send(Request::Status("invisible".into())).unwrap();
    assert_eq!(sent_activities(&mut peer).await, json!([]));
    requests.send(Request::Status("online".into())).unwrap();
    assert_eq!(sent_activities(&mut peer).await, json!([song]));
    // A pause takes the song out at once.
    music.send_replace(None);
    assert_eq!(sent_activities(&mut peer).await, json!([]));

    // The links changed, so Discord is asked which they are: none now.
    dispatch(&mut peer, 2, "USER_CONNECTIONS_UPDATE", json!({})).await;
    let (mut asked, _) = timeout(WAIT, http.accept()).await.unwrap().unwrap();
    let mut line = [0; 4096];
    let got = asked.read(&mut line).await.unwrap();
    assert!(String::from_utf8_lossy(&line[..got]).starts_with("GET /users/@me/connections "));
    asked
        .write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\n[]")
        .await
        .unwrap();
    timeout(WAIT, accounts.changed()).await.unwrap().unwrap();

    session.abort();
}
