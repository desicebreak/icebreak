//! What this account's roles let it do in a server, and what a server
//! says of itself: what its settings' Roles page locks, its owner and
//! rules, and the role table a plugin's badges read.

use std::{collections::HashMap, sync::Arc};

/// What a role's locks are, as Discord's client works them out for this
/// account.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoleLock {
    /// It's this account's highest role.
    Highest,
    /// It's above this account's highest role.
    Higher,
}

/// Why a permission's switch can't change.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PermissionLock {
    /// None of this account's roles have it.
    NotHeld,
    /// Turning it off would take it from this account.
    WouldLose,
}

/// What this account may do on Roles, as of the snapshot.
#[derive(Clone, Debug, Default)]
pub struct RoleRules {
    pub owner: bool,
    /// Its highest role's position.
    pub top: i64,
    /// Its roles, and what they give it.
    pub roles: Vec<String>,
    pub held: u64,
    /// What it would hold without each of its roles, by id.
    pub without: Vec<(String, u64)>,
}

impl RoleRules {
    /// Why this account can't change `role`, at `position`, if it can't.
    pub fn lock(&self, role: &str, position: i64) -> Option<RoleLock> {
        if self.owner || self.top > position {
            return None;
        }
        Some(
            if self.roles.iter().any(|mine| mine == role) && self.top == position {
                RoleLock::Highest
            } else {
                RoleLock::Higher
            },
        )
    }

    /// Why this account can't flip `bit` on `role`, now `on`, if it can't.
    pub fn permission_lock(&self, role: &str, bit: u64, on: bool) -> Option<PermissionLock> {
        if self.owner {
            return None;
        }
        if self.held & bit == 0 {
            return Some(PermissionLock::NotHeld);
        }
        let lose = on
            && self
                .without
                .iter()
                .any(|(mine, held)| mine == role && held & bit == 0);
        lose.then_some(PermissionLock::WouldLose)
    }
}

/// What a server says of itself that its menus and dialogs ask.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ServerInfo {
    pub name: String,
    /// The user id of its owner.
    pub owner: Option<String>,
    /// Its moderators need two-factor authentication.
    pub mfa_required: bool,
    /// The network vouches for it, which a transfer of ownership warns of.
    pub verified: bool,
    /// Its boost level: 0 to 3.
    pub premium_tier: u8,
    /// A Community server, whose channel list can show only those followed.
    pub community: bool,
}

/// A server's roles as a plugin's member badges read them: shared with the
/// network's records, not copied.
#[derive(Clone, Debug, Default)]
pub struct RoleTable {
    /// The user id of the server's owner.
    pub owner: Option<String>,
    /// Each role's name, by its id.
    pub names: Arc<HashMap<String, String>>,
    /// Each role's permission bits, as the network writes them, by its id.
    pub bits: Arc<HashMap<String, u64>>,
    /// The id of the role every member holds, @everyone.
    pub everyone: String,
}
