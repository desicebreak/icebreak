//! The words of the menus' rows, which group each belongs to (the lines
//! drawn between groups), and the colours and order Discord gives them.

use icebreak_app_state::MenuChoice;
use icebreak_rune_kit::icons;
pub use icebreak_rune_kit::ui::menu::level_name;
use icebreak_text::i18n::{self, tr};

/// What a menu row says for a choice.
pub fn label(choice: MenuChoice) -> &'static str {
    match choice {
        MenuChoice::MarkRead => tr("Mark as Read"),
        MenuChoice::JoinVoice => tr("Join Voice"),
        MenuChoice::OpenChat => tr("Open Chat"),
        MenuChoice::Profile => tr("Profile"),
        MenuChoice::Message => tr("Message"),
        MenuChoice::AddFriend => tr("Add Friend"),
        MenuChoice::AcceptFriend => tr("Accept Friend Request"),
        MenuChoice::CancelFriendRequest => tr("Cancel Friend Request"),
        MenuChoice::Pin => tr("Pin"),
        MenuChoice::Unpin => tr("Unpin"),
        MenuChoice::Call => tr("Start Call"),
        MenuChoice::AddNote => tr("Add Note"),
        MenuChoice::AddNickname => tr("Add Friend Nickname"),
        MenuChoice::EditNickname => tr("Change Friend Nickname"),
        MenuChoice::CloseDm => tr("Close DM"),
        MenuChoice::LeaveGroup => tr("Leave Group"),
        MenuChoice::EditGroup => tr("Edit Group"),
        MenuChoice::InviteToServer => tr("Invite to Server"),
        MenuChoice::Apps => tr("Apps"),
        MenuChoice::Unfriend => tr("Remove Friend"),
        MenuChoice::Ignore => tr("Ignore"),
        MenuChoice::Unignore => tr("Stop Ignoring"),
        MenuChoice::Block => tr("Block"),
        MenuChoice::Unblock => tr("Unblock"),
        MenuChoice::Mute => tr("Mute"),
        MenuChoice::Unmute => tr("Unmute"),
        MenuChoice::CopyLink => tr("Copy Link"),
        MenuChoice::CopyId => tr("Copy User ID"),
        MenuChoice::Mention => tr("Mention"),
        MenuChoice::ServerNickname => tr("Change Nickname"),
        MenuChoice::Roles => tr("Roles"),
        MenuChoice::RemoveTimeout => tr("Remove Timeout"),
        MenuChoice::Timeout => tr("Time Out"),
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
        MenuChoice::ServerMute => tr("Server Mute"),
        MenuChoice::ServerDeafen => tr("Server Deafen"),
        MenuChoice::Disconnect => tr("Disconnect"),
        MenuChoice::ChannelMute => tr("Mute"),
        MenuChoice::ChannelNotifications => tr("Notification Settings"),
        MenuChoice::MuteServer => tr("Mute Server"),
        MenuChoice::UnmuteServer => tr("Unmute Server"),
        MenuChoice::ServerNotifications | MenuChoice::FolderNotifications => {
            tr("Notification Settings")
        }
        MenuChoice::ServerPrivacy => tr("Privacy Settings"),
        MenuChoice::FolderSettings => tr("Folder Settings"),
        MenuChoice::MuteFolder => tr("Mute Folder"),
        MenuChoice::UnmuteFolder => tr("Unmute Folder"),
        MenuChoice::ShowAllChannels => tr("Show All Channels"),
        MenuChoice::HideMuted => tr("Hide Muted Channels"),
        MenuChoice::Invite => tr("Invite to Channel"),
        MenuChoice::AddFavorite => tr("Add to Favorites"),
        MenuChoice::RemoveFavorite => tr("Remove from Favorites"),
        MenuChoice::PinChannel => tr("Pin Channel to Top"),
        MenuChoice::UnpinChannel => tr("Unpin Channel"),
        MenuChoice::AddToChannelList => tr("Add to Channel List"),
        MenuChoice::RemoveFromChannelList => tr("Remove from Channel List"),
        MenuChoice::UnfollowCategory => tr("Unfollow Channel Category"),
        MenuChoice::CreateChannel => tr("Create Text Channel"),
        MenuChoice::CreateCategory => tr("Create Category"),
        MenuChoice::EditChannel => tr("Edit Channel"),
        MenuChoice::DuplicateChannel => tr("Duplicate Channel"),
        MenuChoice::DeleteChannel => tr("Delete Channel"),
        MenuChoice::LeaveServer => tr("Leave Server"),
        MenuChoice::JoinThread => tr("Join Thread"),
        MenuChoice::LeaveThread => tr("Leave Thread"),
        MenuChoice::EditThread => tr("Edit Thread"),
        MenuChoice::EditThreadTags => tr("Edit Tags"),
        MenuChoice::CloseThread => tr("Close Thread"),
        MenuChoice::ReopenThread => tr("Reopen Thread"),
        MenuChoice::ExpandThread => tr("Open in Full View"),
        MenuChoice::SearchThread => tr("Search"),
        MenuChoice::ThreadPins => tr("Pins"),
        MenuChoice::EditServerProfile => tr("Edit Server Profile"),
        MenuChoice::ServerSettings => tr("Server Settings"),
        MenuChoice::ServerBoost => tr("Server Boost"),
        MenuChoice::CreateEvent => tr("Create Event"),
        MenuChoice::AppDirectory => tr("App Directory"),
        MenuChoice::ReportServer => tr("Report Server"),
        MenuChoice::CopyServerInfo => tr("Copy Server Info"),
    }
}

/// A choice with a person's name in its text.
pub fn named(choice: MenuChoice, name: &str) -> Option<String> {
    match choice {
        MenuChoice::Timeout => Some(i18n::fill(tr("Time Out {}"), &[&name])),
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
        | C::FolderSettings
        | C::EditServerProfile
        | C::CreateChannel
        | C::CreateCategory
        | C::EditChannel
        | C::DuplicateChannel
        | C::EditGroup => 6,
        C::DeleteChannel | C::LeaveServer | C::LeaveGroup => 7,
        // A group of its own, as in Discord's menus.
        C::AddFavorite | C::RemoveFavorite => 11,
        // Last, under a line.
        C::CopyId => 13,
        // Above the rest, as in Discord's server dropdown.
        C::ServerBoost => 12,
        _ => 0,
    }
}

/// [`group_of`] for the menu a server's name drops down, whose groups are
/// Discord's: its boosts; adding to it and its settings; this account's
/// notifications and privacy; its profile and channel list there; reporting
/// or leaving it; and what there is to copy.
pub fn header_group(choice: MenuChoice) -> u8 {
    use MenuChoice as C;
    match choice {
        C::ServerBoost => 0,
        C::ServerNotifications | C::ServerPrivacy => 2,
        C::EditServerProfile | C::ShowAllChannels | C::HideMuted => 3,
        C::ReportServer | C::LeaveServer => 4,
        C::CopyServerInfo => 5,
        _ => 1,
    }
}

/// The icon of a choice in a server's menus.
pub fn server_icon(choice: MenuChoice) -> Option<&'static rune::Icon> {
    use MenuChoice as C;
    Some(match choice {
        C::MarkRead => &icons::CHECK_DOUBLE,
        C::ServerBoost => &icons::GEM,
        C::Invite => &icons::USER_PLUS,
        C::ServerSettings => &icons::SETTINGS,
        C::CreateChannel => &icons::PLUS,
        C::CreateCategory => &icons::FOLDER_PLUS,
        C::CreateEvent => &icons::CALENDAR_FILLED,
        C::AppDirectory => &icons::APPS,
        C::ServerNotifications | C::UnmuteServer => &icons::BELL,
        C::MuteServer => &icons::BELL_OFF,
        C::ServerPrivacy => &icons::SHIELD,
        C::EditServerProfile => &icons::PENCIL,
        C::ShowAllChannels => &icons::EYE,
        C::HideMuted => &icons::EYE_OFF,
        C::ReportServer => &icons::FLAG,
        C::LeaveServer => &icons::LOG_OUT,
        C::CopyServerInfo => &icons::CIRCLE_INFO_FILLED,
        C::CopyLink => &icons::COPY,
        C::CopyId => &icons::ID,
        _ => return None,
    })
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
        C::LocalMute | C::SelfMute => 10,
        C::SelfDeafen | C::SoundboardMute | C::DisableVideo => 11,
        C::Apps => 12,
        C::InviteToServer => 13,
        C::AddFriend | C::AcceptFriend | C::CancelFriendRequest | C::Unfriend => 14,
        C::Ignore | C::Unignore => 15,
        C::Block | C::Unblock => 16,
        C::MoveTo => 49,
        C::ServerNickname => 20,
        C::Roles => 21,
        C::CopyId => 100,
        C::CopyLink => 99,
        _ => 50,
    }
}
