//! The dialogs a Discord link opens beside the invite's: an application's
//! authorization with its server list, a gift, and a scheduled event.

use icebreak_app_state::OAuthDialog;
use icebreak_protocol::chat::{OAuthGuild, OAuthPreview};

use super::{press, preview};

fn guild(id: &str, name: &str) -> OAuthGuild {
    OAuthGuild {
        id: id.into(),
        name: name.into(),
        icon: None,
        can_add: true,
    }
}

#[test]
fn the_authorization_adds_the_app_to_a_chosen_server_and_closes() {
    let mut runtime = preview();
    runtime.state.client.app.state.oauth = Some(OAuthDialog {
        query: Some("client_id=1".into()),
        preview: Some(OAuthPreview {
            query: "client_id=1".into(),
            name: "Helper".into(),
            about: Some("Helps".into()),
            icon: None,
            bot: None,
            wants: vec!["Add a bot to a server"],
            permissions: None,
            controls_client: false,
            authorized: false,
            redirect: None,
            guild_install: true,
            guild_locked: false,
            wanted_guild: None,
            guilds: vec![guild("1", "Rustaceans"), guild("2", "Gophers")],
        }),
        guild: Some("1".into()),
        ..OAuthDialog::default()
    });
    runtime.invalidate();
    runtime.frame(1.0 / 60.0);
    assert!(runtime.find("link/oauth").is_some());
    assert!(
        runtime
            .elements()
            .iter()
            .any(|e| e.text.as_deref() == Some("ADD TO SERVER")),
        "the picker says what it is for"
    );
    press(&mut runtime, "link/oauth/guild");
    press(&mut runtime, "link/oauth/guild/1");
    assert_eq!(
        runtime
            .state
            .client
            .state()
            .oauth
            .as_ref()
            .and_then(|dialog| dialog.guild.as_deref()),
        Some("2")
    );
    assert!(
        runtime.find("link/oauth/guild/1").is_none(),
        "the list closes"
    );
    press(&mut runtime, "link/oauth/close");
    assert!(runtime.state.client.state().oauth.is_none());
    assert!(runtime.find("link/oauth").is_none());
}
