//! Engagement: where system messages go and which, how members who set
//! (the behaviour is in the admin area; this file holds the types)

use icebreak_protocol::chat::{GuildSettings, ServerInvite, ServerSettingsChange, ServerWidget};

/// System messages' toggles, each the bit of `system_channel_flags` that
/// turns it off: a welcome message when someone joins, a sticker reply to
/// it, a message when someone boosts, and server setup tips. Bits Icebreak
/// doesn't show stay as they are.
pub const WELCOME: u64 = 1;
pub const WELCOME_STICKER: u64 = 8;
pub const BOOSTED: u64 = 2;
pub const SETUP_TIPS: u64 = 4;

/// How long a member stays idle before moving to the inactive channel, in
/// seconds, as Discord offers it.
pub const AFK_TIMEOUTS: [u32; 5] = [60, 300, 900, 1800, 3600];

/// Discord's features that a server set its Activity Feed on or off with;
/// at most one is there.
const FEED_ON: &str = "ACTIVITY_FEED_ENABLED_BY_USER";
const FEED_OFF: &str = "ACTIVITY_FEED_DISABLED_BY_USER";

/// Whether a server shows its Activity Feed; none when it never chose,
/// which leaves it to Discord.
fn feed(settings: &GuildSettings) -> Option<bool> {
    if settings.has(FEED_OFF) {
        Some(false)
    } else {
        settings.has(FEED_ON).then_some(true)
    }
}

/// The looks Discord draws a widget's image in, as its address names them.
pub const WIDGET_STYLES: [&str; 5] = ["shield", "banner1", "banner2", "banner3", "banner4"];

/// Engagement, with its draft.
#[derive(Clone, Debug)]
pub struct EngagementPage {
    /// What Discord has.
    pub original: GuildSettings,
    pub system_channel: Option<String>,
    pub system_flags: u64,
    pub default_notifications: u8,
    pub afk_channel: Option<String>,
    pub afk_timeout: u32,
    pub activity_feed: Option<bool>,
    /// None when Discord didn't say, and the page leaves it out.
    pub widget: Option<ServerWidget>,
    /// Which of [`WIDGET_STYLES`] the widget's image shows in, which Discord
    /// doesn't keep, and that image's address once Discord has the widget on.
    pub widget_style: usize,
    pub widget_image: Option<String>,
    /// The code of an invite anyone may use for good, when one is known.
    pub invite: Option<String>,
}

impl EngagementPage {
    pub fn new(original: GuildSettings) -> Self {
        let mut page = Self {
            system_channel: original.system_channel.clone(),
            system_flags: original.system_flags,
            default_notifications: original.default_notifications,
            afk_channel: original.afk_channel.clone(),
            afk_timeout: original.afk_timeout,
            activity_feed: feed(&original),
            widget: original.widget.clone(),
            widget_style: 0,
            widget_image: None,
            invite: original.vanity.clone(),
            original,
        };
        page.show_style(0);
        page
    }

    /// The page as Discord then has it, with the image's style and the invite
    /// `was` had.
    pub fn carry(mut self, was: Self) -> Self {
        self.invite = self.invite.or(was.invite);
        self.show_style(was.widget_style);
        self
    }

    /// Shows the widget's image in one of [`WIDGET_STYLES`].
    pub fn show_style(&mut self, style: usize) {
        self.widget_style = style.min(WIDGET_STYLES.len() - 1);
        let on = self.original.widget.as_ref().is_some_and(|w| w.enabled);
        self.widget_image = on.then(|| {
            let style = WIDGET_STYLES[self.widget_style];
            format!("{}.png?style={style}", self.original.widget_address)
        });
    }

    /// Takes the server's invites: of those that never run out and give no
    /// role, the one used most.
    pub fn take_invites(&mut self, invites: Vec<ServerInvite>) {
        if self.original.vanity.is_some() {
            return;
        }
        self.invite = invites
            .into_iter()
            .filter(|invite| {
                invite.expires.is_none() && invite.max_uses == 0 && invite.roles.is_empty()
            })
            .max_by_key(|invite| invite.uses)
            .map(|invite| invite.code);
    }

    /// Whether a system message is sent: its bit is off.
    pub fn sends(&self, bit: u64) -> bool {
        self.system_flags & bit == 0
    }

    pub fn toggle(&mut self, bit: u64) {
        // Discord greys them out without a channel to send to.
        if self.system_channel.is_some() {
            self.system_flags ^= bit;
        }
    }

    /// Turns the Activity Feed off where it shows or may, or on.
    pub fn toggle_feed(&mut self) {
        self.activity_feed = Some(self.activity_feed == Some(false));
    }

    /// Takes what changed elsewhere, unless the draft changed it.
    pub fn follow(&mut self, mut settings: GuildSettings) {
        // A GUILD_UPDATE may leave the widget out.
        if settings.widget.is_none() {
            settings.widget.clone_from(&self.original.widget);
        }
        let old = &self.original;
        if self.system_channel == old.system_channel {
            self.system_channel.clone_from(&settings.system_channel);
        }
        if self.system_flags == old.system_flags {
            self.system_flags = settings.system_flags;
        }
        if self.default_notifications == old.default_notifications {
            self.default_notifications = settings.default_notifications;
        }
        if self.afk_channel == old.afk_channel {
            self.afk_channel.clone_from(&settings.afk_channel);
        }
        if self.afk_timeout == old.afk_timeout {
            self.afk_timeout = settings.afk_timeout;
        }
        if self.activity_feed == feed(old) {
            self.activity_feed = feed(&settings);
        }
        if self.widget == old.widget {
            self.widget.clone_from(&settings.widget);
        }
        self.original = settings;
        self.show_style(self.widget_style);
    }

    /// What saving would change; none when nothing does.
    pub fn change(&self) -> Option<ServerSettingsChange> {
        let old = &self.original;
        let differs =
            |now: &Option<String>, then: &Option<String>| (now != then).then(|| now.clone());
        let system_channel = differs(&self.system_channel, &old.system_channel);
        let system_flags = (self.system_flags != old.system_flags).then_some(self.system_flags);
        let default_notifications = (self.default_notifications != old.default_notifications)
            .then_some(self.default_notifications);
        let afk_channel = differs(&self.afk_channel, &old.afk_channel);
        let afk_timeout = (self.afk_timeout != old.afk_timeout).then_some(self.afk_timeout);
        let features = self
            .activity_feed
            .filter(|_| self.activity_feed != feed(old))
            .map(|on| {
                let kept = old
                    .features
                    .iter()
                    .filter(|known| *known != FEED_ON && *known != FEED_OFF);
                kept.cloned()
                    .chain([(if on { FEED_ON } else { FEED_OFF }).to_owned()])
                    .collect()
            });
        let widget = self.widget.clone().filter(|_| self.widget != old.widget);
        let some = system_channel.is_some()
            || system_flags.is_some()
            || default_notifications.is_some()
            || afk_channel.is_some()
            || afk_timeout.is_some()
            || features.is_some()
            || widget.is_some();
        some.then_some(ServerSettingsChange::Guild {
            system_channel,
            system_flags,
            default_notifications,
            afk_channel,
            afk_timeout,
            banner: None,
            splash: None,
            progress_bar: None,
            verification_level: None,
            explicit_content_filter: None,
            features,
            widget,
        })
    }
}
