//! Settings' Connected Apps: the accounts on other services linked to this
//! one (`GET /users/@me/connections`), and the applications it authorized
//! (`GET /oauth2/tokens`), as Discord's client lists them.

use serde_json::Value;

/// An account on another service linked to this one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Connection {
    /// The account's id on its service.
    pub id: String,
    /// The service, as Discord names it: `spotify`, `steam`.
    pub kind: String,
    /// The account's name on its service.
    pub name: String,
    pub verified: bool,
    /// Whether Discord stopped trusting the link, which then needs linking
    /// again.
    pub revoked: bool,
    /// Whether the account shows on this account's profile
    /// (`visibility` 1).
    pub on_profile: bool,
    /// Whether what it does shows as this account's status
    /// (`show_activity`).
    pub show_activity: bool,
}

impl Connection {
    pub fn parse(value: &Value) -> Option<Self> {
        Some(Self {
            id: value["id"].as_str()?.to_owned(),
            kind: value["type"].as_str()?.to_owned(),
            name: value["name"].as_str().unwrap_or_default().to_owned(),
            verified: value["verified"].as_bool().unwrap_or(false),
            revoked: value["revoked"].as_bool().unwrap_or(false),
            // A number in what Discord sends, a boolean in what its client
            // sends back.
            on_profile: value["visibility"].as_u64() == Some(1)
                || value["visibility"].as_bool() == Some(true),
            show_activity: value["show_activity"].as_bool().unwrap_or(false),
        })
    }

    /// Whether its service can show what the account does as a status,
    /// which Discord's client offers a switch for.
    pub fn has_activity(&self) -> bool {
        matches!(
            self.kind.as_str(),
            "spotify" | "xbox" | "playstation" | "playstation-stg" | "crunchyroll"
        )
    }
}

/// The connections in Discord's answer, contact sync left out as its
/// client leaves it out of this list.
pub fn connections(answer: &Value) -> Vec<Connection> {
    answer
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Connection::parse)
        .filter(|connection| connection.kind != "contacts")
        .collect()
}

/// An application this account authorized.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Authorization {
    /// The authorization's id, which revoking it names.
    pub id: String,
    pub app_id: String,
    pub name: String,
    pub description: String,
    /// The application's icon, at a size the list draws sharp.
    pub icon: Option<String>,
    /// What it may do, as Discord's authorization page words each scope it
    /// knows; the rest by their names.
    pub permissions: Vec<String>,
    /// When it was authorized, in Unix milliseconds, from the id.
    pub authorized_ms: u64,
    pub terms_url: Option<String>,
    pub privacy_url: Option<String>,
}

impl Authorization {
    pub fn parse(value: &Value) -> Option<Self> {
        let id = value["id"].as_str()?.to_owned();
        let app = &value["application"];
        let app_id = app["id"].as_str()?.to_owned();
        let icon = app["icon"].as_str().map(|icon| {
            format!(
                "{}/app-icons/{app_id}/{icon}.png?size=64",
                crate::ready::cdn()
            )
        });
        let permissions = value["scopes"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(|scope| {
                crate::oauth::scope_wants(scope).map_or_else(|| scope.to_owned(), str::to_owned)
            })
            .collect();
        let url = |field: &str| {
            app[field]
                .as_str()
                .filter(|url| url.starts_with("https://"))
                .map(str::to_owned)
        };
        Some(Self {
            authorized_ms: crate::message::snowflake_ms(&id),
            id,
            name: app["name"].as_str().unwrap_or("Unknown app").to_owned(),
            description: app["description"].as_str().unwrap_or_default().to_owned(),
            icon,
            permissions,
            terms_url: url("terms_of_service_url"),
            privacy_url: url("privacy_policy_url"),
            app_id,
        })
    }
}

/// The authorizations in Discord's answer, the latest first, as its client
/// lists them.
pub fn authorizations(answer: &Value) -> Vec<Authorization> {
    let mut list: Vec<Authorization> = answer
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Authorization::parse)
        .collect();
    list.sort_by_key(|item| std::cmp::Reverse(item.authorized_ms));
    list
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn reads_connections_as_discord_sends_them() {
        let answer = json!([
            {"id": "sp1", "type": "spotify", "name": "Matttt", "verified": true,
             "visibility": 0, "show_activity": false, "revoked": false},
            {"id": "st1", "type": "steam", "name": "matt", "verified": true,
             "visibility": 1, "show_activity": true},
            {"id": "c1", "type": "contacts", "name": "Contacts"},
            {"type": "github"}
        ]);
        let list = connections(&answer);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "Matttt");
        assert!(!list[0].on_profile && !list[0].show_activity);
        assert!(list[0].has_activity());
        assert!(list[1].on_profile && list[1].show_activity);
        // Discord's client offers the status switch for these only.
        assert!(!list[1].has_activity());
    }

    #[test]
    fn reads_authorizations_latest_first_with_their_permissions() {
        // 22 November 2026 and a year earlier, as snowflakes.
        let later = ((1_795_305_600_000u64 - 1_420_070_400_000) << 22).to_string();
        let earlier = ((1_763_769_600_000u64 - 1_420_070_400_000) << 22).to_string();
        let answer = json!([
            {"id": earlier, "scopes": ["identify"],
             "application": {"id": "1", "name": "Old", "icon": null, "description": ""}},
            {"id": later, "scopes": ["identify", "guilds", "made.up"],
             "application": {"id": "2", "name": "Bloxlink", "icon": "abc",
                             "description": "Roblox verification",
                             "privacy_policy_url": "https://blox.link/privacy",
                             "terms_of_service_url": "javascript:alert(1)"}},
            {"id": "3"}
        ]);
        let list = authorizations(&answer);
        assert_eq!(list.len(), 2);
        let bloxlink = &list[0];
        assert_eq!(bloxlink.name, "Bloxlink");
        assert_eq!(bloxlink.authorized_ms, 1_795_305_600_000);
        assert!(
            bloxlink
                .icon
                .as_deref()
                .unwrap()
                .ends_with("/app-icons/2/abc.png?size=64")
        );
        assert_eq!(bloxlink.permissions.len(), 3);
        assert_eq!(bloxlink.permissions[2], "made.up");
        assert_eq!(
            bloxlink.privacy_url.as_deref(),
            Some("https://blox.link/privacy")
        );
        assert_eq!(bloxlink.terms_url, None);
        assert_eq!(list[1].icon, None);
    }
}
