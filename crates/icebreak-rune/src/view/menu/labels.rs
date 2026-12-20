//! The words of the menus' rows, which group each belongs to (the lines
//! drawn between groups), and the colours and order Discord gives them.

use icebreak_core::{
    application::MenuChoice,
    chat::NotifyLevel,
    i18n::{self, tr},
};

/// What a menu row says for a choice.
pub fn label(choice: MenuChoice) -> &'static str {
    match choice {
        MenuChoice::MarkRead => tr("Mark as read"),
        MenuChoice::JoinVoice => tr("Join voice"),
        MenuChoice::OpenChat => tr("Open chat"),
        MenuChoice::Profile => tr("Profile"),
        MenuChoice::Message => tr("Message"),
        MenuChoice::AddFriend => tr("Add friend"),
        MenuChoice::AcceptFriend => tr("Accept friend request"),
        MenuChoice::CancelFriendRequest => tr("Cancel friend request"),
        MenuChoice::Pin => tr("Pin"),
        MenuChoice::Unpin => tr("Unpin"),
        MenuChoice::Call => tr("Start call"),
        MenuChoice::AddNote => tr("Add note"),
        MenuChoice::AddNickname => tr("Add friend nickname"),
        MenuChoice::EditNickname => tr("Change friend nickname"),
        MenuChoice::CloseDm => tr("Close DM"),
        MenuChoice::LeaveGroup => tr("Leave group"),
        MenuChoice::EditGroup => tr("Edit group"),
        MenuChoice::InviteToServer => tr("Invite to server"),
        MenuChoice::Apps => tr("Apps"),
        MenuChoice::Unfriend => tr("Remove friend"),
        MenuChoice::Ignore => tr("Ignore"),
        MenuChoice::Unignore => tr("Stop ignoring"),
        MenuChoice::Block => tr("Block"),
        MenuChoice::Unblock => tr("Unblock"),
        MenuChoice::Mute => tr("Mute"),
        MenuChoice::Unmute => tr("Unmute"),
        MenuChoice::CopyLink => tr("Copy link"),
        MenuChoice::CopyId => tr("Copy ID"),
        MenuChoice::Mention => tr("Mention"),
        MenuChoice::ServerNickname => tr("Change nickname"),
        MenuChoice::Roles => tr("Roles"),
        MenuChoice::RemoveTimeout => tr("Remove timeout"),
        MenuChoice::Timeout => tr("Time out"),
        MenuChoice::Kick => tr("Kick"),
        MenuChoice::Ban => tr("Ban"),
        MenuChoice::TransferOwnership => tr("Transfer Ownership"),
        MenuChoice::RemoveFromGroup => tr("Remove From Group"),
        MenuChoice::TransferGroupOwnership => tr("Make Group Owner"),
        MenuChoice::LocalMute | MenuChoice::SelfMute => tr("Mute"),
        MenuChoice::StreamMute => tr("Mute Stream"),
        MenuChoice::SoundboardMute => tr("Mute Soundboard"),
        MenuChoice::DisableVideo => tr("Disable Video"),
        MenuChoice::SelfDeafen => tr("Deafen"),
        MenuChoice::MoveTo => tr("Move to"),
        MenuChoice::ServerMute => tr("Server mute"),
        MenuChoice::ServerDeafen => tr("Server deafen"),
        MenuChoice::Disconnect => tr("Disconnect"),
        MenuChoice::ChannelMute => tr("Mute"),
        MenuChoice::ChannelNotifications => tr("Notification settings"),
        MenuChoice::MuteServer => tr("Mute server"),
        MenuChoice::UnmuteServer => tr("Unmute server"),
        MenuChoice::ServerNotifications | MenuChoice::FolderNotifications => {
            tr("Notification settings")
        }
        MenuChoice::ServerPrivacy => tr("Privacy settings"),
        MenuChoice::MuteFolder => tr("Mute folder"),
        MenuChoice::UnmuteFolder => tr("Unmute folder"),
        MenuChoice::ShowAllChannels => tr("Show all channels"),
        MenuChoice::HideMuted => tr("Hide muted channels"),
        MenuChoice::Invite => tr("Invite to channel"),
        MenuChoice::AddFavorite => tr("Add to Favorites"),
        MenuChoice::RemoveFavorite => tr("Remove from Favorites"),
        MenuChoice::PinChannel => tr("Pin channel to top"),
        MenuChoice::UnpinChannel => tr("Unpin channel"),
        MenuChoice::AddToChannelList => tr("Add to channel list"),
        MenuChoice::RemoveFromChannelList => tr("Remove from channel list"),
        MenuChoice::UnfollowCategory => tr("Unfollow channel category"),
        MenuChoice::CreateChannel => tr("Create text channel"),
        MenuChoice::CreateCategory => tr("Create category"),
        MenuChoice::EditChannel => tr("Edit channel"),
        MenuChoice::DuplicateChannel => tr("Duplicate channel"),
        MenuChoice::DeleteChannel => tr("Delete channel"),
        MenuChoice::LeaveServer => tr("Leave server"),
        MenuChoice::JoinThread => tr("Join thread"),
        MenuChoice::LeaveThread => tr("Leave thread"),
        MenuChoice::EditThread => tr("Edit thread"),
        MenuChoice::EditThreadTags => tr("Edit tags"),
        MenuChoice::CloseThread => tr("Close thread"),
        MenuChoice::ReopenThread => tr("Reopen thread"),
        MenuChoice::ExpandThread => tr("Open in full view"),
        MenuChoice::SearchThread => tr("Search"),
        MenuChoice::ThreadPins => tr("Pins"),
        MenuChoice::EditServerProfile => tr("Edit server profile"),
        MenuChoice::ServerSettings => tr("Server settings"),
        MenuChoice::ServerBoost => tr("Server Boost"),
    }
}

/// What a level is called, as Discord's client words it.
pub fn level_name(level: NotifyLevel) -> &'static str {
    match level {
        NotifyLevel::All => tr("All messages"),
        NotifyLevel::Mentions => tr("Only @mentions"),
        NotifyLevel::Nothing => tr("Nothing"),
    }
}

/// A choice with a person's name in its text.
pub fn named(choice: MenuChoice, name: &str) -> Option<String> {
    match choice {
        MenuChoice::Timeout => Some(i18n::fill(tr("Time out {}"), &[&name])),
        MenuChoice::Kick => Some(i18n::fill(tr("Kick {}"), &[&name])),
        MenuChoice::Ban => Some(i18n::fill(tr("Ban {}"), &[&name])),
        _ => None,
    }
}

/// Which group a choice is in, for the lines drawn between them: what it
/// does; how this account stands with someone; notifications; copying and
/// the channel list; roles; moderation; a channel's management; deleting
/// or leaving.
pub fn group_of(choice: MenuChoice) -> u8 {
    use MenuChoice as C;
    match choice {
        C::InviteToServer
        | C::AddFriend
        | C::AcceptFriend
        | C::CancelFriendRequest
        | C::Unfriend
        | C::Ignore
        | C::Unignore
        | C::Block
        | C::Unblock => 1,
        C::Mute
        | C::Unmute
        | C::ChannelMute
        | C::ChannelNotifications
        | C::MuteServer
        | C::UnmuteServer
        | C::ServerNotifications
        | C::ServerPrivacy
        | C::MuteFolder
        | C::UnmuteFolder
        | C::FolderNotifications
        | C::ShowAllChannels
        | C::HideMuted => 2,
        C::CopyLink
        | C::CopyId
        | C::JoinThread
        | C::LeaveThread
        | C::Invite
        | C::PinChannel
        | C::UnpinChannel
        | C::AddToChannelList
        | C::RemoveFromChannelList
        | C::UnfollowCategory => 3,
        C::ServerNickname | C::Roles | C::MoveTo => 4,
        C::Apps => 10,
        C::LocalMute
        | C::StreamMute
        | C::SoundboardMute
        | C::DisableVideo
        | C::SelfMute
        | C::SelfDeafen => 8,
        C::ServerMute
        | C::ServerDeafen
        | C::Disconnect
        | C::Timeout
        | C::RemoveTimeout
        | C::Kick
        | C::Ban => 5,
        C::TransferOwnership | C::RemoveFromGroup | C::TransferGroupOwnership => 9,
        C::ServerSettings
        | C::EditServerProfile
        | C::CreateChannel
        | C::CreateCategory
        | C::EditChannel
        | C::DuplicateChannel
        | C::EditGroup => 6,
        C::DeleteChannel | C::LeaveServer | C::LeaveGroup => 7,
        // A group of its own, as in Discord's menus.
        C::AddFavorite | C::RemoveFavorite => 11,
        // Above the rest, as in Discord's server dropdown.
        C::ServerBoost => 12,
        _ => 0,
    }
}

/// A destructive choice, in the danger colours.
pub fn danger(choice: MenuChoice) -> bool {
    matches!(
        choice,
        MenuChoice::Unfriend
            | MenuChoice::Block
            | MenuChoice::Timeout
            | MenuChoice::Kick
            | MenuChoice::Ban
            | MenuChoice::ServerMute
            | MenuChoice::ServerDeafen
            | MenuChoice::Disconnect
            | MenuChoice::DeleteChannel
            | MenuChoice::LeaveServer
            | MenuChoice::LeaveGroup
            | MenuChoice::TransferOwnership
            | MenuChoice::RemoveFromGroup
            | MenuChoice::TransferGroupOwnership
            | MenuChoice::RemoveFavorite
    )
}

/// Where a choice goes in Discord's member menu: Profile, Mention, Message,
/// Start call and Add note; then Invite to server and how this account
/// stands with them; then the server's nickname and roles; then what the
/// call and moderation offer; Copy ID last. What a DM adds as a
/// conversation comes before them all.
pub fn discord_rank(choice: MenuChoice) -> u8 {
    use MenuChoice as C;
    match choice {
        C::MarkRead | C::JoinVoice | C::OpenChat => 0,
        C::Profile => 1,
        C::Mention => 2,
        C::Message => 3,
        C::Call => 4,
        C::AddNote => 5,
        C::AddNickname | C::EditNickname => 6,
        C::EditServerProfile => 7,
        C::RemoveFromGroup => 8,
        C::TransferGroupOwnership => 9,
        C::Apps => 10,
        C::InviteToServer => 11,
        C::AddFriend | C::AcceptFriend | C::CancelFriendRequest | C::Unfriend => 12,
        C::Ignore | C::Unignore => 13,
        C::Block | C::Unblock => 14,
        C::ServerNickname => 20,
        C::Roles => 21,
        C::CopyId => 100,
        C::CopyLink => 99,
        _ => 50,
    }
}
