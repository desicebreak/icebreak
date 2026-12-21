use super::*;
use crate::application::member_fixture::{member_server as server, with_clubs};
use MenuChoice::*;
use icebreak_protocol::chat::MemberChange;

const SERVER: &str = "discord:10";
const GENERAL: &str = "discord:10:11";

fn staff() -> Application {
    server(&["30"])
}

fn names(servers: Vec<&ChatServer>) -> Vec<&str> {
    servers
        .into_iter()
        .map(|server| server.name.as_str())
        .collect()
}

const LOUNGE: &str = "discord:10:12";

mod member_calls;
mod member_choices;
