//! Matrix and Fluxer accounts on a phone: their servers, direct messages,
//! conversations and My Account keep to the window, and so does the choice of
//! network on the sign-in screen.

use std::sync::Arc;

use icebreak_model::{
    chat::{ChatRoom, ChatServer},
    network::Network,
};
use icebreak_protocol::chat::{AccountEvent, AccountView, Connection, Event, OwnAccount, SignedIn};
use rune::Runtime;

use super::{HIGH, WIDE, past_the_sides, reach};
use crate::tests::{mobile_nav::phone, press, signed_out};
use crate::window::Window;

const NAME: &str = "Someone with a rather long account name that has to be cut";

/// Long enough for a page to have slid into its place.
fn settle(runtime: &mut Runtime<Window>) {
    runtime.invalidate();
    for _ in 0..60 {
        runtime.frame(1.0 / 60.0);
    }
}

/// A window signed in to `network` alone, with a server and a direct message.
fn signed_in(network: Network, trusted: bool) -> Runtime<Window> {
    // The preview's rooms, as this network's.
    let preview = phone();
    let rooms = &preview.state.client.state().rooms;
    let room = |direct: bool, id: &str| {
        let kept = rooms
            .iter()
            .find(|room| room.direct == direct && !room.voice)
            .expect("the preview has one");
        Arc::new(ChatRoom {
            id: id.to_owned(),
            network,
            ..ChatRoom::clone(kept)
        })
    };
    let mut view = AccountView::new(network);
    view.status = Connection::Online;
    view.user = Some("me".into());
    view.account = Some(OwnAccount {
        name: NAME.into(),
        ..Default::default()
    });
    view.signed_in = Some(SignedIn {
        user: NAME.into(),
        trusted,
        storage: "Credentials are stored in the Android Keystore.",
    });
    view.rooms = [room(true, "a-direct"), room(false, "a-channel")].into();
    view.servers = [Arc::new(ChatServer {
        id: "a-server".into(),
        name: "A server with a long name".into(),
        channels: vec!["a-channel".into()],
        ..Default::default()
    })]
    .into();
    let mut runtime = signed_out();
    runtime.set_viewport((WIDE, HIGH), 1.0);
    runtime.frame(1.0 / 60.0);
    runtime
        .state
        .client
        .apply(Event::Account(network, AccountEvent::View(Arc::new(view))));
    settle(&mut runtime);
    runtime
}

fn fits(runtime: &Runtime<Window>, what: &str) {
    let past = past_the_sides(runtime);
    assert!(past.is_empty(), "{what}: {past:?}");
}

/// Opens the first row listed, checks the conversation and comes back.
fn conversation(runtime: &mut Runtime<Window>, what: &str) {
    press(runtime, "row");
    settle(runtime);
    assert!(runtime.find("composer").is_some(), "{what}: no composer");
    fits(runtime, what);
    press(runtime, "mobile/back");
    settle(runtime);
}

#[test]
fn matrix_and_fluxer_accounts_fit_a_phone() {
    for network in [Network::Matrix, Network::Fluxer] {
        let name = network.info().name;
        let mut runtime = signed_in(network, true);
        fits(&runtime, &format!("{name}'s home"));
        press(&mut runtime, "rail/a-server");
        settle(&mut runtime);
        fits(&runtime, &format!("{name}'s server"));
        conversation(&mut runtime, &format!("{name}'s channel"));
        press(&mut runtime, "rail/dms");
        settle(&mut runtime);
        fits(&runtime, &format!("{name}'s direct messages"));
        conversation(&mut runtime, &format!("{name}'s direct message"));
        press(&mut runtime, "account/settings");
        settle(&mut runtime);
        fits(&runtime, &format!("{name}'s settings"));
        press(&mut runtime, "settings/nav/account");
        settle(&mut runtime);
        fits(&runtime, &format!("{name}'s My Account"));
        reach(&mut runtime, "settings/signout").unwrap();
    }
}

/// A Fluxer account reports no trusted device, having none to verify.
#[test]
fn only_a_matrix_device_is_asked_to_be_verified() {
    if !icebreak_app_state::signs_in(Network::Matrix) {
        return;
    }
    for network in [Network::Matrix, Network::Fluxer] {
        let mut runtime = signed_in(network, false);
        press(&mut runtime, "rail/a-server");
        settle(&mut runtime);
        press(&mut runtime, "row");
        settle(&mut runtime);
        assert_eq!(
            runtime.find("verify/banner").is_some(),
            network == Network::Matrix,
            "{}",
            network.info().name
        );
    }
}

/// With the networks `ICEBREAK_TEST_NETWORKS` lists.
#[test]
fn each_networks_way_in_fits_a_phone() {
    let mut runtime = signed_out();
    runtime.set_viewport((WIDE, HIGH), 1.0);
    settle(&mut runtime);
    for info in icebreak_app_state::networks() {
        if icebreak_app_state::networks().len() < 2 {
            break;
        }
        let choice = format!("signin/network/{}", info.id);
        reach(&mut runtime, &choice).unwrap();
        press(&mut runtime, &choice);
        settle(&mut runtime);
        fits(&runtime, &format!("{}'s way in", info.name));
    }
    fits(&runtime, "the sign-in screen");
}
