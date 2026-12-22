//! The message being read aloud.

use icebreak_model::network::Network;

/// What is being read aloud.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Speaking {
    /// Which `Effect::Speak` it is, so that an older one's end is ignored.
    pub id: u64,
    pub item: String,
    /// The network of its account, whose sign-out stops it.
    pub network: Network,
}
