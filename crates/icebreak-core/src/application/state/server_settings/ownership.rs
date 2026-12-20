//! Delete Server and Transfer Ownership, as Discord's client offers them to
//! (the behaviour is in the admin area; this file holds the types)

use super::*;
use crate::chat::RoleMember;

/// Something done in Delete Server's or Transfer Ownership's dialogs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum OwnershipInput {
    /// Delete Server, from the sidebar.
    Delete,
    /// Transfer Ownership to a member, by user id, from their menu.
    Transfer(String),
    /// The server's name, or the code Discord emailed, as typed.
    Type(String),
    /// The acknowledgement's box.
    Agree,
    Confirm,
    /// Have Discord email the code again.
    Resend,
    Cancel,
}

/// One of the two dialogs, while it's open.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Ownership {
    Delete(DeleteAsk),
    Transfer(TransferAsk),
}

/// Delete Server's dialog.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DeleteAsk {
    pub name: String,
    /// Without two-factor authentication, the server's name must be typed.
    pub by_name: bool,
    pub typed: String,
    /// What was typed isn't the server's name: "You didn't enter the server
    /// name correctly", until the next try.
    pub wrong: bool,
    pub sending: bool,
    pub error: Option<String>,
}

/// Transfer Ownership's dialog.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TransferAsk {
    /// The new owner.
    pub to: RoleMember,
    /// The box acknowledging they'll own it.
    pub agreed: bool,
    /// A Verified or Partnered server, which Discord's client won't give
    /// away.
    pub verified: bool,
    /// The code Discord emailed, once it has: what's typed, and whether
    /// another is on its way or came.
    pub code: Option<String>,
    pub resending: bool,
    pub resent: bool,
    pub sending: bool,
    pub error: Option<String>,
}

impl TransferAsk {
    /// Whether Transfer Ownership may go.
    pub fn ready(&self) -> bool {
        !self.sending && self.agreed && !self.verified
    }
}
