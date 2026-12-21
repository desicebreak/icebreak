//! The line for a change, as Discord's templates for it.

use super::*;

impl Render<'_> {
    /// The line for a change, as Discord's templates for its target word
    /// it; none for a change they don't show.
    pub fn template(
        &self,
        target: Target,
        key: &str,
        change: &AuditChange,
        old: Option<String>,
        new: Option<String>,
    ) -> Option<Vec<Piece>> {
        let (old_value, new_value) = (&change.old, &change.new);
        let on = truthy(new_value);
        let level = number(new_value);
        let new_text = || new.clone().unwrap_or_default();
        // "Set the name to X".
        let set = |text: &str| Some(vec![t(format!("{text} ")), b(new_text())]);
        // "Changed the name from A to B".
        let from_to = |text: &str| {
            Some(vec![
                t(format!("{text} from ")),
                b(old.clone().unwrap_or_default()),
                t(" to "),
                b(new_text()),
            ])
        };
        // The first when there was no old value, else the second.
        let made = |first: &str, then: &str| {
            if old_value.is_null() {
                set(first)
            } else {
                from_to(then)
            }
        };
        let either = |yes: &str, no: &str| Some(vec![t(if on { yes } else { no })]);
        let bold_first = |word: &str, rest: &str| Some(vec![b(word), t(rest)]);
        let seconds_plural = |zero: &str, one_other: &str| {
            let count = level.unwrap_or(0);
            if count == 0 {
                Some(vec![t(zero)])
            } else {
                Some(vec![
                    t(format!("{one_other} ")),
                    b(plural(count, "# second", "# seconds")),
                ])
            }
        };
        let minutes_plural = |zero: &str, one_other: &str| {
            let count = level.unwrap_or(0);
            if count == 0 {
                Some(vec![t(zero)])
            } else {
                Some(vec![
                    t(format!("{one_other} ")),
                    b(plural(count, "# minute", "# minutes")),
                ])
            }
        };
        let both = !old_value.is_null() && !new_value.is_null();
        let time = |text: &str| {
            let seconds = iso_seconds(new_value)?;
            Some(vec![t(format!("{text} ")), Piece::Time(seconds)])
        };
        let names = |list: &Value, role: bool| -> String {
            let names: Vec<String> = list
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|id| {
                    let id = id.as_str()?;
                    Some(
                        if role {
                            self.known.role(id)
                        } else {
                            self.known.channel(id)
                        }
                        .unwrap_or_else(|| id.to_owned()),
                    )
                })
                .collect();
            if names.is_empty() {
                "None".to_owned()
            } else {
                names.join(", ")
            }
        };
        let quoted = |list: &Value| -> String {
            list.as_array()
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(|word| format!("'{word}'"))
                .collect::<Vec<_>>()
                .join(", ")
        };
        match (target, key) {
            (Target::Guild, _) => match key {
                "name" => set("Set the server name to"),
                "description" if new.is_none() => bold_first("Cleared", " the server description"),
                "description" => set("Set the server description to"),
                "icon_hash" => Some(vec![t("Set the server icon")]),
                "splash_hash" => Some(vec![t("Set the server invite background")]),
                "discovery_splash_hash" => Some(vec![t("Set the Server Discovery background")]),
                "banner_hash" if new.is_none() => Some(vec![t("Removed the server banner")]),
                "banner_hash" => Some(vec![t("Set the server banner")]),
                "owner_id" => set("Passed ownership to"),
                "region" => set("Set the voice region to"),
                "preferred_locale" => set("Set the preferred locale to"),
                "afk_channel_id" if new.is_none() => bold_first("Cleared", " the inactive channel"),
                "afk_channel_id" => set("Set the inactive channel to"),
                "afk_timeout" => Some(vec![
                    t("Set the inactive timeout to "),
                    b(new_text()),
                    t(" minutes"),
                ]),
                "system_channel_id" if new.is_none() => {
                    bold_first("Disabled", " the welcome notification messages")
                }
                "system_channel_id" => set("Set the welcome notification channel to"),
                "rules_channel_id" if new.is_none() => bold_first("Cleared", " the rules channel"),
                "rules_channel_id" => set("Set the rules channel to"),
                "public_updates_channel_id" if new.is_none() => {
                    bold_first("Cleared", " the Community Server updates channel")
                }
                "public_updates_channel_id" => set("Set the Community Server updates channel to"),
                "mfa_level" => match level? {
                    0 => bold_first("Disabled", " two-factor authentication requirement"),
                    1 => bold_first("Enabled", " two-factor authentication requirement"),
                    _ => None,
                },
                "widget_enabled" if on => bold_first("Enabled", " the widget"),
                "widget_enabled" => bold_first("Disabled", " the widget"),
                "widget_channel_id" if new.is_none() => {
                    bold_first("Removed", " the widget channel")
                }
                "widget_channel_id" => set("Set the widget channel to"),
                "verification_level" => Some(vec![
                    t("Set the server verification level to "),
                    b(*["None", "Low", "Medium", "High", "Very High"]
                        .get(usize::try_from(level?).ok()?)?),
                ]),
                "default_message_notifications" => Some(vec![
                    t("Set the default message notification setting to "),
                    b(*["All Messages", "Only Mentions"].get(usize::try_from(level?).ok()?)?),
                ]),
                "vanity_url_code" if new.is_none() => {
                    bold_first("Removed", " the Custom Invite Link")
                }
                "vanity_url_code" => set("Set the Custom Invite Link to"),
                "explicit_content_filter" => match level? {
                    0 => bold_first("Disabled", " the explicit content filter"),
                    1 => Some(vec![
                        t("Set the explicit content filter to scan messages from "),
                        b("members without a role"),
                    ]),
                    2 => Some(vec![
                        t("Set the explicit content filter to scan messages from "),
                        b("all members"),
                    ]),
                    _ => None,
                },
                "premium_progress_bar_enabled" => Some(vec![
                    t("Turned "),
                    b(if on { "on" } else { "off" }),
                    t(" the Boost progress bar"),
                ]),
                "triggered_rule_name" => set("Detected by rule"),
                _ => None,
            },
            (Target::Channel | Target::Overwrite, _) => match key {
                "name" => made("Set the name to", "Changed the name"),
                "position" => made("In position", "Moved"),
                "topic" if both => set("Changed the topic to"),
                "topic" if new.is_some() => set("Set the topic to"),
                "topic" if old.is_some() => bold_first("Cleared", " the topic"),
                "bitrate" if old_value.is_null() => set("Set the bitrate to"),
                "bitrate" => set("Changed the bitrate to"),
                "rtc_region" if both => from_to("Changed the region override"),
                "rtc_region" if new.is_some() => set("Set the region override to"),
                "rtc_region" if old.is_some() => Some(vec![t("Removed the region override")]),
                "user_limit" if old_value.is_null() => set("Set the user limit to"),
                "user_limit" => set("Changed the user limit to"),
                "rate_limit_per_user" if old_value.is_null() => {
                    seconds_plural("Set slowmode disabled", "Set slowmode to")
                }
                "rate_limit_per_user" => seconds_plural("Disabled slowmode", "Set slowmode to"),
                "nsfw" => either(
                    "Marked the channel as age-restricted",
                    "Unmarked the channel as age-restricted",
                ),
                "type" => made("Set the type to", "Changed the type"),
                "video_quality_mode" => set("Set the video quality mode to"),
                "default_auto_archive_duration" if old_value.is_null() => minutes_plural(
                    "Removed default hide duration",
                    "Set default hide duration to",
                ),
                "default_auto_archive_duration" => minutes_plural(
                    "Removed default hide duration",
                    "Changed default hide duration to",
                ),
                "default_thread_rate_limit_per_user" if both => Some(vec![
                    t("Changed default thread slowmode to "),
                    b(plural(level?, "# second", "# seconds")),
                ]),
                "default_thread_rate_limit_per_user" if new.is_some() => Some(vec![
                    t("Set default thread slowmode to "),
                    b(plural(level?, "# second", "# seconds")),
                ]),
                "default_thread_rate_limit_per_user" if old.is_some() => {
                    Some(vec![t("Disabled default thread slowmode")])
                }
                _ => None,
            },
            (Target::User, _) => match key {
                "nick" if both => from_to("Changed their nickname"),
                "nick" if new.is_some() => set("Set their nickname to"),
                "nick" if old.is_some() => Some(vec![
                    b("Removed"),
                    t(" their nickname of "),
                    b(old.clone()?),
                ]),
                "deaf" => Some(vec![
                    b(if on { "Deafened" } else { "Undeafened" }),
                    t(" them"),
                ]),
                "mute" => Some(vec![b(if on { "Muted" } else { "Unmuted" }), t(" them")]),
                "prune_delete_days" => Some(vec![
                    t("For "),
                    b(plural(level?, "a day", "# days")),
                    t(" of inactivity"),
                ]),
                "communication_disabled_until" if new.is_some() => {
                    time("Set timeout for user until")
                }
                "communication_disabled_until" if old.is_some() => Some(vec![t("Removed timeout")]),
                "bypasses_verification" => either(
                    "manually verified them",
                    "removed their manual verification",
                ),
                "triggered_rule_name" => set("Detected by rule"),
                _ => None,
            },
            (Target::Role, _) => match key {
                "name" => made("With the name", "Changed the name"),
                "description" => made("With the description", "Changed the description"),
                "color" if new.as_deref() == Some("#000000") => Some(vec![t("With no color")]),
                "color" => set("Set the color to"),
                "colors" => {
                    let hex = |key: &str| number(&new_value[key]).map(|rgb| format!("#{rgb:06X}"));
                    if new_value["secondary_color"].is_null() {
                        Some(vec![t("With no gradient")])
                    } else {
                        let colors: Vec<String> =
                            ["primary_color", "secondary_color", "tertiary_color"]
                                .iter()
                                .filter_map(|key| hex(key))
                                .collect();
                        Some(vec![t(format!(
                            "Set the gradient to [{}]",
                            colors.join(", ")
                        ))])
                    }
                }
                "hoist" => either("Hoisted", "Not hoisted"),
                "mentionable" => either("Mentionable", "Not mentionable"),
                "icon_hash" => Some(vec![t("Set the icon")]),
                "unicode_emoji" => Some(vec![t("Set the unicode emoji")]),
                _ => None,
            },
            (Target::Invite, _) => match key {
                "code" => set("With code"),
                "channel_id" => set("For channel"),
                "max_uses" if level == Some(0) => {
                    Some(vec![t("Which has "), b("unlimited"), t(" uses")])
                }
                "max_uses" => Some(vec![t("Which expires after "), b(new_text()), t(" uses")]),
                "max_age" if level == Some(0) => Some(vec![t("Which "), b("never"), t(" expires")]),
                "max_age" => set("Which expires after"),
                "temporary" => Some(vec![t("With temporary "), b(if on { "on" } else { "off" })]),
                "flags" if level == Some(1) => {
                    Some(vec![t("Which is a "), b("guest"), t(" invite")])
                }
                _ => None,
            },
            (Target::Webhook, _) => match key {
                "channel_id" if old_value.is_null() => set("With channel"),
                "channel_id" => set("Changed the channel to"),
                "name" => made("With name", "Changed the name"),
                "avatar_hash" => Some(vec![t("Changed the avatar")]),
                _ => None,
            },
            (Target::Emoji, "name") => made("With the name", "Changed the name"),
            (Target::Sticker, _) => match key {
                "name" => made("With the name", "Changed the name"),
                "tags" => made("With the tags", "Changed the tags"),
                "description" => made("With the description", "Changed the description"),
                _ => None,
            },
            (Target::Integration, _) => match key {
                "enable_emoticons" => either("Enabled emoticons", "Disabled custom emoticons"),
                "expire_behavior" => Some(vec![
                    t("Set the expired sub behavior to "),
                    b(*["Remove Role", "Kick"].get(usize::try_from(level?).ok()?)?),
                ]),
                "expire_grace_period" => Some(vec![
                    t("Set the expire grace period to "),
                    b(plural(level?, "a day", "# days")),
                ]),
                _ => None,
            },
            (Target::Stage, _) => match key {
                "topic" if old_value.is_null() => set("Set the topic to"),
                "topic" => set("Changed the topic to"),
                "privacy_level" => privacy(level?),
                _ => None,
            },
            (Target::Event, _) => match key {
                "name" => set("With the name"),
                "description" => set("Set the description to"),
                "privacy_level" => privacy(level?),
                "status" => Some(vec![
                    t("Set the status to "),
                    b(*["", "Scheduled", "Active", "Completed", "Canceled"]
                        .get(usize::try_from(level?).ok()?)
                        .filter(|status| !status.is_empty())?),
                ]),
                "entity_type" => match level? {
                    0 => Some(vec![t("Linked to "), b("Nothing")]),
                    1 => Some(vec![t("Linked with a "), b("Stage")]),
                    2 => Some(vec![t("Linked with a "), b("Voice Channel")]),
                    3 => Some(vec![t("Linked "), b("externally")]),
                    _ => None,
                },
                "channel_id" if new.is_none() => Some(vec![t("Removed the channel")]),
                "channel_id" => set("Set the channel to"),
                "location" if new.is_none() => Some(vec![t("Removed the location")]),
                "location" => set("Set the location to"),
                "image_hash" if new.is_none() => Some(vec![t("Removed the cover image")]),
                "image_hash" => Some(vec![t("Set the cover image")]),
                _ => None,
            },
            (Target::EventException, _) => match key {
                "scheduled_start_time" if new.is_none() => Some(vec![t("Reset the start time")]),
                // Discord's client says "start" for the end, too.
                "scheduled_start_time" | "scheduled_end_time" if new.is_some() => {
                    time("Set the start time to")
                }
                "scheduled_end_time" => Some(vec![t("Reset the end time")]),
                "is_canceled"
                    if on && (!old_value.is_null() || new_value == &Value::Bool(true)) =>
                {
                    Some(vec![t("Canceled this event")])
                }
                "is_canceled" if truthy(old_value) && !on => Some(vec![t("Restored this event")]),
                _ => None,
            },
            (Target::Thread, _) => match key {
                "name" => made("Set the name to", "Changed the name"),
                "archived" => either("Closed the thread", "Reopened the thread"),
                "locked" => either(
                    "Locked the thread, restricting it to only be opened by moderators",
                    "Unlocked the thread, allowing it to be opened by non-moderators",
                ),
                "invitable" => either(
                    "Allowed non-moderators to add members to the thread",
                    "Disallowed non-moderators from adding members to the thread",
                ),
                "auto_archive_duration" if old_value.is_null() => {
                    minutes_plural("Removed auto hide duration", "Set auto hide duration to")
                }
                "auto_archive_duration" => minutes_plural(
                    "Removed auto hide duration",
                    "Changed auto hide duration to",
                ),
                "rate_limit_per_user" if old_value.is_null() => {
                    seconds_plural("Set slowmode disabled", "Set slowmode to")
                }
                "rate_limit_per_user" => seconds_plural("Disabled slowmode", "Set slowmode to"),
                _ => None,
            },
            (Target::AutoMod, _) => match key {
                "name" => set("Set the name to"),
                "trigger_type" => set("Set the trigger type to"),
                "event_type" => set("Set the event type to"),
                "enabled" => {
                    let enabled = if new_value.is_null() {
                        old_value
                    } else {
                        new_value
                    };
                    Some(vec![t(if enabled == &Value::Bool(true) {
                        "Enabled rule"
                    } else {
                        "Disabled rule"
                    })])
                }
                "exempt_roles" => Some(vec![t("Set exempt roles to "), b(names(new_value, true))]),
                "exempt_channels" => Some(vec![
                    t("Set exempt channels to "),
                    b(names(new_value, false)),
                ]),
                "trigger_metadata" => match new_value["keyword_filter"].as_array() {
                    Some(_) => Some(vec![
                        t("Set trigger metadata "),
                        b(format!(
                            "keywords to {}",
                            quoted(&new_value["keyword_filter"])
                        )),
                    ]),
                    None => Some(vec![t("Set trigger metadata "), b(new_value.to_string())]),
                },
                "$add_keyword_filter" => Some(vec![t("added keywords "), b(quoted(new_value))]),
                "$remove_keyword_filter" => {
                    Some(vec![t("removed keywords "), b(quoted(new_value))])
                }
                "$add_regex_patterns" => {
                    Some(vec![t("added regex patterns "), b(quoted(new_value))])
                }
                "$remove_regex_patterns" => {
                    Some(vec![t("removed regex patterns "), b(quoted(new_value))])
                }
                "$add_allow_list" => {
                    Some(vec![t("added allow list keywords "), b(quoted(new_value))])
                }
                "$remove_allow_list" => Some(vec![
                    t("removed allow list keywords "),
                    b(quoted(new_value)),
                ]),
                _ => None,
            },
            (Target::Soundboard, _) => match key {
                "name" => made("With the name", "Changed the name"),
                "volume" => made("With the volume set to", "Changed the volume"),
                "emoji_name" if both => from_to("Changed the emoji"),
                "emoji_name" if new.is_some() => set("With the emoji"),
                "emoji_name" if old.is_some() => {
                    Some(vec![t("Removed the emoji "), b(old.clone()?)])
                }
                _ => None,
            },
            (Target::VoiceStatus, "status") => set("Set to"),
            (Target::Prompt, _) => match key {
                "title" if old_value.is_null() => Some(vec![t("Set the title to empty")]),
                "title" => from_to("Changed the title"),
                "description" => made("Set the description to", "Changed the description"),
                "options" => Some(vec![t("Changed answers for customization question")]),
                "single_select" => either(
                    "Set the customization question to single select",
                    "Set the customization question to multi select",
                ),
                "required" => either(
                    "Set the customization question to required",
                    "Set the customization question to optional",
                ),
                _ => None,
            },
            (Target::Onboarding, _) => match key {
                "default_channel_ids" => {
                    let count = new_value.as_array().map_or(0, Vec::len) as u64;
                    Some(vec![t(format!(
                        "Set {}",
                        plural(count, "# default channel", "# default channels")
                    ))])
                }
                "enable_default_channels" => either(
                    "Set default channels to enabled",
                    "Set default channels to disabled",
                ),
                "enable_onboarding_prompts" => either(
                    "Set customization questions to enabled",
                    "Set customization questions to disabled",
                ),
                "enabled" => either("Enabled Onboarding", "Disabled Onboarding"),
                "mode" => match level? {
                    1 => Some(vec![t("Set onboarding to Advanced Mode")]),
                    0 => Some(vec![t("Set onboarding to Regular Mode")]),
                    _ => None,
                },
                _ => None,
            },
            (Target::HomeSettings, _) => match key {
                "welcome_message" => Some(vec![t("Changed the welcome message")]),
                "new_member_actions" => Some(vec![t("Changed the new member To Dos")]),
                "resource_channels" => Some(vec![t("Changed resource channels")]),
                _ => None,
            },
            (Target::Verification, _) => match key {
                "verification_enabled" => Some(vec![t(if new_value == &Value::Bool(true) {
                    "Enabled join settings"
                } else {
                    "Disabled join settings"
                })]),
                "manual_approval_enabled" => Some(vec![t(if new_value == &Value::Bool(true) {
                    "Manual verification enabled"
                } else {
                    "Manual verification disabled"
                })]),
                _ => None,
            },
            (Target::Profile, _) => match key {
                "description" => Some(vec![t("Updated server description")]),
                "brand_color_primary" => Some(vec![t("Updated profile banner color")]),
                "custom_banner_hash" => Some(vec![t("Updated profile banner")]),
                "traits" => Some(vec![t("Updated profile traits")]),
                "game_application_ids" => Some(vec![t("Updated profile games played")]),
                "visibility" => Some(vec![t("Updated profile visibility")]),
                "server_tag" if new.is_none() => bold_first("Disabled", " the server tag"),
                "server_tag" => set("Updated server tag to"),
                _ => None,
            },
            _ => None,
        }
    }
}
