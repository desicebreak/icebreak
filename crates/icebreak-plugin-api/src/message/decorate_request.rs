use super::*;

/// it needs to decide whether it does.
///
/// It is the row's own summary and no more: a plugin that wants the whole
/// message reads it with `messages.get`, which is what `messages.read` is for.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecorateRequest {
    pub room: String,
    pub message: String,
    /// Who wrote it, by id: the person id every surface sends (a bare
    /// Discord snowflake), never their name.
    pub author: String,
    /// The name the row shows for them, which two people may share.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub author_name: String,
    /// What it says, before any plugin changed the display: names for its
    /// mentions, `:name:` for its custom emoji, as the row shows it.
    pub body: String,
    /// What it says as Discord holds it: `<@id>`, `<@&role>`, `<#channel>`,
    /// `<:name:id>` and `<a:name:id>`, as `MessageView::body_raw` has it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub body_raw: String,
    /// Whether this account wrote it.
    pub own: bool,
    /// Among its conversation's pinned messages.
    #[serde(default)]
    pub pinned: bool,
    /// The ids of the stickers it carries.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub stickers: Vec<String>,
    /// The row above it in the timeline, by message and by its author's id
    /// (bare), as the timeline Icebreak keeps has them; empty for the first
    /// row kept, or when the row above is a notice (a join, a pin).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub previous_message: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub previous_author: String,
    /// The row starts a group: it shows its author's name and avatar, rather
    /// than following one of the same author's within seven minutes (a reply
    /// and a message with an app's `used` line start one too). What
    /// BetterBlockedUsers folds a run of blocked rows by.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub first_of_group: bool,
}

/// What `ib_member_decorate` is given: someone in the open room's member list,
/// with what decides whether a plugin badges them.
///
/// It is one person's place in the list and no more: a plugin that wants the
/// whole member reads them with `people.get`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DecorateMemberRequest {
    /// The server the list is of; empty for a direct message.
    #[serde(default)]
    pub server: String,
    pub room: String,
    /// The person, by id.
    pub member: String,
    /// Their display name in this room.
    pub name: String,
    /// Whether it is this account.
    pub own: bool,
    /// A Discord application's account.
    pub bot: bool,
    /// The ids of the roles they have here; empty where unknown.
    #[serde(default)]
    pub roles: Vec<String>,
    /// Those roles' names, in the same order.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub role_names: Vec<String>,
    /// Whether they own the server.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub owner: bool,
    /// Their server-wide permission bits, from @everyone and their roles, as
    /// Discord writes them: a decimal string. Empty where unknown.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub permissions: String,
}

/// What a plugin badges a person in the member list with: a few characters and
/// a tone, not a tree. The parent caps and checks it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MemberBadge {
    #[serde(default)]
    pub text: String,
    /// `normal`, `muted`, `accent`, `success`, `warning` or `danger`, as a
    /// widget tree's cells name theirs.
    #[serde(default)]
    pub tone: String,
    /// A colour of its own, `#rrggbb`, in place of the tone's, and its words'.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub colour: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text_colour: Option<String>,
    /// As an author badge's: `solid`, `tint` or `plain` ([`BadgeLook`]).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub look: String,
    /// As an author badge's: one of Icebreak's icons, alone when there are no
    /// words.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub icon: String,
    /// As an author badge's: pictures after the words, each with its own
    /// words on hover (`BadgePicture`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<BadgePicture>,
    /// A word on hover, before whose plugin it is.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub tooltip: String,
    /// More badges of the same plugin after this one, each with its own tone
    /// and tooltip: one icon per platform, as Discord's own indicators are.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub also: Vec<MemberBadge>,
}

/// The helper's report to the parent.
/// The operating system's sandbox around the helper, as it reported it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Sandbox {
    /// The parts that are on, such as `landlock v4` and `seccomp`.
    #[serde(default)]
    pub applied: Vec<String>,
    /// Why a part is off, a sentence each.
    #[serde(default)]
    pub missing: Vec<String>,
}

impl Sandbox {
    /// Whether every part the platform has is on.
    pub fn complete(&self) -> bool {
        !self.applied.is_empty() && self.missing.is_empty()
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "snake_case")]
pub enum FromHelper {
    /// The answer to [`ToHelper::Hello`]: the helper's own version, and how
    /// far the operating system confines it.
    Ready {
        api: u32,
        version: String,
        /// Missing from a helper older than the sandbox, which reads as no
        /// sandbox at all.
        #[serde(default)]
        sandbox: Sandbox,
    },
    /// A guest wants something from the parent, which answers with
    /// [`ToHelper::Return`] for the same `call`. The id lives here rather than
    /// in the frame header, because the helper hands its outbox to the runtime
    /// and only the runtime knows which call it is answering.
    Call {
        plugin: PluginId,
        /// The guest's own number for this call, which it was told to expect
        /// the answer under when `ib_call` answered `pending`.
        call: u64,
        request: HostCall,
    },
    /// The instance is up; `state` is what the last `ib_deactivate` handed on.
    Activated {
        plugin: PluginId,
        state: Option<String>,
        memory_pages: u32,
    },
    /// The instance is gone; `state` is its hand-off for the next activation.
    Deactivated {
        plugin: PluginId,
        state: Option<String>,
    },
    /// A chain's final answer, the plugins that failed on the way, and the
    /// plugin that answered, when one changed or stopped the subject.
    HookDone {
        outcome: HookOutcome,
        failures: Vec<(PluginId, Fault)>,
        /// Which plugin produced `outcome`, for a parent that has to ask what
        /// its manifest allows. Absent for a chain nobody answered into.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        by: Option<PluginId>,
    },
    /// A command's answer.
    CommandDone {
        plugin: PluginId,
        outcome: CommandOutcome,
    },
    /// An export's answer to [`ToHelper::Invoke`]: its bytes, base64, or the
    /// fault that stopped it, which the parent reports to the caller.
    Invoked {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        answer_base64: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        fault: Option<Fault>,
    },
    /// What a plugin drew under a message, as `ib_decorate` answered: a widget
    /// tree, or nothing when it drew none. The parent checks the tree before
    /// anything shows it.
    Decorated {
        plugin: PluginId,
        message: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tree: Option<serde_json::Value>,
        /// Hide the row, and hide its pictures, from view. Display only, and
        /// both need `messages.filter`; the parent drops them otherwise.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        hide: bool,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        hide_media: bool,
        /// Cover its pictures until clicked: `messages.filter` too.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        blur_media: bool,
        /// What that cover says, instead of "SPOILER".
        #[serde(default, skip_serializing_if = "String::is_empty")]
        blur_label: String,
        /// A hidden row leaves a placeholder.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        collapse: bool,
        /// Hide its embeds: `messages.filter` too.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        hide_embeds: bool,
        /// A line under the text, unchecked: the parent checks it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        annotation: Option<serde_json::Value>,
        /// Styles over the text's words, unchecked: the parent checks them.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        marks: Option<serde_json::Value>,
        /// Badges on the author's line, unchecked: the parent checks them.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        author: Option<serde_json::Value>,
        /// Pictures set into the text, unchecked.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pictures: Option<serde_json::Value>,
        /// Tooltips over links and mentions, unchecked.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        tooltips: Option<serde_json::Value>,
        /// Words shown as other words, unchecked.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        replace: Option<serde_json::Value>,
        /// Emoji hidden or swapped, unchecked.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        emoji: Option<serde_json::Value>,
        /// Pictures and words on its reaction chips, unchecked.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        reactions: Option<serde_json::Value>,
        /// Links whose previews are hidden, unchecked.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        hide_links: Option<serde_json::Value>,
        /// Links whose pictures show as stickers, unchecked.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        sticker_links: Option<serde_json::Value>,
    },
    /// How a plugin answered about one person, as `ib_identity` returned it, or
    /// nothing when it said nothing. The parent checks the answer, and keeps it
    /// under the pair it was asked about.
    Identity {
        plugin: PluginId,
        /// The person and the server the parent asked about, echoed back so an
        /// answer that arrives late still files where it belongs.
        person: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        server: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        identity: Option<Identity>,
    },
    /// What a plugin coloured one code block, as `ib_code_block` answered: the
    /// spans, or nothing when it drew none. The parent checks that they spell
    /// the block before anything shows them.
    CodeBlock {
        plugin: PluginId,
        /// The block, by the content hash it was asked about with.
        block: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        spans: Option<Vec<crate::code::Span>>,
    },
    /// What a plugin badges a person in the member list with, as
    /// `ib_member_decorate` answered: unchecked, so the parent checks it.
    MemberDecorated {
        plugin: PluginId,
        member: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        badge: Option<serde_json::Value>,
    },
    /// An event batch finished; nothing to report.
    EventDone { plugin: PluginId },
    /// A plugin's state changed, for the page and the parent's registry.
    Status {
        plugin: PluginId,
        status: PluginStatus,
    },
    /// An instance was discarded, and why.
    Fault { plugin: PluginId, fault: Fault },
    /// A line of a plugin's log.
    Log { plugin: PluginId, record: LogRecord },
    /// The processor time a plugin's code has taken since its helper started,
    /// in microseconds, how many calls into it ran, and what its instances
    /// hold in linear memory now, for the plugin's page. Sent at most once a
    /// second per plugin while it runs, and once more within a second of its
    /// last call or of its instance going; a parent that doesn't show it drops
    /// it.
    Usage {
        plugin: PluginId,
        cpu_micros: u64,
        /// Calls into its code: events, hooks, decorations, answers.
        #[serde(default)]
        calls: u64,
        /// Its linear memory in bytes, where the runtime can tell.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        memory_bytes: Option<u64>,
    },
    /// The helper is exiting, and why.
    Bye { reason: String },
}

/// The guest exports the helper requires, in the order a plugin kit generates them.
///
/// A guest that doesn't export one gets [`FaultKind::BadModule`] at activation,
/// so a plugin kit that forgets `ib_event` fails early and clearly rather than on the
/// first message. `ib_decorate` is not here: drawing beside a row is the
/// interface half of the API, which doesn't exist yet.
pub const EXPORTS: [&str; 5] = [
    "ib_activate",
    "ib_deactivate",
    "ib_event",
    "ib_hook",
    "ib_command",
];

/// The host functions a guest imports.
///
/// `ib_call` is a request with an answer; `ib_post` is fire and forget, so a
/// plugin can log or publish without waiting.
pub const IMPORTS: [&str; 2] = ["ib_call", "ib_post"];

#[cfg(test)]
pub(super) mod replace_tests {
    use super::TextReplace;

    /// Replacements are checked whole and made in order, every time each
    /// appears; nothing found leaves the text as it was.
    #[test]
    fn words_are_shown_as_other_words() {
        let all = TextReplace::check_all(&serde_json::json!([
            { "from": "?utm_source=x", "to": "" },
            { "from": "teh", "to": "the" },
        ]))
        .expect("replacements");
        let all: Vec<&TextReplace> = all.iter().collect();
        assert_eq!(
            TextReplace::apply("teh link https://a.b/?utm_source=x and teh end", &all),
            "the link https://a.b/ and the end"
        );
        assert!(matches!(
            TextReplace::apply("nothing here", &all),
            std::borrow::Cow::Borrowed(_)
        ));
        assert!(TextReplace::check_all(&serde_json::json!([{ "from": "" }])).is_err());
        let many: Vec<serde_json::Value> = (0..33)
            .map(|n| serde_json::json!({ "from": n.to_string() }))
            .collect();
        assert!(TextReplace::check_all(&serde_json::Value::Array(many)).is_err());
    }
}
