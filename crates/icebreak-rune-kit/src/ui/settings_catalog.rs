//! The table of settings: each one's name, card, one line saying what it
//! does, the longer explanation behind its info button, and words a search
//! finds it by. Search and the cards read the one table, so a setting is found
//! and explained alike.

use icebreak_text::i18n::later;

use crate::ui::settings::{Card, Section};

/// The settings (`Key`) and their table (`CATALOG`), in one order.
macro_rules! catalog {
    ($($key:ident in $card:ident: $label:expr, $hint:expr, $more:expr, $words:expr;)*) => {
        /// A setting: one row of a settings page.
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub enum Key {
            $($key),*
        }

        /// Every setting, in its page's order; `Key as usize` is its place.
        pub const CATALOG: &[Entry] = &[
            $(Entry {
                key: Key::$key,
                card: Card::$card,
                label: $label,
                hint: $hint,
                more: $more,
                words: $words,
            }),*
        ];
    };
}

catalog! {
    // Voice & Video.
    Microphone in Devices: later("Microphone"), "", "", "input device mic";
    MicrophoneVolume in Devices: later("Microphone volume"), later("How loud calls send your microphone."), "", "input gain";
    Speakers in Devices: later("Speakers"), "", "", "output device headphones";
    SpeakerVolume in Devices: later("Speaker volume"), later("How loud calls play."), "", "output";
    MicTest in Devices: later("Mic test"),
        later("Plays your voice back to you, with your noise suppression and volumes."),
        later("Wear headphones, or it echoes."),
        "microphone check playback";
    InputMode in Input: later("Input mode"),
        later("Voice activity sends when you speak. Push to talk sends while you hold a key."),
        "", "ptt";
    InputSensitivity in Input: later("Input sensitivity"),
        later("Drag the handle, or type a level. Icebreak sends your voice when it's louder than that."),
        later("Other sounds are sent when they're 18 dB louder still. The bar is green while you're loud enough, and is your microphone after noise suppression and at its volume, as Icebreak hears it to decide."),
        "voice activity gate threshold level";
    PushToTalkKeybind in Input: later("Push to talk keybind"), later("The keys you hold while you talk."), "", "ptt shortcut";
    PushToTalkDelay in Input: later("Push to talk release delay"),
        later("How long your microphone keeps sending after you let go of the key."),
        later("A short delay keeps the end of a word from being cut off."),
        "ptt";
    UnmuteOnJoin in Input: later("Turn on your microphone when you join a call"),
        later("Off, you join muted and unmute when you're ready."), "", "mute";
    NoiseSuppression in Processing: later("Noise suppression"),
        later("Takes background noise out of your microphone."),
        later("DeepFilterNet also takes out typing and other sudden noise. RNNoise uses less processing. Off sends your microphone as it is, for a quiet room. A call going on switches straight away."),
        "deepfilternet rnnoise krisp background";
    NoiseStrength in Processing: later("Noise suppression strength"),
        later("How much of the noise it takes out."),
        later("Full takes out the most noise, but can cut off giggles and breathy laughs. Medium and Light leave a little of the room's sound in, which can sound more natural, and let a little more noise through."),
        "full medium light";
    LevelVoice in Processing: later("Even out your voice"),
        later("Keeps your voice steady as you lean towards the microphone or away from it."),
        later("Whispers and shouts still come through as they are."),
        "automatic gain control agc leveling";
    RoomEcho in Processing: later("Take out your room's echo"),
        later("For a bare or echoey room that makes your voice sound far away."),
        later("Uses a little more processing, and your voice goes out 10 ms later."),
        "dereverb reverb";
    Camera in Video: later("Camera"), "", "", "webcam video device";
    CameraTest in Video: later("Camera preview"), later("See what your camera shows before a call does."), "", "webcam test video";
    GpuEncoding in Video: later("Encode streams with the GPU"),
        later("Screen sharing uses the graphics card's video encoder."),
        later("It takes almost no processor time and looks better at low bitrates. Off, or without one, Icebreak encodes on the processor."),
        "hardware acceleration nvenc vaapi amf go live screen share";
    HideShareCursor in Video: later("Hide cursor when sharing"),
        later("Keeps your mouse pointer out of shared screens and windows. Applies to your next stream."),
        "", "go live screen share screenshare";
    RawMicrophone in VoiceAdvanced: later("Raw microphone"),
        later("Sends your microphone as it comes, for a mic you already process yourself."),
        if cfg!(windows) {
            later("For a mic you process with Equalizer APO and the like. Turns off echo cancellation, noise suppression, automatic gain, evening out your voice and the voice gate, so voice activity sends all the time. Push to talk still works. Turning it on also lets Windows' effects run, which Equalizer APO needs.")
        } else {
            later("For a mic you process with EasyEffects and the like. Turns off echo cancellation, noise suppression, automatic gain, evening out your voice and the voice gate, so voice activity sends all the time. Push to talk still works.")
        },
        "unprocessed easyeffects equalizer apo";
    StereoMicrophone in VoiceAdvanced: later("Stereo microphone"),
        later("Records both channels of your microphone or audio interface and sends them apart."),
        later("Icebreak's voice processing hears one channel, so stereo goes out raw. Others hear stereo in Discord's desktop app and Icebreak. The browser and phones may play it as mono."),
        "channels audio interface";
    Bitrate in VoiceAdvanced: later("Bitrate"),
        later("How much data your voice takes. Icebreak sends 128 kbps unless changed."),
        later("Discord's own app sends the channel's bitrate, 64 kbps unless the server changes it, and at most 384 kbps on a server with three boosts, which is as far as this goes."),
        "kbps quality opus";
    ConstantBitrate in VoiceAdvanced: later("Constant bitrate"),
        later("Spends the whole bitrate on every moment, quiet ones too, rather than on average."),
        "", "cbr";
    MicrophoneBoost in VoiceAdvanced: later("Microphone boost"),
        later("Raises a quiet microphone before anything else hears it."),
        later("Your microphone's volume still applies after. A boost goes past what the microphone can reach, so loud sounds clip."),
        "gain db quiet";
    WindowsEffects in VoiceAdvanced: if cfg!(target_os = "android") {
            later("Let your phone process your microphone")
        } else {
            later("Let Windows process your microphone")
        },
        if cfg!(target_os = "android") {
            later("Your phone removes echo and noise in place of Icebreak.")
        } else {
            later("Runs the effects Windows and your sound driver add to the microphone.")
        },
        if cfg!(target_os = "android") {
            later("How well it works depends on the phone: some cut off quiet words. Noise suppression has no effect while this is on.")
        } else {
            later("Such as their own noise suppression. Off, Icebreak skips them, as they can muffle your voice on top of Icebreak's. Turn it on if your microphone sounds worse without them, as some laptop microphones can.")
        },
        "audio enhancements driver android noise echo";

    // Sounds.
    SoundSet in Sounds: later("Sound set"), later("The instrument Icebreak's sounds play on."), "", "kalimba piano marimba rhodes";
    SoundVolume in Sounds: later("Event volume"), later("How loud sounds for messages, voice and streams play."), "", "notification sound";
    AdjustEachSound in Sounds: later("Adjust each sound"),
        later("Set how loud each one is, as a share of the event volume. 0% turns a sound off."), "", "mute";
    CustomSounds in Sounds: later("Custom sound set"),
        later("Play sound files of your own. Choose Custom in a sound's menu to pick its file."),
        later("WAV, Ogg, Opus and MP3 files can be up to 1 MiB, with a 4-second limit for events and a 6-second limit for call tones."),
        "upload ringtone";
    SoundboardVolume in Soundboard: later("Soundboard volume"),
        later("How loud soundboard sounds play in calls, yours and everyone else's."),
        later("Discord keeps it for all your devices."), "";
    EntranceSound in Soundboard: later("Entrance sound"),
        later("Plays to everyone in a voice channel or DM call as you join it."),
        later("Not in stage channels. A server's own sound comes before the one for all servers. Choosing one needs Nitro."),
        "join sound";

    // Messages.
    LinkPreviews in MessageDisplay: later("Show link previews"),
        later("Cards for links, videos and bots under messages. Linked pictures still show."), "", "embeds";
    CompactAvatars in MessageDisplay: later("Show user avatars"),
        later("Small avatars before names in the Compact message display."), "", "pictures";
    CollapseLong in MessageDisplay: later("Collapse long messages"),
        later("Long messages and code show their first lines, with Show more to see the rest."), "", "fold";
    ExtraFormatting in MessageDisplay: later("Extra formatting"),
        later("Tables, task lists and colour swatches; colours, language labels and a Copy button on code; diagrams in mermaid blocks; math in math blocks and between $$."),
        later("Discord shows all of it as the text typed. Off shows messages as Discord does."), "syntax highlighting mermaid latex code table checkbox markdown";
    CodeLineNumbers in MessageDisplay: later("Number the lines of code"),
        later("Line numbers beside code blocks of more than three lines. Copy leaves them out."), "", "gutter";
    BoostGems in MessageDisplay: later("Show boost gems"),
        later("A gem by the name of each member boosting their Discord server, in the member list."), "", "";
    ShareTyping in MessageSending: later("Let others see when you're typing"),
        later("Others still show here when they type."), "", "typing indicator";
    ReplyPing in MessageSending: later("Mention people you reply to"),
        later("They get notified of your reply. Switch it for one reply with @ On on the reply bar."), "", "ping";
    StripTracking in MessageSending: later("Remove tracking from links you send"),
        later("The links still go to the same page."),
        later("Takes out tags like utm_source and fbclid, and share ids from YouTube, Spotify and X."),
        "utm privacy";
    PeekChannels in MessageShortcuts: later("Peek at channels"),
        later("Hold Alt over a channel or DM to see its newest messages without opening it."),
        later("Peeking doesn't mark it read."), "preview";
    ReactionDigits in MessageShortcuts: later("Number keys for quick reactions"),
        later("With a message's menu open, 1 to 4 add the four reactions at its top."),
        later("Each is numbered in its corner."), "emoji";
    DmSearchSwitcher in MessageShortcuts: later("Search DMs with the quick switcher"),
        later("The box over the DM list opens the quick switcher instead of filtering the list."),
        later("As Discord's \"Find or start a conversation\" does."), "find conversation";

    // Notifications.
    Notifications in Notifications: if cfg!(desktop) { later("Show desktop notifications") } else { later("Show notifications") },
        later("For new messages while Icebreak isn't in front. Clicking one opens the conversation."), "", "";
    NotificationText in Notifications: later("Show what messages say"),
        later("Off shows only who wrote and where, for a screen others can see."), "", "privacy content";
    BackgroundConnection in Notifications: later("Stay connected in the background"),
        later("For notifications while Icebreak is in the background or your phone is locked."),
        later("Android shows a permanent notification meanwhile."), "battery background service";
    FlashTaskbar in Notifications: later("Flash the taskbar"),
        later("With a notification, until you come back to Icebreak."),
        later("The window's title counts mentions and DMs waiting either way."), "";

    // Language & Time.
    Language in Language: later("Language"), "", "", "locale";
    TimeFormat in DateTime: later("Time format"), later("Auto follows your system's time format."), "", "12-hour 24-hour clock";
    ClockSeconds in DateTime: later("Show seconds"), later("Include seconds in message timestamps."), "", "clock";
    DateFormat in DateTime: later("Date format"), later("The order of the day, month and year."), "", "";

    // Accessibility.
    TextSize in Reading: later("Text size in chat"), later("Adjust the size of the chat font."), "", "font zoom";
    ScrollSpeed in Reading: later("Scroll speed"),
        later("How far the mouse wheel or touchpad moves lists and message fields."), "", "wheel";
    ChatDisplay in Density: later("Chat message display"), later("Change the appearance of chat messages."),
        later("Compact puts each message on one line: the time, the name, then the text. A theme that lays messages out its own way keeps its layout."),
        "compact cozy irc";
    GroupSpacing in Density: later("Space between message groups"),
        later("Adjust the spacing between message groups."), "", "gap padding";
    ReducedMotion in Motion: later("Enable Reduced Motion"),
        later("Reduces animations, hover effects and other moving effects."),
        later("Themes' animations stay still, and animated images stop playing."), "";
    SyncReducedMotion in Motion: later("Sync with computer setting"),
        later("Reduced motion follows whether your desktop turns its animations off."), "", "";
    Vibration in Motion: later("Vibration"), later("What your device vibrates for as you touch it."),
        later("Basic is menus you hold for, reactions and swiped messages. More adds sending, switching pages and call buttons. Your device's own touch feedback setting can still turn all of it off."),
        "haptic haptics buzz touch feedback";
    Animations in Animations: later("Play animations"), later("When GIFs, stickers, emoji and other moving pictures play."), "", "gif autoplay";
    AnimateGifs in Animations: later("Animate GIFs"), "", "", "";
    AnimateStickers in Animations: later("Animate stickers"), "", "", "";
    AnimateEmoji in Animations: later("Animate emoji"), "", "", "";
    AnimateOther in Animations: later("Animate other images"), later("Such as avatars and profile banners."), "", "avatar banner";

    // Appearance.
    Theme in Theme: later("Theme"), "", "", "colours dark light";
    Font in Font: later("Your own font"), "", "", "typeface custom";
    ProtectContrast in Theme: later("Protect contrast"),
        later("Fixes a theme's text where it's hard to read on its ground or its buttons."),
        later("Only text that's too faint changes: on a button it turns white or black, elsewhere it's brought out as little as it takes. The theme's other colours stay."),
        "readable accessibility wcag apca text theme";
    FontSmoothing in Font: later("Font smoothing"),
        later("How letter edges are smoothed. Changes take effect after restarting Icebreak."),
        later("Grayscale smooths letter edges with shades of gray. Subpixel uses the display's color channels for sharper edges. None turns smoothing off."),
        "antialiasing subpixel grayscale";
    ReadableText in Text: later("Readable text"),
        later("Messages, names, channels and what you type use Icebreak's own font in every theme."),
        later("The theme's art, colours and layout stay."), "";
    TextGlow in Text: later("Draw text glow"),
        later("The soft edge a theme puts round text."),
        later("Off, text keeps its shadow and outline and takes less drawing."), "";
    Submenus in Menus: later("Submenus"), later("Whether a row's submenu opens beside the menu or folds down inside it."), "", "";
    SubmenusSlide in Menus: later("Slide submenus open"), later("Off, a menu's lists open and fold at once."), "", "animation";
    DockPeople in Sidebar: later("Show who's in the call under Voice Connected"),
        later("Lists the first eight people in your call at the sidebar's foot."),
        later("So you can see them from anywhere in the app."), "voice users";
    BoostGoal in Sidebar: later("Show boost goal"),
        later("The server's boost progress bar over its channels."), "", "boosts progress";
    PlainFolderIcons in Sidebar: later("Use plain folder icons"),
        later("Replace server previews in closed folders with a single coloured icon."), "", "server list rail";
    ActivityCards in Sidebar: later("Show activity cards"),
        later("What people in the server are playing, above its member list."),
        later("Off, only the Activity heading stays, and its eye shows them again."), "";
    ProfileEffects in People: later("Play profile effects"), later("The animations some people put over their profile cards."), "", "";
    Decorations in People: later("Show avatar decorations"), later("The pictures around people's avatars."), "", "";
    Nameplates in People: later("Show nameplates"),
        later("The pictures behind people's rows in the member list and on your account card."), "", "";
    MovingCosmetics in People: later("Animate decorations and nameplates"),
        later("They play when pointed at, as in Discord. Off, they hold still."), "", "";
    NameStyles in People: later("Show name styles"), later("The fonts and colours people give their display names."), "", "";
    NameColours in People: later("Draw role colour gradients"),
        later("The colours that run across a name with a gradient or holographic role colour."),
        later("Off, the name keeps the role's first colour."), "";
    ServerTags in People: later("Show server tags"), later("The tag and its badge beside people's names."), "", "clan";
    ProfileFrames in People: later("Show profile frames"), later("The frames some people put around their profile cards."), "", "";
    Badges in People: later("Show badges"),
        later("The badges Discord lists on a profile, and the levels its tooltips show."),
        later("Off, neither their pictures nor their levels are asked for."), "";
    ProfileBackgrounds in People: later("Show profile backgrounds"),
        later("The banner picture at the top of a profile card, and its colour."),
        later("Off, the top keeps the card's own colour and no banner is asked for."), "banner";
    CardConnections in People: later("Show connections on profile cards"),
        later("The accounts people link, such as Steam or GitHub, on the card as on the full profile."), "", "";

    // Themes: the applied theme's own settings, then every theme's.
    ThemeContent in ThemeApplied: later("Let the theme style people's profiles and media"),
        later("Off, everyone's pictures, colours and profiles show as they made them."), "", "avatars banners";
    ThemeNotificationSounds in ThemeApplied: later("Notification sounds"),
        later("The theme's sounds for messages, mentions and calls, in place of Icebreak's."),
        later("Your sound volumes and Do Not Disturb still apply."), "theme sound pack";
    ThemeInterfaceSounds in ThemeApplied: later("Interface sounds"),
        later("Clicks, hovers, menus and send. Only while Icebreak is in front, never in Do Not Disturb."), "",
        "theme ui click hover";
    ThemeInterfaceVolume in ThemeApplied: later("Interface sound volume"), later("How loud the theme's interface sounds play."), "", "";
    ThemePerformance in ThemeMotion: later("Performance"),
        later("How much of an installed theme runs: every animation, the light ones, or none."), "",
        "full balanced light fps battery cpu animations";
    ThemeReduceMotion in ThemeMotion: later("Reduce motion"),
        later("Stills themes' animations and effects, and GIFs, emoji and stickers. Accessibility has it too."),
        later("It holds whatever Performance is set to."), "reduced accessibility";
    ThemeTransitions in ThemeMotion: later("Transitions between channels"),
        later("A theme's fade or dissolve when you change channel or server, at Full."),
        later("Off, a channel shows at once."), "animation fade dissolve";

    // Window.
    AppIcon in AppIcon: later("Application icon"), "", "", "logo";
    TrayIcon in AppIcon: later("Use the application icon in the tray"), later("Off, the tray icon has its own choice."), "", "";
    SystemTitleBar in TitleBar: later("Use the system title bar"),
        later("Your desktop draws the window's title bar and buttons. Off, Icebreak draws its own."), "", "decorations";
    DiscordBar in TitleBar: later("Show Discord's bar"),
        later("Back and Forward, where you are, and the Inbox, as Discord's app shows them."),
        later("Off, the Inbox goes to the channel's header."), "";
    SeeThrough in SeeThrough: later("See-through window"),
        later("How much of your desktop shows through the window's background."),
        later("Text, menus and popouts stay solid."), "transparent blur frosted glass acrylic mica";
    CloseToTray in Startup: later("Close to tray"),
        later("Closing the window keeps Icebreak running in the system tray, with any call."),
        later("Quit from the tray icon's menu."), "minimize";
    OpenOnStartup in Startup: later("Automatically open Icebreak when your computer starts up"), "", "", "autostart login";
    StartMinimized in Startup: later("Start Icebreak minimized"), later("Start Icebreak in the background, out of your way."), "", "tray";
    MultipleWindows in Startup: later("Allow multiple windows"),
        later("Starting Icebreak while it runs opens another Icebreak, with its own window and tray icon."),
        later("Off, it brings the open window forward."), "instances";

    // Advanced.
    GpuRendering in Performance: later("Render with the GPU"),
        later("Hardware acceleration. Off, Icebreak draws on the processor, which uses about half the memory."),
        "", "graphics card";
    DeveloperMode in Developer: later("Developer Mode"),
        later("Menus offer Copy ID for servers, channels and people."),
        later("Which helps when you write apps that use the Discord API."), "copy id";
    DiscordLinks in Developer: later("Open Discord links in Icebreak"),
        later("discord:// links from other apps and shortcuts open here instead of Discord."),
        later("Turning it off gives them back to the app that had them."), "protocol handler";
    LogLevel in Developer: later("Log level"), later("How much Icebreak writes to its log."), "", "diagnostics debug";

    // Discord.
    HiddenChannels in DiscordSync: later("Show channels you can't access"),
        later("They appear locked. Server admins hid them on purpose."), "", "";
    SyncReads in DiscordSync: later("Mark messages read on Discord"),
        later("Channels you read in Icebreak show as read in the Discord apps too."), "", "ack";
    ShowIdle in DiscordSync: later("Show me as idle when I'm away"),
        later("After 10 minutes without using Icebreak, as in Discord."),
        later("Either way, your phone gets notifications while you're away."), "afk status";
    HideBlocked in DiscordSync: later("Hide messages from people you blocked"),
        later("Leaves them out entirely, rather than showing a line you can open."), "", "";

    // Game Activity.
    ShareGame in Games: later("Share the game you play"),
        later("Your Discord account keeps this setting, so it's the same in Discord's apps."),
        later("Icebreak looks for games among the programs running, and on Linux takes the Rich Presence games send."),
        "rich presence status playing";

    // About.
    CheckUpdates in Updates: later("Check for updates"), later("Checks for new versions every 6 hours."), "", "upgrade";
    Nightlies in Updates: later("Include nightly builds"), later("Get the newest features before release. Expect some bugs."), "", "beta prerelease";
}

/// A setting as the table has it.
pub struct Entry {
    pub key: Key,
    pub card: Card,
    pub label: &'static str,
    /// One line saying what it does.
    pub hint: &'static str,
    /// The rest, behind the row's info button.
    pub more: &'static str,
    /// Words a search finds it by, besides its own.
    pub words: &'static str,
}

impl Key {
    pub fn entry(self) -> &'static Entry {
        &CATALOG[self as usize]
    }

    pub fn card(self) -> Card {
        self.entry().card
    }

    pub fn section(self) -> Section {
        self.card().section()
    }
}
