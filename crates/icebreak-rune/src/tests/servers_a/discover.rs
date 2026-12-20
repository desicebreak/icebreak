use icebreak_model::chat::DiscoverableServer;

use super::settle;
use crate::tests::{press, preview};

#[test]
fn discovery_cards_offer_join_and_the_search_button() {
    let mut runtime = preview();
    press(&mut runtime, "rail/discover");
    assert!(runtime.find("discover/screen").is_some());
    assert!(runtime.find("discover/search-go").is_some());
    {
        let disc = runtime
            .state
            .client
            .app
            .state
            .discover
            .as_mut()
            .expect("discover state open");
        disc.guilds.push(DiscoverableServer {
            id: "guild-7".into(),
            name: "Gophers".into(),
            description: "Go".into(),
            icon: None,
            splash: None,
            members: 10,
            online: 3,
            vanity_url: None,
            verified: false,
            partnered: false,
        });
        disc.total = 5;
    }
    settle(&mut runtime);
    assert!(runtime.find("discover/join/guild-7").is_some());
    // More servers exist than are listed.
    assert!(runtime.find("discover/more").is_some());
}
