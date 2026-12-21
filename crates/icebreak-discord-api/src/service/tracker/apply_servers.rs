use super::*;

mod account;
mod channels;
mod guilds;
mod voice;

impl Tracker {
    pub(super) fn apply_servers(&mut self, event: &Event, data: &Value) -> bool {
        match event {
            Event::SessionsReplace
            | Event::UserConnectionsUpdate
            | Event::ReadySupplemental
            | Event::RelationshipAdd
            | Event::RelationshipUpdate
            | Event::RelationshipRemove
            | Event::UserSettingsProtoUpdate
            | Event::UserUpdate
            | Event::PresenceUpdate => self.apply_account(event, data),
            Event::VoiceStateUpdate
            | Event::CallCreate
            | Event::CallUpdate
            | Event::CallDelete
            | Event::VoiceChannelStartTimeUpdate
            | Event::StreamCreate
            | Event::StreamUpdate
            | Event::StreamDelete => self.apply_voice(event, data),
            Event::GuildCreate
            | Event::GuildMemberUpdate
            | Event::GuildMemberRemove
            | Event::GuildRoleCreate
            | Event::GuildRoleUpdate
            | Event::GuildRoleDelete
            | Event::GuildScheduledEventCreate
            | Event::GuildScheduledEventUpdate
            | Event::GuildScheduledEventDelete
            | Event::GuildEmojisUpdate
            | Event::GuildStickersUpdate
            | Event::GuildUpdate
            | Event::GuildDelete
            | Event::GuildMemberListUpdate
            | Event::PassiveUpdateV1
            | Event::PassiveUpdateV2
            | Event::GuildMembersChunk => self.apply_guilds(event, data),
            Event::ChannelCreate
            | Event::ChannelUpdate
            | Event::ChannelDelete
            | Event::ChannelRecipientAdd
            | Event::ChannelRecipientRemove
            | Event::MessageCreate
            | Event::ChannelInfo
            | Event::ThreadCreate
            | Event::ThreadUpdate
            | Event::ThreadDelete
            | Event::ThreadListSync
            | Event::ThreadMemberUpdate
            | Event::ThreadMembersUpdate
            | Event::MessageDelete => self.apply_channels(event, data),
            _ => false,
        }
    }
}
