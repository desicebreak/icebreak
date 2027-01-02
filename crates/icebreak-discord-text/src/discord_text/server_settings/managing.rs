//! Access, AutoMod and Community in a server's settings: Discord's answers
//! read into Icebreak's, and what each save sends.

use icebreak_protocol::chat::{
    AccessChange, AutoModRule, AutoModTrigger, CommunityChange, DiscoveryNeed, JoinWay,
    ServerAccess, ServerCommunity,
};
use serde_json::json;

use super::*;

/// Discord's guild visibility.
const PUBLIC: u64 = 1;
const RESTRICTED: u64 = 2;
const RECRUITING: u64 = 3;
/// Discord's NSFW levels: explicit, as Discord marks a server, and
/// age-restricted, as its owner does.
const EXPLICIT: u64 = 1;
const AGE_RESTRICTED: u64 = 3;
/// What makes Discord create `#rules` or `#moderator-only` in place of a
/// channel's id, as its client sends it for each.
const NEW_CHANNEL: &str = "1";

fn feature(guild: &Value, name: &str) -> bool {
    guild["features"]
        .as_array()
        .is_some_and(|features| features.iter().any(|known| known == name))
}

fn text(value: &Value) -> Option<String> {
    value.as_str().map(str::to_owned)
}

fn texts(value: &Value) -> Vec<String> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(text)
        .collect()
}

fn small(value: &Value) -> u8 {
    value.as_u64().unwrap_or_default() as u8
}

pub(super) async fn access(discord: &Discord, guild: &str) -> anyhow::Result<ServerSettingsPage> {
    let parts = discord.access(guild).await?;
    Ok(ServerSettingsPage::Access(read_access(
        &parts.guild,
        &parts.profile,
        &parts.form,
        parts.discovery.as_ref(),
    )))
}

fn read_access(
    guild: &Value,
    profile: &Value,
    form: &Value,
    discovery: Option<&Value>,
) -> ServerAccess {
    let recruiting = profile["visibility"] == RECRUITING
        || feature(guild, "MEMBER_VERIFICATION_MANUAL_APPROVAL");
    let level = guild["nsfw_level"].as_u64().unwrap_or_default();
    ServerAccess {
        join: if feature(guild, "DISCOVERABLE") {
            JoinWay::Discoverable
        } else if recruiting {
            JoinWay::Apply
        } else {
            JoinWay::Invite
        },
        community: feature(guild, "COMMUNITY"),
        age_restricted: guild["owner_configured_content_level"] == AGE_RESTRICTED
            || matches!(level, EXPLICIT | AGE_RESTRICTED),
        rules_on: feature(guild, "MEMBER_VERIFICATION_GATE_ENABLED"),
        rules: form["form_fields"]
            .as_array()
            .into_iter()
            .flatten()
            .find(|field| field["field_type"] == "TERMS")
            .map(|field| texts(&field["values"]))
            .unwrap_or_default(),
        unmet: discovery.map(unmet),
    }
}

/// What Server Discovery still asks for; none once Discord says the server
/// has enough.
fn unmet(answer: &Value) -> Vec<DiscoveryNeed> {
    if answer["sufficient"] == true {
        return vec![];
    }
    let number = |key: &str| answer[key].as_u64().unwrap_or_default();
    let mut needs: Vec<DiscoveryNeed> = [
        ("size", DiscoveryNeed::Members(number("minimum_size"))),
        ("age", DiscoveryNeed::Age(number("minimum_age"))),
        ("protected", DiscoveryNeed::Mfa),
        ("valid_rules_channel", DiscoveryNeed::RulesChannel),
        ("safe_environment", DiscoveryNeed::SafeEnvironment),
    ]
    .into_iter()
    .filter(|(key, _)| answer[*key] == false)
    .map(|(_, need)| need)
    .collect();
    let words = &answer["nsfw_properties"];
    if ["name", "description", "channels"]
        .iter()
        .any(|part| !words[part].is_null())
    {
        needs.push(DiscoveryNeed::Words);
    }
    if answer["healthy"] == false || needs.is_empty() {
        needs.push(DiscoveryNeed::Activity);
    }
    needs
}

pub(super) async fn save_access(
    discord: &Discord,
    guild: &str,
    change: AccessChange,
) -> anyhow::Result<ServerSettingsPage> {
    let (mut add, mut remove): (&[&str], &[&str]) = (&[], &[]);
    let mut body = json!({});
    if let Some((from, to)) = change.join {
        let visibility = match to {
            JoinWay::Invite => RESTRICTED,
            JoinWay::Apply => RECRUITING,
            JoinWay::Discoverable => PUBLIC,
        } as u8;
        discord
            .stepping_up(|| discord.set_visibility(guild, visibility))
            .await?;
        if to == JoinWay::Discoverable {
            add = &["DISCOVERABLE"];
        } else if from == JoinWay::Discoverable {
            remove = &["DISCOVERABLE"];
        }
    }
    if let Some(on) = change.age_restricted {
        body["owner_configured_content_level"] = if on { AGE_RESTRICTED } else { 0 }.into();
    }
    if !add.is_empty() || !remove.is_empty() || change.age_restricted.is_some() {
        discord
            .stepping_up(|| discord.save_guild_features(guild, body.clone(), add, remove))
            .await?;
    }
    if let Some((on, rules)) = &change.rules {
        discord
            .stepping_up(|| discord.save_rules(guild, *on, rules))
            .await?;
    }
    // What Discord made of it all.
    access(discord, guild).await
}

pub(super) async fn community(
    discord: &Discord,
    guild: &str,
) -> anyhow::Result<ServerSettingsPage> {
    let settings = discord.guild_object(guild).await?;
    Ok(ServerSettingsPage::Community(read_community(&settings)))
}

fn read_community(guild: &Value) -> ServerCommunity {
    ServerCommunity {
        on: feature(guild, "COMMUNITY"),
        rules_channel: text(&guild["rules_channel_id"]),
        updates_channel: text(&guild["public_updates_channel_id"]),
        safety_channel: text(&guild["safety_alerts_channel_id"]),
        locale: text(&guild["preferred_locale"]).unwrap_or_else(|| "en-US".into()),
        description: text(&guild["description"]).unwrap_or_default(),
        verification_level: small(&guild["verification_level"]),
        content_filter: small(&guild["explicit_content_filter"]),
        default_notifications: small(&guild["default_message_notifications"]),
    }
}

/// What a change to Community sends to `PATCH /guilds/{id}`, and the
/// features it adds and removes. A Community server needs a verified email
/// of its members, and everyone's images filtered.
fn community_body(
    change: &CommunityChange,
    now: &ServerCommunity,
) -> (Value, &'static [&'static str], &'static [&'static str]) {
    let mut body = json!({});
    match change {
        CommunityChange::Enable {
            rules_channel,
            updates_channel,
            mentions_only,
        } => {
            body["rules_channel_id"] = rules_channel.as_deref().unwrap_or(NEW_CHANNEL).into();
            body["public_updates_channel_id"] =
                updates_channel.as_deref().unwrap_or(NEW_CHANNEL).into();
            body["verification_level"] = now.verification_level.max(1).into();
            body["explicit_content_filter"] = 2.into();
            if *mentions_only {
                body["default_message_notifications"] = 1.into();
            }
            (body, &["COMMUNITY"], &[])
        }
        // Server Discovery takes only Community servers.
        CommunityChange::Disable => (body, &[], &["COMMUNITY", "DISCOVERABLE"]),
        CommunityChange::Save {
            rules_channel,
            updates_channel,
            safety_channel,
            locale,
            description,
        } => {
            for (key, value) in [
                ("rules_channel_id", rules_channel),
                ("public_updates_channel_id", updates_channel),
                ("preferred_locale", locale),
            ] {
                if let Some(value) = value {
                    body[key] = value.as_str().into();
                }
            }
            if let Some(channel) = safety_channel {
                body["safety_alerts_channel_id"] = channel.as_deref().into();
            }
            if let Some(words) = description {
                body["description"] = (!words.is_empty()).then_some(words.as_str()).into();
            }
            (body, &[], &[])
        }
    }
}

pub(super) async fn save_community(
    discord: &Discord,
    guild: &str,
    change: CommunityChange,
) -> anyhow::Result<ServerSettingsPage> {
    let now = match change {
        CommunityChange::Enable { .. } => read_community(&discord.guild_object(guild).await?),
        _ => ServerCommunity::default(),
    };
    let (body, add, remove) = community_body(&change, &now);
    let settings = discord
        .stepping_up(|| discord.save_guild_features(guild, body.clone(), add, remove))
        .await?;
    Ok(ServerSettingsPage::Community(read_community(&settings)))
}

pub(super) async fn automod(discord: &Discord, guild: &str) -> anyhow::Result<ServerSettingsPage> {
    let rules = discord.automod_rules(guild).await?;
    Ok(ServerSettingsPage::AutoMod(
        rules
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(read_rule)
            .collect(),
    ))
}

fn read_rule(rule: &Value) -> Option<AutoModRule> {
    let about = &rule["trigger_metadata"];
    let mut read = AutoModRule {
        id: text(&rule["id"])?,
        name: text(&rule["name"]).unwrap_or_default(),
        trigger: AutoModTrigger::from_discord(small(&rule["trigger_type"])),
        enabled: rule["enabled"] == true,
        words: texts(&about["keyword_filter"]),
        patterns: texts(&about["regex_patterns"]),
        allowed: texts(&about["allow_list"]),
        presets: about["presets"]
            .as_array()
            .into_iter()
            .flatten()
            .map(small)
            .collect(),
        mention_limit: about["mention_total_limit"].as_u64().unwrap_or_default() as u32,
        mention_raids: about["mention_raid_protection_enabled"] == true,
        exempt_roles: texts(&rule["exempt_roles"]),
        exempt_channels: texts(&rule["exempt_channels"]),
        ..AutoModRule::default()
    };
    for action in rule["actions"].as_array().into_iter().flatten() {
        let about = &action["metadata"];
        match action["type"].as_u64() {
            Some(1) => {
                read.block = true;
                read.block_message = text(&about["custom_message"]).unwrap_or_default();
            }
            Some(2) => read.alert = text(&about["channel_id"]),
            Some(3) => read.timeout = about["duration_seconds"].as_u64().map(|s| s as u32),
            _ => {}
        }
    }
    Some(read)
}

/// A rule as Discord takes it: every field the form has.
fn rule_body(rule: &AutoModRule) -> Value {
    let about = match rule.trigger {
        AutoModTrigger::Words => json!({
            "keyword_filter": rule.words,
            "regex_patterns": rule.patterns,
            "allow_list": rule.allowed,
        }),
        AutoModTrigger::Flagged => json!({
            "presets": rule.presets,
            "allow_list": rule.allowed,
        }),
        AutoModTrigger::Mentions => json!({
            "mention_total_limit": rule.mention_limit,
            "mention_raid_protection_enabled": rule.mention_raids,
        }),
        AutoModTrigger::Spam | AutoModTrigger::Profile | AutoModTrigger::Other(_) => json!({}),
    };
    let mut actions = vec![];
    if rule.block {
        let words = rule.block_message.trim();
        actions.push(json!({
            "type": 1,
            "metadata": if words.is_empty() { json!({}) } else { json!({"custom_message": words}) },
        }));
    }
    if let Some(channel) = &rule.alert {
        actions.push(json!({"type": 2, "metadata": {"channel_id": channel}}));
    }
    if let Some(seconds) = rule.timeout {
        actions.push(json!({"type": 3, "metadata": {"duration_seconds": seconds}}));
    }
    let mut body = json!({
        "name": rule.name.trim(),
        "event_type": 1,
        "trigger_metadata": about,
        "actions": actions,
        "enabled": rule.enabled,
        "exempt_roles": rule.exempt_roles,
        "exempt_channels": rule.exempt_channels,
    });
    // What a rule looks for is set once, as it's made.
    if rule.id.is_empty() {
        body["trigger_type"] = rule.trigger.to_discord().into();
    }
    body
}

pub(super) async fn save_rule(
    discord: &Discord,
    guild: &str,
    rule: &AutoModRule,
) -> anyhow::Result<AutoModRule> {
    let id = (!rule.id.is_empty()).then_some(rule.id.as_str());
    put_rule(discord, guild, id, &rule_body(rule)).await
}

pub(super) async fn enable_rule(
    discord: &Discord,
    guild: &str,
    id: &str,
    on: bool,
) -> anyhow::Result<AutoModRule> {
    put_rule(discord, guild, Some(id), &json!({"enabled": on})).await
}

async fn put_rule(
    discord: &Discord,
    guild: &str,
    id: Option<&str>,
    body: &Value,
) -> anyhow::Result<AutoModRule> {
    let saved = discord
        .stepping_up(|| discord.save_automod_rule(guild, id, body))
        .await?;
    read_rule(&saved).ok_or_else(|| anyhow::anyhow!("Discord returned a rule without an id"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_rule_reads_back_what_it_sends() {
        let rule = AutoModRule {
            name: "No links".into(),
            enabled: true,
            words: vec!["bad*".into(), "two words".into()],
            patterns: vec!["h[ae]llo".into()],
            allowed: vec!["badge".into()],
            block: true,
            block_message: "Mind the rules".into(),
            alert: Some("11".into()),
            timeout: Some(60),
            exempt_roles: vec!["20".into()],
            ..AutoModRule::default()
        };
        let mut sent = rule_body(&rule);
        assert_eq!(sent["trigger_type"], 1);
        assert_eq!(sent["actions"].as_array().unwrap().len(), 3);
        sent["id"] = "5".into();
        let back = read_rule(&sent).unwrap();
        assert_eq!(
            back,
            AutoModRule {
                id: "5".into(),
                ..rule
            }
        );
        // A change doesn't say again what the rule looks for.
        assert!(rule_body(&back).get("trigger_type").is_none());
    }

    #[test]
    fn a_rule_sends_only_its_kinds_fields() {
        let rule = AutoModRule {
            trigger: AutoModTrigger::Mentions,
            mention_limit: 8,
            ..AutoModRule::default()
        };
        assert_eq!(
            rule_body(&rule)["trigger_metadata"],
            json!({"mention_total_limit": 8, "mention_raid_protection_enabled": false})
        );
    }

    #[test]
    fn access_names_how_people_join_and_what_discovery_asks() {
        let guild = json!({"features": ["COMMUNITY"], "nsfw_level": 0});
        let form = json!({"form_fields": [
            {"field_type": "TEXT_INPUT", "label": "Why?"},
            {"field_type": "TERMS", "values": ["Be kind"]},
        ]});
        let needs = json!({"sufficient": false, "size": false, "minimum_size": 1000, "age": true,
            "nsfw_properties": {"name": "Bad"}});
        let read = read_access(&guild, &json!({"visibility": 3}), &form, Some(&needs));
        assert_eq!(read.join, JoinWay::Apply);
        assert!(read.community && !read.age_restricted && !read.rules_on);
        assert_eq!(read.rules, ["Be kind"]);
        assert_eq!(
            read.unmet,
            Some(vec![DiscoveryNeed::Members(1000), DiscoveryNeed::Words])
        );
        let open = json!({"features": ["DISCOVERABLE"], "owner_configured_content_level": 3});
        let read = read_access(&open, &Value::Null, &Value::Null, None);
        assert_eq!(read.join, JoinWay::Discoverable);
        assert!(read.age_restricted && read.unmet.is_none());
    }

    #[test]
    fn enabling_community_raises_what_it_needs_and_keeps_what_is_higher() {
        let change = CommunityChange::Enable {
            rules_channel: None,
            updates_channel: None,
            mentions_only: false,
        };
        let now = ServerCommunity {
            verification_level: 3,
            ..ServerCommunity::default()
        };
        let (body, add, remove) = community_body(&change, &now);
        assert_eq!(
            body,
            json!({"rules_channel_id": "1", "public_updates_channel_id": "1",
                "verification_level": 3, "explicit_content_filter": 2})
        );
        assert_eq!((add, remove), (&["COMMUNITY"][..], &[][..]));
    }
}
