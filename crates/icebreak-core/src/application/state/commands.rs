//! Apps' commands: the `/` picker in the composer, the options of the
//! (the behaviour is in the conversation area; this file holds the types)

use super::*;
use crate::chat::{CommandIndex, CommandRun};

/// The open room's apps' commands, once the person typed `/` there.
#[derive(Default)]
pub struct AppCommands {
    /// The room whose index was asked for, until it comes.
    pub asked: Option<String>,
    /// A room and its index, merged from its server's or DM's and the
    /// account's own; the service keeps the indexes themselves.
    pub kept: Option<(String, Arc<CommandIndex>)>,
    /// Why the open room's index couldn't load.
    pub error: Option<String>,
}

impl AppCommands {
    /// `room`'s index, once it came.
    pub fn index(&self, room: &str) -> Option<&Arc<CommandIndex>> {
        self.kept
            .as_ref()
            .filter(|(kept, _)| kept == room)
            .map(|(_, index)| index)
    }

    /// Whether `room`'s index was asked for and hasn't come yet.
    pub fn loading(&self, room: &str) -> bool {
        self.asked.as_deref() == Some(room)
    }
}

/// A command the `/` picker offers: a command, or one of its subcommands.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SlashCommand {
    /// The command's id in the index.
    pub command: String,
    /// The group and subcommand names after the command's, if any.
    pub path: Vec<String>,
    /// As the picker shows it after `/`: `config set`.
    pub name: String,
    pub description: String,
    pub app: String,
    pub app_name: String,
    /// The address of the app's icon, if it has one.
    pub app_icon: Option<String>,
}

/// Which "Apps" submenu a command is for: a message's menu, whose message
/// commands (`MESSAGE`, type 3) act on that message, or a person's, whose
/// user commands (`USER`, type 2) act on them.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandTarget {
    Message,
    User,
}
