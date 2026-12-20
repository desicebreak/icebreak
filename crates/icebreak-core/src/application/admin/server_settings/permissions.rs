//! Discord's permissions as a role's Permissions tab lists them: its
//! groups, in its order, with Discord's titles and descriptions. Those
//! Discord shows only in some servers say where; those only behind its
//! experiments, or on servers that sell subscriptions, aren't listed.

use crate::application::state::server_settings::permissions::ROLE_PERMISSIONS;
use crate::i18n::later;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_permission_shows_once_as_discord_counts_them() {
        let all: Vec<u32> = ROLE_PERMISSIONS
            .iter()
            .flat_map(|group| group.permissions.iter().map(|info| info.bit))
            .collect();
        let mut unique = all.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), all.len());
        let plain = ROLE_PERMISSIONS
            .iter()
            .flat_map(|group| group.permissions)
            .filter(|info| !info.community)
            .count();
        assert_eq!((plain, all.len()), (49, 51));
    }
}
