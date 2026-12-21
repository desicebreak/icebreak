//! What a plugin asks the application to do: the calls it routes and the small ones it answers.

use super::chat::PluginsCallsChat;
use super::more::PluginsCallsMore;
use super::places::PluginsCallsPlaces;
use super::*;
#[doc(hidden)]
pub trait PluginsCallsActions {
    /// Carries out a call only the application can, and says what it answered.
    ///
    /// Each one wraps something Icebreak already does: the token, the rate
    /// limiter and the confirmation of a link stay where they are, and the
    /// plugin only names what it wants.
    fn plugins_call(
        &mut self,
        plugin: &icebreak_plugin_api::PluginId,
        request: icebreak_app_state::plugins::state::AppCall,
    ) -> (Vec<AppEffect>, icebreak_plugin_api::call::HostReturn);
    /// Whether an id names something the sidebar lists: a conversation, a
    /// server, a folder or a category. A plugin can only act on a place the
    /// person can see.
    /// A Discord server the account is in, by its id or its place
    /// (`discord:<id>`), as its raw id; none for one it isn't in.
    fn plugin_server(&self, server: &str) -> Option<String>;
    fn listed_place(&self, place: &str) -> bool;
    /// A place a plugin names as Icebreak's own lists hold it: a server by the
    /// bare guild every surface sends is `discord:<guild>` there; a room, a
    /// folder or a category is already that.
    fn plugin_place(&self, place: &str) -> String;
    /// The emoji `messages.react` sends for a plugin, in whichever shape it
    /// named one (`name:id`, `<:name:id>`, `<a:name:id>`, `:name:`, the
    /// character), and whether this account's reaction with it is on the
    /// message already. A `:name:` is the message's own emoji of that name, or
    /// one this account may use; none when neither has it.
    fn plugin_reaction(&self, message: &str, emoji: &str) -> Option<(String, bool)>;
    /// Whether this Icebreak can change a Discord account at all: it is linked,
    /// and the window isn't showing the preview that has no account behind it.
    fn ready_for_discord(&self) -> Result<(), String>;
    /// The custom status a plugin asked for, sent without the person's status
    /// editor being open: that editor is a dialog nobody opened here.
    fn plugin_status(
        &self,
        emoji: Option<String>,
        text: String,
        clear_after: Option<u64>,
    ) -> Result<Vec<AppEffect>, String>;
    /// Starts a reply to, or an edit of, a message the open conversation holds.
    fn plugin_compose(
        &mut self,
        room: &str,
        message: &str,
        edit: bool,
    ) -> Result<Vec<AppEffect>, String>;
    /// `discord.set_mute`'s length of time, as the application mutes with: the
    /// wire carries it as a plugin's call does, and the room's own switch takes
    /// this application's.
    fn plugin_muting(mute: icebreak_plugin_api::call::Mute) -> icebreak_model::chat::Muting;
    /// Pauses a server's invites, or resumes them, as Security Actions does.
    fn plugin_pause_invites(
        &self,
        server: &str,
        invites: bool,
        dms: bool,
        hours: u8,
    ) -> Result<Vec<AppEffect>, String>;
    /// Adds a server's emoji, through the reader a person's own picture goes
    /// through, and then the upload a person's does.
    #[cfg(feature = "discord")]
    fn plugin_add_emoji(
        &self,
        server: &str,
        name: &str,
        image: &[u8],
    ) -> Result<Vec<AppEffect>, String>;
    #[cfg(not(feature = "discord"))]
    fn plugin_add_emoji(
        &mut self,
        _server: &str,
        _name: &str,
        _image: &[u8],
    ) -> Result<Vec<AppEffect>, String>;
    /// The same for a server's stickers.
    #[cfg(feature = "discord")]
    fn plugin_add_sticker(
        &self,
        server: &str,
        name: &str,
        tags: &str,
        description: &str,
        image: &[u8],
    ) -> Result<Vec<AppEffect>, String>;
    #[cfg(not(feature = "discord"))]
    fn plugin_add_sticker(
        &mut self,
        _server: &str,
        _name: &str,
        _tags: &str,
        _description: &str,
        _image: &[u8],
    ) -> Result<Vec<AppEffect>, String>;
    /// Whether this account may add an emoji or a sticker to a server: what
    /// Emoji's and Stickers' own buttons ask for.
    fn may_add_expressions(&self, server: &str) -> Result<(), String>;
    /// Writes the files a plugin made where the upload reads them:
    /// `<data>/plugins-attach/<plugin>/<n>/<name>`, a folder per send so two
    /// files of one name don't meet. A send's folder is removed once it is ten
    /// minutes old, by the next send, which is long after its upload read it.
    fn plugins_write_made(
        &self,
        plugin: &icebreak_plugin_api::PluginId,
        made: Vec<icebreak_app_state::plugins::state::MadeFile>,
    ) -> Result<Vec<std::path::PathBuf>, String>;
    /// Sends a plugin's text in a room, leaving the person's own draft where it
    /// was.
    fn plugins_send_a_message(
        &mut self,
        room: &str,
        body: String,
        files: Vec<std::path::PathBuf>,
    ) -> Result<Vec<AppEffect>, String>;
}

impl PluginsCallsActions for Application {
    fn plugins_call(
        &mut self,
        plugin: &icebreak_plugin_api::PluginId,
        request: icebreak_app_state::plugins::state::AppCall,
    ) -> (Vec<AppEffect>, icebreak_plugin_api::call::HostReturn) {
        use icebreak_app_state::plugins::state::AppCall;
        let done = icebreak_plugin_api::call::HostReturn::Ok(serde_json::Value::Bool(true));
        let request = with_items(request);
        match request {
            AppCall::Send { .. }
            | AppCall::Edit { .. }
            | AppCall::Delete { .. }
            | AppCall::React { .. }
            | AppCall::JumpTo { .. }
            | AppCall::SetSetting { .. }
            | AppCall::RetainStyle { .. }
            | AppCall::GetDraft { .. }
            | AppCall::SetDraft { .. }
            | AppCall::Insert { .. }
            | AppCall::Notify { .. }
            | AppCall::Copy { .. }
            | AppCall::Open { .. } => self.plugins_call_chat(plugin, request, done),
            AppCall::SetStatus { .. }
            | AppCall::SetCustomStatus { .. }
            | AppCall::SetActivity { .. }
            | AppCall::MarkRead { .. }
            | AppCall::SetMute { .. }
            | AppCall::OpenRoom { .. }
            | AppCall::OpenProfile { .. }
            | AppCall::OpenBeside { .. }
            | AppCall::CloseBeside
            | AppCall::SwapBeside
            | AppCall::OpenRoleSettings { .. }
            | AppCall::StartReply { .. }
            | AppCall::StartEdit { .. }
            | AppCall::Reactors { .. }
            | AppCall::PauseInvites { .. }
            | AppCall::AddEmoji { .. }
            | AppCall::AddSticker { .. } => self.plugins_call_places(plugin, request, done),
            AppCall::LoadSound { .. }
            | AppCall::PlaySound { .. }
            | AppCall::PlayLoaded { .. }
            | AppCall::SaveFile { .. }
            | AppCall::OpenFile { .. }
            | AppCall::Drafts
            | AppCall::RecordStop
            | AppCall::Record { .. }
            | AppCall::SetPluginActivity { .. }
            | AppCall::SetProfile { .. }
            | AppCall::Search { .. }
            | AppCall::Sessions
            | AppCall::Affinities { .. }
            | AppCall::SendVoice { .. }
            | AppCall::Messages { .. }
            | AppCall::Badges { .. }
            | AppCall::MediaFetch { .. }
            | AppCall::ServerDetails { .. }
            | AppCall::FavouriteGifs
            | AppCall::Servers
            | AppCall::Profile { .. }
            | AppCall::Relations { .. }
            | AppCall::Invite { .. }
            | AppCall::Arrange { .. }
            | AppCall::Moderate { .. }
            | AppCall::Spotify { .. }
            | AppCall::More { .. }
            | AppCall::VoiceSettings
            | AppCall::VoiceSet { .. }
            | AppCall::VoiceJoin { .. }
            | AppCall::OpenInvite { .. }
            | AppCall::Folders
            | AppCall::VoiceLeave
            | AppCall::PlayRecording { .. }
            | AppCall::Speak { .. } => self.plugins_call_more(plugin, request, done),
        }
    }

    fn plugin_server(&self, server: &str) -> Option<String> {
        let guild = ids::split_server(server).unwrap_or(server);
        let place = icebreak_model::ids::server_in(Network::Discord, guild);
        self.state
            .servers
            .iter()
            .any(|known| known.id == place)
            .then(|| guild.to_owned())
    }

    fn listed_place(&self, place: &str) -> bool {
        let place = self.plugin_place(place);
        let place = place.as_str();
        self.state.rooms.iter().any(|room| room.id == place)
            || self.state.servers.iter().any(|server| server.id == place)
            || self.state.is_folder(place)
            || self.state.is_category(place)
    }

    fn plugin_place(&self, place: &str) -> String {
        if icebreak_plugin_api::shapes::snowflake(place) {
            let server = icebreak_model::ids::server_in(Network::Discord, place);
            if self.state.servers.iter().any(|known| known.id == server) {
                return server;
            }
        }
        place.to_owned()
    }

    fn plugin_reaction(&self, message: &str, emoji: &str) -> Option<(String, bool)> {
        let held = self.state.message(message);
        let mine = |key: &str| {
            held.is_some_and(|held| {
                held.reactions
                    .iter()
                    .any(|reaction| reaction.key == key && reaction.mine)
            })
        };
        if let Some(view) = icebreak_plugin_api::shapes::emoji(emoji) {
            let shown = match &view.id {
                Some(_) => format!(":{}:", view.name),
                None => view.key.clone(),
            };
            return Some((view.key, mine(&shown)));
        }
        let named = emoji.trim();
        let found = held
            .and_then(|held| held.emoji.iter().find(|known| known.text == named))
            .map(|known| (known.text.clone(), known.id.clone()))
            .or_else(|| {
                self.usable_emoji()
                    .into_iter()
                    .flat_map(|set| set.emoji)
                    .find(|known| known.text == named)
                    .map(|known| (known.text, known.id))
            });
        match found {
            Some((text, id)) => Some((format!("{}:{id}", text.trim_matches(':')), mine(&text))),
            // A reaction the message shows by that name is one Discord knows.
            None if held.is_some_and(|held| held.reactions.iter().any(|r| r.key == named)) => {
                Some((named.to_owned(), mine(named)))
            }
            None => None,
        }
    }

    fn ready_for_discord(&self) -> Result<(), String> {
        if self.state.preview || self.state.discord().user.is_none() {
            return Err("this Icebreak has no Discord account signed in".to_owned());
        }
        Ok(())
    }

    fn plugin_status(
        &self,
        emoji: Option<String>,
        text: String,
        clear_after: Option<u64>,
    ) -> Result<Vec<AppEffect>, String> {
        self.ready_for_discord()?;
        let text = text.trim().to_owned();
        let emoji = emoji.filter(|emoji| !emoji.is_empty());
        let command = |status: Option<icebreak_model::chat::CustomStatus>| {
            AppEffect::Backend(Command::Account(
                icebreak_protocol::chat::AccountCommand::SetCustomStatus(status),
            ))
        };
        if text.is_empty() && emoji.is_none() {
            return Ok(vec![command(None)]);
        }
        let (emoji, emoji_id) = match emoji {
            Some(name) if name.contains(':') => {
                let found = self.status_emoji(&name).map_err(str::to_owned)?;
                (
                    Some(found.text.trim_matches(':').to_owned()),
                    Some(found.id),
                )
            }
            emoji => (emoji, None),
        };
        Ok(vec![command(Some(icebreak_model::chat::CustomStatus {
            text,
            emoji,
            emoji_id,
            expires_at_ms: clear_after.map(|seconds| {
                icebreak_text::clock::now_ms().saturating_add(seconds.saturating_mul(1000))
            }),
        }))])
    }

    fn plugin_compose(
        &mut self,
        room: &str,
        message: &str,
        edit: bool,
    ) -> Result<Vec<AppEffect>, String> {
        if self.state.message(message).is_none() {
            return Err(format!(
                "{message} isn't a message the open conversation holds"
            ));
        }
        let Some(open) = self.state.room_of(message) else {
            return Err(format!(
                "{message} isn't a message the open conversation holds"
            ));
        };
        if open != room {
            return Err(format!("{message} is in {open}, not {room}"));
        }
        let message = message.to_owned();
        Ok(if edit {
            self.dispatch(AppAction::Edit(message))
        } else {
            self.dispatch(AppAction::Reply(message))
        })
    }

    fn plugin_muting(mute: icebreak_plugin_api::call::Mute) -> icebreak_model::chat::Muting {
        match mute {
            icebreak_plugin_api::call::Mute::Off => icebreak_model::chat::Muting::Off,
            icebreak_plugin_api::call::Mute::Always => icebreak_model::chat::Muting::Always,
            icebreak_plugin_api::call::Mute::Minutes(minutes) => {
                icebreak_model::chat::Muting::Minutes(minutes)
            }
        }
    }

    fn plugin_pause_invites(
        &self,
        server: &str,
        invites: bool,
        dms: bool,
        hours: u8,
    ) -> Result<Vec<AppEffect>, String> {
        if !self.state.servers.iter().any(|listed| listed.id == server) {
            return Err(format!("{server} isn't a server this account is in"));
        }
        // The lengths Discord's own dialog offers; anything else takes the
        // longest, which is what pausing for good looks like there.
        let offered = icebreak_app_state::PAUSE_HOURS;
        let hours = if offered.contains(&hours) {
            hours
        } else {
            offered[offered.len() - 1]
        };
        if !self.may(server, icebreak_model::chat::Permission::ManageServer) {
            return Err(format!(
                "you don't have Manage Server in {server}, so a plugin can't pause its invites"
            ));
        }
        Ok(vec![AppEffect::Backend(Command::Server(
            icebreak_protocol::chat::ServerCommand::Invites {
                server: server.to_owned(),
                action: icebreak_protocol::chat::InvitesAction::Pause {
                    invites,
                    dms,
                    hours,
                },
            },
        ))])
    }

    #[cfg(feature = "discord")]
    fn plugin_add_emoji(
        &self,
        server: &str,
        name: &str,
        image: &[u8],
    ) -> Result<Vec<AppEffect>, String> {
        self.may_add_expressions(server)?;
        let name = icebreak_app_admin::emoji_name(name.trim());
        if name.chars().count() < 2 {
            return Err("an emoji's name is at least two characters".to_owned());
        }
        let read = icebreak_app_state::state::network_taps()
            .plugins
            .read_emoji
            .ok_or("this build has no Discord, so it has no emoji to add")?;
        let picture = with_brought_picture(image, read)?;
        Ok(vec![AppEffect::Backend(Command::Server(
            icebreak_protocol::chat::ServerCommand::Emoji {
                server: server.to_owned(),
                action: icebreak_protocol::chat::EmojiAction::Upload { name, picture },
            },
        ))])
    }

    #[cfg(not(feature = "discord"))]
    fn plugin_add_emoji(
        &mut self,
        _server: &str,
        _name: &str,
        _image: &[u8],
    ) -> Result<Vec<AppEffect>, String> {
        Err("this build has no Discord, so it has no emoji to add".to_owned())
    }

    #[cfg(feature = "discord")]
    fn plugin_add_sticker(
        &self,
        server: &str,
        name: &str,
        tags: &str,
        description: &str,
        image: &[u8],
    ) -> Result<Vec<AppEffect>, String> {
        self.may_add_expressions(server)?;
        let name = name.trim().to_owned();
        if name.is_empty() {
            return Err("a sticker needs a name".to_owned());
        }
        let read = icebreak_app_state::state::network_taps()
            .plugins
            .read_sticker
            .ok_or("this build has no Discord, so it has no stickers to add")?;
        let file = with_brought_picture(image, read)?;
        Ok(vec![AppEffect::Backend(Command::Server(
            icebreak_protocol::chat::ServerCommand::Stickers {
                server: server.to_owned(),
                action: Box::new(icebreak_protocol::chat::StickerAction::Upload {
                    form: icebreak_protocol::chat::StickerForm {
                        name,
                        tags: tags.trim().to_owned(),
                        description: description.trim().to_owned(),
                    },
                    file,
                }),
            },
        ))])
    }

    #[cfg(not(feature = "discord"))]
    fn plugin_add_sticker(
        &mut self,
        _server: &str,
        _name: &str,
        _tags: &str,
        _description: &str,
        _image: &[u8],
    ) -> Result<Vec<AppEffect>, String> {
        Err("this build has no Discord, so it has no stickers to add".to_owned())
    }

    fn may_add_expressions(&self, server: &str) -> Result<(), String> {
        if !self.state.servers.iter().any(|listed| listed.id == server) {
            return Err(format!("{server} isn't a server this account is in"));
        }
        let rules = self.expression_rules(server);
        if !(rules.manage || rules.create) {
            return Err(format!(
                "you may not add expressions in {server}, so a plugin can't either"
            ));
        }
        Ok(())
    }

    fn plugins_write_made(
        &self,
        plugin: &icebreak_plugin_api::PluginId,
        made: Vec<icebreak_app_state::plugins::state::MadeFile>,
    ) -> Result<Vec<std::path::PathBuf>, String> {
        let Some(root) = self
            .state
            .plugins
            .as_ref()
            .map(|plugins| plugins.attach_dir().join(plugin.as_str()))
        else {
            return Err("the plugin system isn't running".to_owned());
        };
        if let Ok(old) = std::fs::read_dir(&root) {
            let stale = std::time::Duration::from_secs(10 * 60);
            for entry in old.flatten() {
                let old_enough = entry
                    .metadata()
                    .and_then(|metadata| metadata.modified())
                    .ok()
                    .and_then(|modified| modified.elapsed().ok())
                    .is_some_and(|age| age > stale);
                if old_enough {
                    let _ = std::fs::remove_dir_all(entry.path());
                }
            }
        }
        let folder = root.join(icebreak_text::clock::now_ms().to_string());
        std::fs::create_dir_all(&folder)
            .map_err(|error| format!("couldn't keep the plugin's files: {error}"))?;
        made.into_iter()
            .map(|file| {
                let name = if file.spoiler {
                    format!("SPOILER_{}", file.name)
                } else {
                    file.name
                };
                let path = folder.join(&name);
                std::fs::write(&path, &file.bytes)
                    .map_err(|error| format!("couldn't keep {name}: {error}"))?;
                Ok(path)
            })
            .collect()
    }

    fn plugins_send_a_message(
        &mut self,
        room: &str,
        body: String,
        files: Vec<std::path::PathBuf>,
    ) -> Result<Vec<AppEffect>, String> {
        // The plugin's files, read the way a file the person adds is, in
        // place of whatever the person had staged, which waits for them.
        let staged: Vec<icebreak_model::chat::Staged> = files
            .into_iter()
            .map(|path| icebreak_model::chat::Staged::read(path, PLUGIN_FILE_LIMIT))
            .collect::<Result<_, _>>()?;
        let saved_files = self.state.staged.remove(room);
        if !staged.is_empty() {
            self.state.staged.insert(room.to_owned(), staged);
        }
        let saved = self.state.drafts.get(room).cloned();
        self.state.drafts.insert(room.to_owned(), body);
        self.plugin_sending = true;
        let effects = self.send_composed_in(room.to_owned());
        self.plugin_sending = false;
        self.state.staged.remove(room);
        if let Some(files) = saved_files {
            self.state.staged.insert(room.to_owned(), files);
        }
        match saved {
            Some(draft) => {
                self.state.drafts.insert(room.to_owned(), draft);
            }
            None => {
                self.state.drafts.remove(room);
            }
        }
        Ok(effects)
    }
}
