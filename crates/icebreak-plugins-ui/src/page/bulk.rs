use super::*;

impl Bulk {
    /// Whether every row has an answer.
    pub fn finished(&self) -> bool {
        self.rows.iter().all(|row| {
            matches!(
                row.state,
                BulkState::Installed | BulkState::Skipped(_) | BulkState::Failed(_)
            )
        })
    }

    /// How many installed, were passed over and failed.
    pub fn counts(&self) -> (usize, usize, usize) {
        let count = |wanted: fn(&BulkState) -> bool| {
            self.rows.iter().filter(|row| wanted(&row.state)).count()
        };
        (
            count(|state| matches!(state, BulkState::Installed)),
            count(|state| matches!(state, BulkState::Skipped(_))),
            count(|state| matches!(state, BulkState::Failed(_))),
        )
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BulkRow {
    pub id: String,
    pub name: String,
    pub state: BulkState,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BulkState {
    Waiting,
    Fetching,
    Installing,
    Installed,
    /// Not tried, and why: already installed, or stopped.
    Skipped(String),
    Failed(String),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    Fetching,
    Checking,
    Compiling,
}

impl Step {
    pub fn text(self) -> &'static str {
        match self {
            Step::Fetching => "Fetching the repository...",
            Step::Checking => "Checking the plugin...",
            Step::Compiling => "Compiling the plugin...",
        }
    }
}

/// Why a URL gave no plugin, each said plainly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FetchError {
    /// `http`, `ext::` or another scheme than `https`.
    NotHttps,
    Ssh,
    NoManifest,
    /// The module, at this path, is a Git LFS pointer.
    LfsPointer(String),
    /// The manifest isn't one this Icebreak can use, and why.
    BadManifest(String),
    /// Over the 64 MiB fetch cap.
    TooLarge,
    /// Over the 120 s fetch cap.
    TimedOut,
    /// Git's answer, when the host or the repository can't be reached.
    Unreachable(String),
    /// What the marketplace listed and what its repository holds disagree, in
    /// its own words: the commit or the hash of the module changed under the
    /// pin a maintainer reviewed, so nothing was installed.
    Mismatch(String),
    /// The plugin system itself isn't open, in its own words: a run started
    /// with `--no-plugins`, or one that couldn't start. Nothing was fetched.
    Unavailable(String),
}

impl FetchError {
    pub fn text(&self) -> String {
        match self {
            FetchError::NotHttps => "Only https:// addresses can be installed.".into(),
            FetchError::Ssh => {
                "SSH addresses can't be installed. Use the repository's https:// address.".into()
            }
            FetchError::NoManifest => "That repository has no icebreak-plugin.toml.".into(),
            FetchError::LfsPointer(path) => {
                format!("{path} is a Git LFS pointer; check in the file itself.")
            }
            FetchError::BadManifest(why) => {
                format!("Its icebreak-plugin.toml can't be used: {why}.")
            }
            FetchError::TooLarge => "That repository is over 64 MiB.".into(),
            FetchError::TimedOut => "Fetching that repository took over 2 minutes.".into(),
            FetchError::Unreachable(why) => format!("Couldn't fetch that repository: {why}."),
            FetchError::Mismatch(why) => why.clone(),
            FetchError::Unavailable(why) => why.clone(),
        }
    }
}

/// Settings in Advanced, at the page's foot.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Advanced {
    /// The sum of live instances' caps above which the least recently used
    /// idle one is evicted, in MiB.
    pub memory_budget: u32,
    /// Minutes without calls before an instance is evicted.
    pub idle_minutes: u32,
    /// The helper can't apply the OS sandbox here, and runs under
    /// QuickJS's alone.
    pub sandbox_unavailable: bool,
    /// What the helper reported of its sandbox, written out as lines, for the
    /// Sandbox check. Empty while no helper has started this session.
    pub sandbox_report: String,
    /// The switch that lets any plugin use a powerful capability, off until
    /// the person turns it on.
    pub powerful: bool,
}

impl Advanced {
    /// Why each part of the OS sandbox that is off is, where the rest of it is
    /// on, from the report's `missing:`. Empty where none of it is.
    pub fn sandbox_partly(&self) -> impl Iterator<Item = &str> {
        let some = self.sandbox_report.lines().any(|line| line == "applied:");
        self.sandbox_report
            .lines()
            .skip_while(|line| *line != "missing:")
            .skip(1)
            .map_while(|line| line.strip_prefix("  "))
            .filter(move |_| some)
    }
}

impl Default for Advanced {
    /// The pair the helper has always run with, from
    /// [`icebreak_plugin_api::limits::Limits::default`]: one number for the
    /// defaults, so the page and the runtime can't drift apart.
    fn default() -> Self {
        let limits = icebreak_plugin_api::limits::Limits::default();
        Self {
            memory_budget: limits.memory_mib,
            idle_minutes: limits.idle_minutes,
            sandbox_unavailable: false,
            sandbox_report: String::new(),
            powerful: false,
        }
    }
}

/// What the page asks of the runtime.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Request {
    /// The page opened: start sampling the helper's memory, and check for
    /// updates if a day has passed.
    Open,
    /// The page closed: stop sampling, and drop the catalog.
    Close,
    /// Fetch the marketplace's catalog, if its `HEAD` moved.
    LoadCatalog,
    /// Takes effect at once.
    SetEnabled {
        plugin: String,
        enabled: bool,
    },
    /// Starts a plugin again: one suspended for running out of memory, or one
    /// the devtools reload. A development folder's is read from its folder
    /// again; any other is turned off and on, which clears its suspension.
    Restart {
        plugin: String,
    },
    /// Fetch a marketplace entry, and show its review.
    Install {
        plugin: String,
    },
    /// Fetch a git URL, and show its review.
    Find {
        url: String,
    },
    /// Say yes to what the review shows: the row says it is installing, and
    /// [`Request::Write`] stores it, so the page draws that first.
    Confirm,
    /// Stores what was confirmed.
    Write,
    /// Install these marketplace plugins one after another with no review of
    /// their own: the person read all of them in one. Each is fetched, checked
    /// against its listing, and turned on afterwards when `turn_on`.
    InstallMany {
        plugins: Vec<String>,
        turn_on: bool,
    },
    /// Stops what a bulk install has not started, or dismisses its summary.
    EndBulk,
    /// Whether a marketplace plugin that asks for nothing risky installs
    /// without its review (Advanced). Sent when the page opens and when the
    /// switch moves; a review that shows anything risky is never skipped.
    SkipReview(bool),
    /// Whether a plugin installed from the marketplace or a URL turns on once
    /// it is written (Advanced). Sent when the page opens and when the switch
    /// moves; the review still comes first, and an update never turns on.
    TurnOnInstalled(bool),
    /// Update these installed plugins, as Update all does for every one.
    UpdateMany {
        plugins: Vec<String>,
    },
    /// Close the review, or stop a fetch; nothing is kept.
    Cancel,
    Uninstall {
        plugin: String,
        /// Also remove `data/<id>/`, its storage and settings.
        delete_data: bool,
    },
    /// Takes effect at once.
    Revoke {
        plugin: String,
        permission: Permission,
    },
    /// Update to [`Installed::update`]. One that adds capabilities shows its
    /// review first.
    Update {
        plugin: String,
    },
    /// Update every plugin that has an update, one after another, those that
    /// ask for nothing new. One that asks for more shows its review, and the
    /// rest wait for the person to update them from their rows.
    UpdateAll,
    /// Go back to [`Installed::previous`].
    RollBack {
        plugin: String,
    },
    /// Changes one of its settings, which takes effect at once: the
    /// runtime applies it with [`Form::edit`], stores what changed, and
    /// tells the plugin through `settings.on_change`.
    Setting {
        plugin: String,
        edit: Edit,
    },
    /// The person used a widget a widget setting draws: for the plugin,
    /// as `Input::Widget` is for a slot's.
    SettingWidget {
        plugin: String,
        key: String,
        id: String,
        value: String,
    },
    /// Install a `.js` file the person picked, with the manifest beside it.
    /// It shows up installed and off: enabling it is the person's next choice.
    InstallFile(PathBuf),
    /// Load a plugin from a folder, and reload it when its files change. The
    /// development loop, for writing one; the page offers `InstallFile` instead.
    LoadFolder(PathBuf),
    SetMemoryBudget(u32),
    SetIdleMinutes(u32),
    /// Turns every plugin off and remembers which were on: safe mode's way to
    /// tell whether a problem is a plugin's.
    TurnAllOff,
    /// Restores the set [`Request::TurnAllOff`] remembered: exactly those on,
    /// and the rest off.
    TurnBackOn,
    /// Looks in the folders other clients keep their plugins in, read-only.
    /// Only ever the person's own click.
    LookForClients,
    /// Reads the folder (or file) the person chose, instead of looking.
    ReadClientFolder(PathBuf),
    /// Installs from the marketplace, turns on and sets up the plugins the
    /// person ticked. A plugin asking for a powerful permission is installed
    /// only with `powerful` (the person said they understand).
    Bring {
        items: Vec<BringItem>,
        powerful: bool,
    },
    /// Drops what was read from other clients and the summary: the screen
    /// closed. Nothing of their files is kept.
    ForgetClients,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Permission {
    Capability(String),
    Host(String),
}

/// The plugin runtime, as the page reaches it.
///
/// The runtime implements it. After answering a request it changes the view
/// at once, or later, from its own events; then it calls
/// `plugin_settings::changed` in the Slint adapter, which shows the view
/// again if the page is open.
pub trait Source {
    fn view(&self) -> &View;
    fn request(&mut self, request: Request);
    /// Hands over the view the runtime built, which is how it says what moved
    /// since the last one. The fixture and the page that says plugins can't run
    /// build their own, and ignore this.
    fn set_view(&mut self, _view: View) {}
}

/// The source of a build whose plugin runtime isn't there: the page says so,
/// and asks for nothing.
#[derive(Debug)]
pub struct Unavailable(pub(super) View);

impl Default for Unavailable {
    fn default() -> Self {
        Self(View {
            helper: Helper::Missing,
            ..View::default()
        })
    }
}

impl Source for Unavailable {
    fn view(&self) -> &View {
        &self.0
    }

    fn request(&mut self, _: Request) {}
}

/// What a plugin can do, in the few kinds a row has an icon for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Reach {
    Reads,
    Sends,
    Network,
    Sound,
    Camera,
    Files,
    Other,
}

impl Reach {
    /// The kind a capability is, if it is one of these.
    pub(super) fn of(capability: &str) -> Reach {
        match capability {
            "messages.read" | "messages.search" | "messages.retain" | "drafts.read"
            | "media.read" => Reach::Reads,
            "messages.send"
            | "messages.send.background"
            | "messages.send.agent"
            | "messages.attach"
            | "messages.intercept"
            | "uploads.intercept" => Reach::Sends,
            "network" | "net.any" | "net.socket" | "net.listen" | "images.web" | "oauth.login" => {
                Reach::Network
            }
            "voice.camera" | "voice.screen" => Reach::Camera,
            "audio.play" | "audio.speak" | "microphone" | "voice.control" | "sounds.replace"
            | "voice.soundboard" => Reach::Sound,
            "files.save" | "files.open" | "fs.folder" | "fs.full" => Reach::Files,
            other if other.starts_with("network.local:") => Reach::Network,
            _ => Reach::Other,
        }
    }
}

pub(super) fn named_capability(name: &str) -> Option<Capability> {
    use serde::Deserialize;
    Capability::deserialize(serde::de::value::StrDeserializer::<serde::de::value::Error>::new(name))
        .ok()
}

pub(super) fn powerful(capabilities: &[String]) -> impl Iterator<Item = &String> {
    capabilities
        .iter()
        .filter(|name| named_capability(name).is_some_and(Capability::is_powerful))
}

/// First-use questions like profile changes do not require the powerful tier.
pub fn has_powerful(capabilities: &[String]) -> bool {
    powerful(capabilities).next().is_some()
}

/// A listing has only capability names. The full manifest review can also
/// describe file scope, write access and message limits.
pub fn powerful_lines(capabilities: &[String]) -> Vec<String> {
    powerful(capabilities)
        .map(|name| capability(name).0)
        .collect()
}

pub struct PermissionGroup {
    pub reach: Reach,
    pub lines: Vec<(String, Tone)>,
}

impl PermissionGroup {
    pub fn danger(&self) -> bool {
        self.lines.iter().any(|(_, tone)| *tone == Tone::Danger)
    }
}

/// Keep each sentence and its warning level together across the listing and review.
pub fn permission_groups(capabilities: &[String], hosts: &[String]) -> Vec<PermissionGroup> {
    let mut groups: Vec<PermissionGroup> = Vec::new();
    let mut add = |reach, line| {
        let index = groups
            .binary_search_by_key(&reach, |group| group.reach)
            .unwrap_or_else(|index| {
                groups.insert(
                    index,
                    PermissionGroup {
                        reach,
                        lines: Vec::new(),
                    },
                );
                index
            });
        let lines = &mut groups[index].lines;
        if !lines.contains(&line) {
            lines.push(line);
        }
    };
    for name in capabilities {
        add(Reach::of(name), capability(name));
    }
    for host in hosts {
        add(
            Reach::Network,
            (format!("Connects to {host}"), Tone::Normal),
        );
    }
    groups
}

/// How a line of what a plugin can do is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tone {
    Normal,
    /// Bold: it reaches something people care about.
    Strong,
    Muted,
    Success,
    Warning,
    Danger,
}

/// A line of what a plugin can do, in plain words.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Line {
    pub text: String,
    pub tone: Tone,
    /// What revoking it takes away; `None` for a line that only explains.
    pub permission: Option<Permission>,
}

/// The sentence `messages.send.background` must show, in the danger tone,
/// at install and whenever an update adds it.
pub const BACKGROUND_SEND: &str = "Sends messages automatically, without you doing anything. Automated sending can get your Discord account banned.";
