use super::*;

/// What manages a role, from its `tags`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Managed {
    Bot,
    Booster,
    Integration,
}

/// A role object from `GET /guilds/{id}/roles` or a GUILD_ROLE_* event.
pub fn parse_role(role: &Value) -> Option<Role> {
    let id = role["id"].as_str()?.to_owned();
    let tags = &role["tags"];
    let managed = role["managed"].as_bool().unwrap_or_default().then(|| {
        if tags.get("bot_id").is_some() {
            Managed::Bot
        } else if tags.get("premium_subscriber").is_some() {
            Managed::Booster
        } else {
            Managed::Integration
        }
    });
    let colors = &role["colors"];
    let color = |key: &str| colors[key].as_u64().map(|color| color as u32);
    Some(Role {
        name: role["name"].as_str().unwrap_or_default().to_owned(),
        permissions: role["permissions"]
            .as_str()
            .and_then(|bits| bits.parse().ok())
            .unwrap_or_default(),
        position: role["position"].as_i64().unwrap_or_default(),
        color: color("primary_color")
            .or_else(|| role["color"].as_u64().map(|color| color as u32))
            .unwrap_or_default(),
        secondary_color: color("secondary_color"),
        tertiary_color: color("tertiary_color"),
        hoist: role["hoist"].as_bool().unwrap_or_default(),
        mentionable: role["mentionable"].as_bool().unwrap_or_default(),
        managed,
        icon: role["icon"]
            .as_str()
            .map(|hash| ready::role_icon(&id, hash)),
        unicode_emoji: role["unicode_emoji"]
            .as_str()
            .filter(|emoji| !emoji.is_empty())
            .map(str::to_owned),
        id,
    })
}

/// What Roles shows: a server's roles, how many members hold each, and
/// the boost level and features that decide what a role may have.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Roles {
    /// Highest first, @everyone last.
    pub roles: Vec<Role>,
    /// By role id; @everyone isn't counted.
    pub counts: std::collections::HashMap<String, u64>,
    pub premium_tier: u8,
    pub features: Vec<String>,
}

/// Roles from a server's guild object and Discord's member counts.
pub fn parse_roles_page(guild: &Value, counts: &Value) -> Roles {
    let settings = parse_guild(guild);
    Roles {
        roles: parse_roles(&guild["roles"]),
        counts: counts
            .as_object()
            .into_iter()
            .flatten()
            .filter_map(|(role, count)| Some((role.clone(), count.as_u64()?)))
            .collect(),
        premium_tier: settings.premium_tier,
        features: settings.features,
    }
}

/// A server's roles, highest first, @everyone last, as Roles lists them.
pub fn parse_roles(roles: &Value) -> Vec<Role> {
    let mut roles: Vec<Role> = roles
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(parse_role)
        .collect();
    roles.sort_by(|a, b| b.position.cmp(&a.position).then(a.id.cmp(&b.id)));
    roles
}

/// A server webhook, as Integrations shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Webhook {
    pub id: String,
    /// 1 incoming, 2 channel follower, 3 application.
    pub kind: u8,
    pub channel_id: Option<String>,
    pub name: String,
    pub token: Option<String>,
}

/// Parses `GET /guilds/{id}/webhooks` or a single created webhook.
pub fn parse_webhook(value: &Value) -> Option<Webhook> {
    Some(Webhook {
        id: value["id"].as_str()?.to_owned(),
        kind: value["type"].as_u64().unwrap_or(1) as u8,
        channel_id: value["channel_id"].as_str().map(str::to_owned),
        name: value["name"].as_str().unwrap_or("Webhook").to_owned(),
        token: value["token"].as_str().map(str::to_owned),
    })
}

pub fn parse_webhooks(value: &Value) -> Vec<Webhook> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(parse_webhook)
        .collect()
}

/// A server integration (bot or connected service), as Integrations shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Integration {
    pub id: String,
    pub name: String,
    pub kind: String,
    pub enabled: bool,
    pub account_name: Option<String>,
}

pub fn parse_integrations(value: &Value) -> Vec<Integration> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|item| {
            Some(Integration {
                id: item["id"].as_str()?.to_owned(),
                name: item["application"]["name"]
                    .as_str()
                    .or_else(|| item["name"].as_str())
                    .unwrap_or("Integration")
                    .to_owned(),
                kind: item["type"].as_str().unwrap_or("discord").to_owned(),
                enabled: item["enabled"].as_bool().unwrap_or(true),
                account_name: item["account"]["name"].as_str().map(str::to_owned),
            })
        })
        .collect()
}

/// A server template, as Server Template shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GuildTemplate {
    pub code: String,
    pub name: String,
    pub description: String,
    pub usage_count: u64,
    pub creator_name: String,
    pub is_dirty: bool,
}

pub fn parse_template(value: &Value) -> Option<GuildTemplate> {
    let creator = &value["creator"];
    let creator_name = creator["global_name"]
        .as_str()
        .or_else(|| creator["username"].as_str())
        .unwrap_or_default()
        .to_owned();
    Some(GuildTemplate {
        code: value["code"].as_str()?.to_owned(),
        name: value["name"].as_str().unwrap_or_default().to_owned(),
        description: value["description"].as_str().unwrap_or_default().to_owned(),
        usage_count: value["usage_count"].as_u64().unwrap_or(0),
        creator_name,
        is_dirty: value["is_dirty"].as_bool().unwrap_or(false),
    })
}

pub fn parse_templates(value: &Value) -> Vec<GuildTemplate> {
    value
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(parse_template)
        .collect()
}
