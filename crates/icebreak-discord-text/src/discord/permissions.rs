//! Discord's permission bits as the model's [`Permissions`]: what a room's
//! or server's `allowed` holds, worked out once as the room is listed.

use icebreak_discord_proto::ready::permission;

use icebreak_model::chat::{Permission, Permissions};

/// The bits of Discord's that give `permission`; [`Permission::Settings`]
/// is any of those that open a server's settings.
pub fn bits(permission: Permission) -> u64 {
    match permission {
        Permission::CreateInvite => permission::CREATE_INSTANT_INVITE,
        Permission::Kick => permission::KICK_MEMBERS,
        Permission::Ban => permission::BAN_MEMBERS,
        Permission::Moderate => permission::MODERATE_MEMBERS,
        Permission::ManageRoles => permission::MANAGE_ROLES,
        Permission::ManageChannels => permission::MANAGE_CHANNELS,
        Permission::ManageServer => permission::MANAGE_GUILD,
        Permission::ChangeNickname => permission::CHANGE_NICKNAME,
        Permission::ManageNicknames => permission::MANAGE_NICKNAMES,
        Permission::ViewChannel => permission::VIEW_CHANNEL,
        Permission::SendMessages => permission::SEND_MESSAGES,
        Permission::ReadHistory => permission::READ_MESSAGE_HISTORY,
        Permission::CreatePublicThreads => permission::CREATE_PUBLIC_THREADS,
        Permission::CreatePrivateThreads => permission::CREATE_PRIVATE_THREADS,
        Permission::ManageMessages => permission::MANAGE_MESSAGES,
        Permission::SendPolls => permission::SEND_POLLS,
        Permission::SendVoiceMessages => permission::SEND_VOICE_MESSAGES,
        Permission::ManageThreads => permission::MANAGE_THREADS,
        Permission::Connect => permission::CONNECT,
        Permission::Settings => permission::SETTINGS,
        Permission::MuteMembers => permission::MUTE_MEMBERS,
        Permission::DeafenMembers => permission::DEAFEN_MEMBERS,
        Permission::MoveMembers => permission::MOVE_MEMBERS,
        Permission::ViewAuditLog => permission::VIEW_AUDIT_LOG,
        Permission::ManageExpressions => permission::MANAGE_GUILD_EXPRESSIONS,
        Permission::CreateExpressions => permission::CREATE_GUILD_EXPRESSIONS,
        Permission::UseExternalEmojis => permission::USE_EXTERNAL_EMOJIS,
        Permission::UseExternalStickers => permission::USE_EXTERNAL_STICKERS,
        Permission::EmbedLinks => permission::EMBED_LINKS,
        Permission::AttachFiles => permission::ATTACH_FILES,
        Permission::CreateEvents => permission::CREATE_EVENTS,
        Permission::Administrator => permission::ADMINISTRATOR,
        Permission::ManageWebhooks => permission::MANAGE_WEBHOOKS,
    }
}

/// The permissions `held`, Discord's bits, gives: each whose bits it has
/// any of.
pub fn allowed(held: u64) -> Permissions {
    if held == permission::ALL {
        return Permissions::all();
    }
    Permissions::all()
        .iter()
        .filter(|permission| held & bits(*permission) != 0)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_permission_comes_from_its_bits() {
        assert_eq!(allowed(0), Permissions::empty());
        assert_eq!(allowed(permission::ALL), Permissions::all());
        assert_eq!(
            allowed(permission::VIEW_CHANNEL | permission::SEND_MESSAGES),
            Permission::ViewChannel | Permission::SendMessages
        );
        // Any of the bits that open a server's settings opens them.
        assert_eq!(
            allowed(permission::VIEW_AUDIT_LOG),
            Permission::ViewAuditLog | Permission::Settings
        );
        for permission in Permissions::all() {
            assert!(
                allowed(bits(permission)).contains(permission),
                "{permission:?}"
            );
        }
    }
}
