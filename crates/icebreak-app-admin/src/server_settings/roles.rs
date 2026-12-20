//! Roles: a server's roles in their order, and one open in its editor, as
//! Discord's client shows them. The draft is the order and the open
//! role's fields; saving sends the order first, with `PATCH
//! /guilds/{id}/roles`, then the role, with `PATCH
//! /guilds/{id}/roles/{role}`, as Discord's does. Making, copying and
//! deleting a role, and giving it or taking it from members, happen at
//! once, as in Discord.

#[cfg(test)]
use icebreak_app_state::chat::RoleDetail;
#[cfg(test)]
use icebreak_app_state::chat::ServerRoles;
#[cfg(test)]
use icebreak_app_state::chat::ServerSettingsChange;
#[cfg(test)]
use icebreak_app_state::state::server_settings::roles::PermissionLock;
#[cfg(test)]
use icebreak_app_state::state::server_settings::roles::RoleDraft;
#[cfg(test)]
use icebreak_app_state::state::server_settings::roles::RoleLock;
#[cfg(test)]
use icebreak_app_state::state::server_settings::roles::RoleRules;
#[cfg(test)]
use icebreak_app_state::state::server_settings::roles::RoleTab;
#[cfg(test)]
use icebreak_app_state::state::server_settings::roles::RolesPage;

#[cfg(test)]
mod tests {
    use super::*;

    fn role(id: &str, position: i64) -> RoleDetail {
        RoleDetail {
            id: id.into(),
            name: format!("Role {id}"),
            position,
            ..Default::default()
        }
    }

    fn page() -> RolesPage {
        RolesPage::new(ServerRoles {
            roles: vec![role("3", 3), role("2", 2), role("1", 1), role("0", 0)],
            ..Default::default()
        })
    }

    #[test]
    fn a_new_order_sends_the_roles_that_move_then_the_open_role() {
        let mut page = page();
        assert!(page.change().is_none());
        page.move_role("1", 0, |id| id == "3");
        assert_eq!(
            page.order,
            ["3", "1", "2"],
            "nothing goes above a locked role"
        );
        page.open = Some(RoleDraft::new(page.role("2").unwrap(), RoleTab::Display));
        page.open.as_mut().unwrap().permissions = 8;
        let Some(ServerSettingsChange::Roles { positions, role }) = page.change() else {
            panic!("a change");
        };
        assert_eq!(positions, [("1".to_owned(), 2), ("2".to_owned(), 1)]);
        let role = role.unwrap();
        assert_eq!((role.id.as_str(), role.permissions), ("2", 8));
        page.undo();
        assert!(page.change().is_none());
    }

    #[test]
    fn a_change_elsewhere_reaches_what_the_draft_kept() {
        let mut page = page();
        page.open = Some(RoleDraft::new(page.role("2").unwrap(), RoleTab::Display));
        page.open.as_mut().unwrap().name = "Mine".into();
        let mut changed = role("2", 2);
        changed.name = "Theirs".into();
        changed.hoist = true;
        page.follow(changed);
        let draft = page.open.as_ref().unwrap();
        assert_eq!((draft.name.as_str(), draft.hoist), ("Mine", true));
        page.follow(role("4", 4));
        assert_eq!(page.order, ["4", "3", "2", "1"]);
        page.forget("2");
        assert!(page.open.is_none());
        assert_eq!(page.order, ["4", "3", "1"]);
    }

    #[test]
    fn a_copy_is_named_until_no_role_has_its_name() {
        let mut page = page();
        page.original.roles[0].name = "Role 2 copy".into();
        assert_eq!(page.copy_name("Role 2"), "Role 2 copy copy");
    }

    #[test]
    fn locks_follow_this_accounts_highest_role() {
        let rules = RoleRules {
            top: 2,
            roles: vec!["2".into()],
            held: 1 << 28,
            without: vec![("2".into(), 0)],
            ..Default::default()
        };
        assert_eq!(rules.lock("3", 3), Some(RoleLock::Higher));
        assert_eq!(rules.lock("2", 2), Some(RoleLock::Highest));
        assert_eq!(rules.lock("1", 1), None);
        assert_eq!(
            rules.permission_lock("1", 1 << 3, false),
            Some(PermissionLock::NotHeld)
        );
        assert_eq!(
            rules.permission_lock("2", 1 << 28, true),
            Some(PermissionLock::WouldLose)
        );
        assert_eq!(rules.permission_lock("1", 1 << 28, true), None);
        let owner = RoleRules {
            owner: true,
            ..Default::default()
        };
        assert_eq!(owner.lock("3", 3), None);
    }
}
