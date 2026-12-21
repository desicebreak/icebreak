//! What an install shows before it happens: the review of a plugin, and the
//! plugins it needs. Built by [`crate::installing`] and drawn by the Plugins page
//! (`icebreak-plugins-ui`).

/// What a plugin would be, shown before it's installed. Nothing of it has
/// run.
#[derive(Clone, Debug, Default)]
pub struct Review {
    pub id: String,
    pub name: String,
    pub version: String,
    /// Who made it, as the manifest or the marketplace says.
    pub authors: Vec<String>,
    /// What it is, in the manifest's own words and whole: the marketplace's
    /// rows show only a line of it.
    pub description: String,
    /// What the registry says this version changed, for an update's review.
    pub changes: String,
    pub icon: Option<String>,
    pub source: String,
    /// The folder in that repository, empty when the manifest is at its root:
    /// a repository that holds several plugins names one here.
    pub path: String,
    pub commit: String,
    /// It comes from the marketplace, which reviewed it. A URL install is
    /// an *Unreviewed source*.
    pub reviewed: bool,
    pub capabilities: Vec<String>,
    pub network: Vec<String>,
    pub memory_pages: u32,
    pub dependencies: Vec<Dependency>,
    /// Its manifest says `on_failure: "block"`: a message it can't check is
    /// held back rather than sent, which the review says in its own line.
    pub blocks: bool,
    /// The installed version this replaces, when it's an update.
    pub replaces: Option<String>,
    /// What its package carries, such as `Carries 2 pictures and 1 sound,
    /// 412 KiB`, or nothing for a package with no assets.
    pub assets: Option<String>,
    /// Its powerful permissions, a plain sentence each, which the review shows
    /// in red and asks the person to confirm before it installs.
    pub powerful: Vec<String>,
}

/// The capabilities that reach nothing past Icebreak's own window: what a
/// plugin may ask for and still be called one that asks for nothing risky.
const HARMLESS: [&str; 12] = [
    "storage",
    "ui.modify",
    "notifications",
    "clipboard.write",
    "audio.play",
    "window.title",
    "switcher.rank",
    "app.timing",
    "channels.decorate",
    "servers.arrange",
    "keybinds",
    "overlay",
];

impl Review {
    /// Whether it asks for anything risky: a powerful permission, a host to
    /// connect to, or any capability that reads, sends, shares or saves what
    /// is yours (every one that isn't in [`HARMLESS`]).
    pub fn risky(&self) -> bool {
        !self.powerful.is_empty()
            || !self.network.is_empty()
            || self.blocks
            || self
                .capabilities
                .iter()
                .any(|capability| !HARMLESS.contains(&capability.as_str()))
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dependency {
    pub name: String,
    /// The versions it accepts, as `^1.2`.
    pub version: String,
    pub installed: bool,
}
