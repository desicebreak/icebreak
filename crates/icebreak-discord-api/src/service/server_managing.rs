//! Access, AutoMod and Community in a server's settings. Discord's answers
//! come back as it sent them; `icebreak-discord-text` reads them.

use super::*;

/// What Access shows, as Discord sent it.
pub struct AccessParts {
    pub guild: Value,
    pub profile: Value,
    pub form: Value,
    /// Asked of a Community server that isn't in Server Discovery.
    pub discovery: Option<Value>,
}

fn has(guild: &Value, feature: &str) -> bool {
    guild["features"]
        .as_array()
        .is_some_and(|features| features.iter().any(|known| known == feature))
}

/// A server's features with `add` and without `remove`, as `features` in
/// `PATCH /guilds/{id}` takes them: the whole list.
fn features(guild: &Value, add: &[&str], remove: &[&str]) -> Value {
    let mut features: Vec<&str> = guild["features"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .filter(|known| !remove.contains(known) && !add.contains(known))
        .collect();
    features.extend(add);
    features.into()
}

impl Discord {
    pub async fn access(&self, guild: &str) -> Result<AccessParts> {
        let (settings, profile, form) = tokio::join!(
            self.api.guild(guild),
            self.api.server_profile(guild),
            self.api.member_verification(guild)
        );
        let (settings, profile) = (settings?, profile?);
        let form = match form {
            Ok(form) => form,
            // A server that never had the form may have none to send.
            Err(_) if !has(&settings, "MEMBER_VERIFICATION_GATE_ENABLED") => Value::Null,
            Err(error) => return Err(error),
        };
        let discovery = match has(&settings, "COMMUNITY") && !has(&settings, "DISCOVERABLE") {
            true => Some(self.api.discovery_requirements(guild).await?),
            false => None,
        };
        Ok(AccessParts {
            guild: settings,
            profile,
            form,
            discovery,
        })
    }

    /// Sets who may see a server and how they join it: Discord's guild
    /// visibility.
    pub async fn set_visibility(&self, guild: &str, visibility: u8) -> Result<()> {
        let body = serde_json::json!({ "visibility": visibility });
        self.api.modify_server_profile(guild, &body).await.map(drop)
    }

    /// Changes a server's settings with `body`'s fields and its features by
    /// those to `add` and `remove`, from the features it has now.
    pub async fn save_guild_features(
        &self,
        guild: &str,
        mut body: Value,
        add: &[&str],
        remove: &[&str],
    ) -> Result<Value> {
        if !add.is_empty() || !remove.is_empty() {
            let now = self.api.guild(guild).await?;
            body["features"] = features(&now, add, remove);
        }
        self.api.modify_guild(guild, &body).await
    }

    /// The server's guild object, as Community reads it.
    pub async fn guild_object(&self, guild: &str) -> Result<Value> {
        self.api.guild(guild).await
    }

    /// Sets a server's rules and whether members must agree to them,
    /// keeping the form's other questions as they are.
    pub async fn save_rules(&self, guild: &str, on: bool, rules: &[String]) -> Result<()> {
        // Without the form as it is, saving would drop its questions.
        let form = self.rules_form(guild).await?;
        let mut fields = form["form_fields"].as_array().cloned().unwrap_or_default();
        let terms = fields
            .iter()
            .position(|field| field["field_type"] == "TERMS");
        match (terms, rules.is_empty()) {
            (Some(at), true) => {
                fields.remove(at);
            }
            (Some(at), false) => fields[at]["values"] = rules.into(),
            (None, true) => {}
            (None, false) => fields.insert(
                0,
                serde_json::json!({
                    "field_type": "TERMS",
                    "label": "Read and agree to the server rules",
                    "required": true,
                    "values": rules,
                }),
            ),
        }
        let body = serde_json::json!({ "enabled": on, "form_fields": fields });
        self.api
            .modify_member_verification(guild, &body)
            .await
            .map(drop)
    }

    async fn rules_form(&self, guild: &str) -> Result<Value> {
        match self.api.member_verification(guild).await {
            Ok(form) => Ok(form),
            Err(error) => {
                let settings = self.api.guild(guild).await?;
                if !has(&settings, "MEMBER_VERIFICATION_GATE_ENABLED") {
                    Ok(Value::Null)
                } else {
                    Err(error)
                }
            }
        }
    }

    pub async fn automod_rules(&self, guild: &str) -> Result<Value> {
        self.api.automod_rules(guild).await
    }

    /// Makes an AutoMod rule, or with its id changes `body`'s fields of it.
    pub async fn save_automod_rule(
        &self,
        guild: &str,
        rule: Option<&str>,
        body: &Value,
    ) -> Result<Value> {
        match rule {
            Some(rule) => self.api.modify_automod_rule(guild, rule, body).await,
            None => self.api.create_automod_rule(guild, body).await,
        }
    }

    pub async fn delete_automod_rule(&self, guild: &str, rule: &str) -> Result<()> {
        self.api.delete_automod_rule(guild, rule).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn features_keep_what_isnt_named() {
        let guild = serde_json::json!({"features": ["NEWS", "COMMUNITY", "DISCOVERABLE"]});
        assert_eq!(
            features(&guild, &["COMMUNITY"], &[]),
            serde_json::json!(["NEWS", "DISCOVERABLE", "COMMUNITY"])
        );
        assert_eq!(
            features(&guild, &[], &["COMMUNITY", "DISCOVERABLE"]),
            serde_json::json!(["NEWS"])
        );
    }
}
