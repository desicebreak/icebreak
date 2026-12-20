//! Disposable accounts and rooms on the local test homeserver
//! (`scripts/test-stack up`), for the live tests here and in `icebreak-core`,
//! which keep the networks beside each other.
use matrix_sdk::{
    Client,
    ruma::{
        OwnedRoomId,
        api::client::{
            account::register as register_account,
            room::create_room,
            uiaa::{AuthData, Dummy},
        },
        events::room::message::RoomMessageEventContentWithoutRelation,
        serde::Raw,
    },
};

use crate::session::Session;

/// Where the test stack's homeserver listens.
pub const HOMESERVER: &str = "http://localhost:18008";

/// The password of every disposable account.
pub const PASSWORD: &str = "talk-test-only";

/// Registers an account and returns its name.
pub async fn register() -> String {
    let account = format!("icebreak_chat_{}", uuid::Uuid::new_v4().simple());
    let registration = Client::builder()
        .homeserver_url(HOMESERVER)
        .build()
        .await
        .unwrap();
    let mut request = register_account::v3::Request::new();
    request.username = Some(account.clone());
    request.password = Some(PASSWORD.into());
    request.inhibit_login = true;
    request.auth = Some(AuthData::Dummy(Dummy::new()));
    registration.send(request).await.unwrap();
    account
}

/// Creates an encrypted room `session` owns.
pub async fn encrypted_room(session: &Session, name: &str) -> OwnedRoomId {
    let mut request = create_room::v3::Request::new();
    request.name = Some(name.into());
    request.initial_state = vec![Raw::from_json_string(serde_json::json!({"type":"m.room.encryption","state_key":"","content":{"algorithm":"m.megolm.v1.aes-sha2"}}).to_string()).unwrap()];
    session
        .client
        .create_room(request)
        .await
        .unwrap()
        .room_id()
        .to_owned()
}

/// Sends a plain text message to `room` as `session`.
pub async fn say(session: &Session, room: &OwnedRoomId, text: &str) {
    session
        .client
        .get_room(room)
        .unwrap()
        .send(RoomMessageEventContentWithoutRelation::text_plain(text).with_relation(None))
        .await
        .unwrap();
}
