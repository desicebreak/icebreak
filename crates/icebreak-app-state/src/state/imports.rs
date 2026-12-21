//! What the state's files and the areas' behaviour import in common: the types of the chat
//! layer they name. The areas' crates reach them through `prelude`.

pub use crate::discord;
pub use icebreak_model::{
    capability::{AccountCapability, Capability, ServerCapability},
    chat::{
        AccountPresence, ChatMember, ChatMessage, ChatRoom, ChatServer, Contact, MemberRows,
        MentionGroup, Picture, Profile, ProfileRole, Reaction, Reacts, Reply, Role,
    },
    directory::prelude::*,
    ids,
    network::{Markup, Network},
    voice::{JoinSound, Phase},
};
pub use icebreak_protocol::chat::{
    AccountCommand, AppsCommand, Command, Event, ExpressionCommand, ForwardFailure, MediaCommand,
    PeopleCommand, RoomCommand, ServerCommand,
};
pub use icebreak_protocol::chat::{
    AccountEvent, AppsEvent, ExpressionEvent, MediaEvent, PeopleEvent, RoomEvent, ServerEvent,
};
#[cfg(feature = "plugins")]
pub use icebreak_protocol::chat::{PluginCommand, PluginEvent};
pub use icebreak_text::mention::{self, Candidate, Target};
pub use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::Arc,
};
