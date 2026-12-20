//! Messages only this account sees, which an app sent as its answer
//! (the behaviour is in the conversation area; this file holds the types)

/// The message flag of an answer only this account sees.
pub const EPHEMERAL: u64 = 1 << 6;
