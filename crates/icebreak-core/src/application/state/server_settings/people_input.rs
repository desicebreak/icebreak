//! What's done on Members and Invites, and what Discord answers.
//! (the behaviour is in the admin area; this file holds the types)

use super::*;
use crate::chat::{InvitesAction, ListedMember, MembersQuery, ServerInvite};

pub fn members(server: String, query: MembersQuery) -> Effect {
    Effect::Backend(Command::Discord(DiscordCommand::Members { server, query }))
}
