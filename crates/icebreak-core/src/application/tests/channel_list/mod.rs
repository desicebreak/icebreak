//! A server's channel list: pinned and followed channels, Browse Channels, and making and changing channels.

use super::*;

#[cfg(feature = "discord")]
mod channel_edits;
#[cfg(feature = "discord")]
mod pins_and_follows;
