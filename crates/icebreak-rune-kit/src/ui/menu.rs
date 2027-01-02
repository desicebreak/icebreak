//! State the window keeps between frames for `view/menu`, `view/menu/notify`.

use icebreak_app_state::MUTE_TIMES;
use icebreak_app_state::MenuChoice;
use icebreak_model::chat::Muting;
use icebreak_model::chat::NotificationChange;
use icebreak_model::chat::Notifications;
use icebreak_model::chat::NotifyLevel;
use icebreak_model::voice::Resolution;
use icebreak_text::clock;
use icebreak_text::i18n;
use icebreak_text::i18n::tr;
use std::borrow::Cow;

/// What a row does when chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    /// A choice of a place's menu.
    Place(MenuChoice),
    /// A choice of someone's menu.
    Person(MenuChoice),
    /// A change to the place's notifications.
    Notify(NotificationChange),
    /// A change to the notifications of the server in the row's `key`.
    NotifyServer(NotificationChange),
    /// A DM muted for a time, its own or the person's.
    MuteDm(Muting),
    /// Every channel of a community server shown, or only those followed.
    ShowAll,
    /// A role (the row's `key`) given or taken.
    Role,
    /// Invite to the server in the row's `key`.
    InviteTo,
    /// Run the app command in the row's `key`.
    App,
    /// Open the server in the row's `key`.
    GoServer,
    ViewServerIcon,
    /// The server's name, to the clipboard.
    CopyServerName,
    /// A profile activity's View All Activity and Manage Privacy.
    AllActivity,
    ActivityPrivacy,
    /// This account's stream: stopped, its source picked again, its sound
    /// shared or not, or its picture's limits changed.
    StopSharing,
    ChangeStream,
    StreamAudio,
    StreamResolution(Resolution),
    StreamFps(u32),
    /// The row to type its frame rate in.
    TypeFps,
    /// Close every open folder on the rail, as Discord's folder menu does.
    CloseFolders,
    /// Fold the menu's category, or every one its server lists.
    FoldCategory,
    FoldCategories,
    /// One of a server's scheduled events, which only shows.
    Event,
    /// A row a plugin adds; the row's `key` names it and what the menu is about.
    #[cfg_attr(
        not(feature = "plugins"),
        allow(dead_code, reason = "a build without plugins adds no row")
    )]
    Plugin,
}

/// A row's tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Check {
    None,
    /// The level in force, among a list of them.
    Current,
    /// A switch, on or off.
    Box(bool),
    /// One of a group of choices, the one in force or not.
    Radio(bool),
}

#[derive(Clone, Debug)]
pub struct Row {
    pub act: Act,
    pub label: Cow<'static, str>,
    pub danger: bool,
    /// A line above it.
    pub separated: bool,
    /// Shown greyed, not to be chosen.
    pub disabled: bool,
    pub subtitle: Option<String>,
    pub check: Check,
    /// What the row is about, for the acts that need it.
    pub key: String,
    /// The submenu it opens beside it; empty for none.
    pub submenu: Vec<Row>,
    /// What a click on the row itself does instead of opening its submenu,
    /// as a mute row mutes until it's turned back on.
    pub click: Option<Act>,
    /// One of the kit's icons drawn before the label, as a plugin's row asks.
    pub icon: Option<&'static rune::Icon>,
}

impl Row {
    pub fn plain(act: Act, label: impl Into<Cow<'static, str>>) -> Self {
        Self {
            act,
            label: label.into(),
            danger: false,
            separated: false,
            disabled: false,
            subtitle: None,
            check: Check::None,
            key: String::new(),
            submenu: Vec::new(),
            click: None,
            icon: None,
        }
    }

    pub fn key(mut self, key: impl Into<String>) -> Self {
        self.key = key.into();
        self
    }
}

/// An open menu.
#[derive(Clone, Debug)]
pub struct Menu {
    /// Where the pointer was, in window points.
    pub at: (f32, f32),
    /// The control it opens above instead, by its key.
    pub above: Option<&'static str>,
    /// The control it drops down from instead, by its key.
    pub under: Option<&'static str>,
    pub rows: Vec<Row>,
    /// The place or person it's about.
    pub place: String,
    /// Where Discord's client says the choice came from.
    pub location: &'static str,
    /// The row whose submenu is open.
    pub sub: Option<usize>,
    /// The submenu the pointer asks for in its place.
    pub pending: crate::submenu::Pending<usize>,
    /// The voice channel or call the person is in, whose choices it has.
    pub voice: Option<String>,
    /// What it draws over its rows, as someone's volumes in a call.
    pub head: Option<fn(&crate::window::Window) -> rune::El>,
}

impl Menu {
    pub fn new(at: (f32, f32), place: &str, rows: Vec<Row>) -> Self {
        Self {
            at,
            above: None,
            under: None,
            rows,
            place: place.to_owned(),
            location: CONTEXT_MENU,
            sub: None,
            pending: Default::default(),
            voice: None,
            head: None,
        }
    }
}

/// A channel's or category's own notification choices, which its menu and
/// the header's bell build alike.
pub struct Notify {
    /// `post` or `thread` for a thread's.
    pub thread: Option<&'static str>,
    pub category: bool,
    /// A channel listed under a category, whose default is the category's.
    pub in_category: bool,
    pub settings: Notifications,
}

impl Notify {
    /// The mute row's text: whole, for a language that puts the kind
    /// elsewhere in it.
    pub fn mute_label(&self) -> &'static str {
        match (self.settings.muted, self.thread, self.category) {
            (false, Some("post"), _) => tr("Mute Post"),
            (false, Some(_), _) => tr("Mute Thread"),
            (false, None, false) => tr("Mute Channel"),
            (false, None, true) => tr("Mute Category"),
            (true, Some("post"), _) => tr("Unmute Post"),
            (true, Some(_), _) => tr("Unmute Thread"),
            (true, None, false) => tr("Unmute Channel"),
            (true, None, true) => tr("Unmute Category"),
        }
    }

    /// Mute for a time, in a submenu (a click on the row itself mutes
    /// until it's turned back on), or while muted, unmute, saying till
    /// when.
    pub fn mute_row(&self) -> Row {
        let mut row = Row {
            subtitle: self
                .settings
                .muted_until
                .map(|until| muted_until(until / 1000)),
            ..Row::plain(
                Act::Notify(NotificationChange::Mute(Muting::Off)),
                self.mute_label(),
            )
        };
        if !self.settings.muted {
            row.submenu = mute_times(Act::Notify);
            row.click = Some(Act::Notify(NotificationChange::Mute(Muting::Always)));
        }
        row
    }

    /// The levels, the one chosen checked; following the category's or the
    /// server's says which that is.
    pub fn levels(&self) -> Vec<Row> {
        [
            None,
            Some(NotifyLevel::All),
            Some(NotifyLevel::Mentions),
            Some(NotifyLevel::Nothing),
        ]
        .into_iter()
        .map(|level| {
            let label = match level {
                None if self.thread.is_some() => tr("Use channel default"),
                None if self.in_category => tr("Use category default"),
                None => tr("Use server default"),
                Some(level) => level_name(level),
            };
            Row {
                subtitle: level
                    .is_none()
                    .then(|| level_name(self.settings.inherited).to_owned()),
                check: if self.settings.level == level {
                    Check::Current
                } else {
                    Check::None
                },
                ..Row::plain(Act::Notify(NotificationChange::Level(level)), label)
            }
        })
        .collect()
    }
}

/// How long a mute lasts, as its submenu offers: each time, as `act` makes
/// it.
pub fn mute_times(act: fn(NotificationChange) -> Act) -> Vec<Row> {
    mute_times_with(|muting| act(NotificationChange::Mute(muting)))
}

/// When a mute ends, as its Unmute row says it.
pub fn muted_until(seconds: u64) -> String {
    i18n::fill(tr("Muted until {}"), &[&until(seconds)])
}

/// When something ends, a Unix time: the time today, or the day too.
pub fn until(seconds: u64) -> String {
    let now = clock::now_ms() / 1000;
    let time = clock::time_on(seconds, false);
    let on = clock::day(seconds);
    if on == clock::day(now) {
        time
    } else {
        format!("{on}, {time}")
    }
}

/// The same for a DM's, which `act` makes from the time alone.
pub fn mute_times_with(act: impl Fn(Muting) -> Act) -> Vec<Row> {
    MUTE_TIMES
        .into_iter()
        .map(|muting| {
            let label: String = match muting {
                Muting::Minutes(15) => tr("For 15 minutes").into(),
                Muting::Minutes(60) => tr("For 1 hour").into(),
                Muting::Minutes(minutes) if minutes % 60 == 0 => {
                    i18n::fill(tr("For {} hours"), &[&(minutes / 60)])
                }
                Muting::Minutes(minutes) => i18n::fill(tr("For {} minutes"), &[&minutes]),
                Muting::Always | Muting::Off => tr("Until I turn it back on").into(),
            };
            Row::plain(act(muting), label)
        })
        .collect()
}

/// What a level is called, as Discord's client words it.
pub fn level_name(level: NotifyLevel) -> &'static str {
    match level {
        NotifyLevel::All => tr("All messages"),
        NotifyLevel::Mentions => tr("Only @mentions"),
        NotifyLevel::Nothing => tr("Nothing"),
    }
}

/// Where Discord's client says a choice in someone's menu came from: a
/// right click.
pub const CONTEXT_MENU: &str = "ContextMenu";
