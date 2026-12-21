//! Discord's sentence for an entry.

use super::*;

impl Render<'_> {
    /// Discord's sentence for an entry.
    pub fn title(
        &self,
        entry: &AuditEntry,
        actor: String,
        target: String,
        changes: &[AuditChange],
    ) -> Vec<Piece> {
        let options = &entry.options;
        let count = number(&options["count"]).unwrap_or_default();
        let did = |verb: &str| vec![b(actor.clone()), t(format!(" {verb} ")), b(target.clone())];
        let only = |what: &str| vec![b(actor.clone()), t(format!(" {what}"))];
        let new_type = || {
            changes
                .iter()
                .find(|change| change.key == "type")
                .and_then(|change| change.new.as_u64())
        };
        let in_channel = |mut spans: Vec<Piece>| {
            spans.extend([t(" in "), b(self.channel(entry))]);
            spans
        };
        match entry.action {
            1 | 11 => did("made changes to"),
            10 => did(match new_type() {
                Some(13) => "created a stage channel",
                Some(2) => "created a voice channel",
                Some(4) => "created a category",
                Some(15) => "created a forum channel",
                Some(16) => "created a media channel",
                Some(5) => "created an announcement channel",
                _ => "created a text channel",
            }),
            12 => did("removed"),
            13 => did("created channel overrides for"),
            14 => did("updated channel overrides for"),
            15 => did("removed channel overrides for"),
            16 => vec![
                b(actor),
                t(" moved "),
                b(plural(count, "a channel", "# channels")),
            ],
            20 => did("kicked"),
            21 => {
                let removed = number(&options["members_removed"])
                    .filter(|removed| *removed != 0)
                    .unwrap_or(count);
                vec![
                    b(actor),
                    t(" pruned "),
                    b(plural(removed, "a member", "# members")),
                ]
            }
            22 => did("banned"),
            23 => did("removed the ban for"),
            24 => did("updated"),
            25 => did("updated roles for"),
            26 | 27 => self.moved(entry, actor, count),
            28 => {
                let mut spans = did("added");
                spans.push(t(" to the server"));
                spans
            }
            30 => did("created the role"),
            31 => did("updated the role"),
            32 => did("deleted the role"),
            33 => vec![
                b(actor),
                t(" moved "),
                b(plural(count, "a role", "# roles")),
            ],
            40 => did("created an invite"),
            41 => did("updated an invite"),
            42 => did("deleted an invite"),
            50 => did("created the webhook"),
            51 => did("updated the webhook"),
            52 => did("deleted the webhook"),
            60 => did("created the emoji"),
            61 => did("updated the emoji"),
            62 => did("deleted the emoji"),
            72 => in_channel(vec![
                b(actor),
                t(" deleted "),
                b(plural(count, "a message", "# messages")),
                t(" by "),
                b(target),
            ]),
            73 => vec![
                b(actor),
                t(" deleted "),
                b(plural(count, "a message", "# messages")),
                t(" in "),
                b(target),
            ],
            74 => in_channel(did("pinned a message by")),
            75 => in_channel(did("unpinned a message by")),
            80 => did("added an integration for"),
            81 => did("updated the integration for"),
            82 => did("deleted the integration for"),
            83 => vec![
                b(actor),
                t(" started the stage for "),
                b(self.channel(entry)),
            ],
            84 => vec![
                b(actor),
                t(" updated the stage for "),
                b(self.channel(entry)),
            ],
            85 if entry.user.is_none() => vec![
                t("Discord ended the stage for "),
                b(self.channel(entry)),
                t(" due to inactivity."),
            ],
            85 => vec![b(actor), t(" ended the stage for "), b(self.channel(entry))],
            90 => did("created the sticker"),
            91 => did("updated the sticker"),
            92 => did("deleted the sticker"),
            100 => did("scheduled the event"),
            101 => did("updated the scheduled event"),
            102 => did("canceled the scheduled event"),
            110 => did(match new_type() {
                Some(12) => "created a private thread",
                Some(10) => "created an announcement thread",
                _ => "created a thread",
            }),
            111 => did("made changes to the thread"),
            112 => did("deleted the thread"),
            121 => did("updated permissions for"),
            130 => only("uploaded a Soundboard sound"),
            131 => only("updated a Soundboard sound"),
            132 => only("deleted a Soundboard sound"),
            140 => did("created AutoMod rule"),
            141 => did("updated AutoMod rule"),
            142 => did("deleted AutoMod rule"),
            143 => in_channel(vec![t("AutoMod blocked a message sent by "), b(target)]),
            144 if options["auto_moderation_rule_trigger_type"].as_str() == Some("6") => vec![
                t("AutoMod flagged "),
                b(actor),
                t(" for violating content in their user profile"),
            ],
            144 => in_channel(vec![t("AutoMod flagged a message sent by "), b(target)]),
            145 => vec![
                t("AutoMod timed out "),
                b(target),
                t(" for a message posted in "),
                b(self.channel(entry)),
            ],
            146 => vec![
                t("AutoMod quarantined "),
                b(actor),
                t(" for violating content in their user profile"),
            ],
            150 => only("applied for monetization"),
            151 => only("accepted terms for monetization"),
            163 => only("created a new customization question"),
            164 => did("updated the customization question"),
            165 => did("deleted the customization question"),
            166 => only("started onboarding for this server"),
            167 => only("updated onboarding for this server"),
            171 => only(
                match changes
                    .iter()
                    .find(|change| change.key == "entity_type")
                    .and_then(|change| change.new.as_str())
                {
                    Some("message") => "featured a message on Home",
                    Some("forum_post") => "featured a forum post on Home",
                    _ => "featured something on Home",
                },
            ),
            172 => only("removed an item from Home"),
            // Discord's client has no sentence for a blocked harmful link.
            180 => vec![],
            190 => only("created the Server Guide for this server"),
            191 => only("updated the Server Guide for this server"),
            192 => vec![
                b(actor),
                t(" set a Voice Channel Status in "),
                b(self.channel(entry)),
            ],
            193 => vec![
                b(actor),
                t(" removed a Voice Channel Status in "),
                b(self.channel(entry)),
            ],
            200..=202 => {
                let verb = if entry.action == 202 {
                    "reset an event recurrence for"
                } else {
                    "updated an event recurrence for"
                };
                let day = options["event_exception_id"]
                    .as_str()
                    .map(|id| icebreak_text::clock::day(seconds(id)))
                    .unwrap_or_default();
                let mut spans = did(verb);
                spans.extend([t(" at "), b(day)]);
                spans
            }
            210 => only("updated member application settings"),
            211 => only("updated server profile settings"),
            212 => only("updated Pin Messages permission"),
            213 => only("updated Bypass Slowmode permission"),
            _ => only("made changes"),
        }
    }
}
