//! A Discord server's tag, as Server Tag in its settings shows and saves it.

/// A server's tag, which its members may wear beside their name.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TagProfile {
    /// Empty without one.
    pub tag: String,
    /// Discord's badge type, such as 0 for the sword.
    pub badge: u8,
    /// The badge's colours, as `0xrrggbb`.
    pub primary: u32,
    pub secondary: u32,
    /// The address of the badge's picture, in those colours.
    pub picture: Option<String>,
    /// The server's profile is shown only to its members.
    pub private: bool,
    /// The addresses of the badge packs' pictures, five badges on each.
    pub packs: [String; 4],
}

/// A tag as saving it sends it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TagChange {
    /// A new tag, or `None` to remove it; absent when it stays, as a new one
    /// takes the old off everyone who wears it.
    pub tag: Option<Option<String>>,
    pub badge: u8,
    pub primary: u32,
    pub secondary: u32,
}
