use super::*;

/// Whose affinities `relationships.affinities` reads.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AffinityOf {
    #[default]
    Users,
    Servers,
}

/// `relationships.affinities`' answer.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Affinities {
    /// For `users`: each person Discord scores, with the score, highest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub users: Vec<UserAffinity>,
    /// For `servers`: each server, as `rooms.list` names it, with its score.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub servers: Vec<ServerAffinity>,
}

/// One person's affinity: their Discord user id, as the relationship events
/// name people, and Discord's score. The `detailed` fields are v2's, each
/// absent from the plain answer.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct UserAffinity {
    pub person: String,
    /// v1's score; in the detailed answer, `communication_probability`.
    pub affinity: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_friend: Option<bool>,
    /// `HFU_MAU`, `NON_HFU_MAU` or `NON_MAU`, as Discord writes them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub user_segment: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub other_user_segment: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dm_probability: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dm_rank: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vc_probability: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub vc_rank: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_message_probability: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub server_message_rank: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub communication_probability: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub communication_rank: Option<u32>,
}

/// One server's affinity.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ServerAffinity {
    pub server: String,
    pub affinity: f64,
}

/// One service a plugin signs in to with its own app, from its manifest's
/// `oauth`: `oauth.login`. Authorization Code with PKCE, the flow a desktop
/// app with no secret uses, in the person's browser, with a redirect to this
/// computer's loopback.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OAuthDecl {
    /// `spotify`, whose addresses Icebreak knows, or a name of the plugin's
    /// own with `authorize` and `token` given.
    pub provider: String,
    /// The plugin's own app's client id, from the service's developer page.
    /// It may be left out when [`OAuthDecl::client_id_setting`] names where
    /// the person puts theirs.
    #[serde(default)]
    pub client_id: String,
    /// A `string` setting of the plugin's own whose value, once the person
    /// filled it in, is used in place of `client_id`: so someone can bring
    /// their own app (a Spotify app in development mode lists who may sign
    /// in to it).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_id_setting: Option<String>,
    /// For a service whose app sends the browser back to its own server
    /// (ReviewDB, Decor): that address, `https`, as the app registered it.
    /// The service's server trades the code itself and gives a token back,
    /// which comes to Icebreak through a `icebreak://plugin-oauth/<plugin>`
    /// link or which the person pastes into the small dialog the sign-in
    /// shows. No PKCE, no `token` address, no loopback; the token is kept as
    /// given until `oauth.logout`, or until the time it came with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redirect: Option<String>,
    #[serde(default)]
    pub scopes: Vec<String>,
    /// The service's authorization page, `https`, for a provider Icebreak
    /// doesn't know.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub authorize: Option<String>,
    /// Its token endpoint, `https`, likewise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub token: Option<String>,
    /// The loopback port the app's redirect URI names, for a service that
    /// wants it exact; a free port is picked when this is left out, which
    /// Spotify allows for `http://127.0.0.1` (its redirect URI docs).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub redirect_port: Option<u16>,
}

/// Spotify's two addresses (developer.spotify.com, Authorization Code with
/// PKCE Flow).
pub const SPOTIFY_AUTHORIZE: &str = "https://accounts.spotify.com/authorize";

pub const SPOTIFY_TOKEN: &str = "https://accounts.spotify.com/api/token";

/// The path every redirect comes back to.
pub const OAUTH_REDIRECT_PATH: &str = "/callback";

impl OAuthDecl {
    /// The authorization page and the token endpoint.
    pub fn endpoints(&self) -> (&str, &str) {
        match self.provider.as_str() {
            "spotify" => (SPOTIFY_AUTHORIZE, SPOTIFY_TOKEN),
            _ => (
                self.authorize.as_deref().unwrap_or_default(),
                self.token.as_deref().unwrap_or_default(),
            ),
        }
    }

    /// Why this can't be signed in with, if it can't.
    pub fn problems(&self) -> Result<(), String> {
        let plain = |text: &str| {
            !text.is_empty()
                && text.len() <= 128
                && text
                    .bytes()
                    .all(|byte| byte.is_ascii_graphic() && byte != b'&' && byte != b'#')
        };
        if !(1..=32).contains(&self.provider.len())
            || !self
                .provider
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
        {
            return Err("a provider is a short lowercase name".to_owned());
        }
        let from_setting = self.client_id_setting.is_some() && self.client_id.is_empty();
        if !from_setting && !plain(&self.client_id) {
            return Err(format!("{}'s client_id isn't one", self.provider));
        }
        if let Some(redirect) = &self.redirect {
            if !(redirect.starts_with("https://") && redirect.len() > 8 && plain(redirect)) {
                return Err(format!(
                    "{}'s `redirect` is the https address of its own server",
                    self.provider
                ));
            }
            if self.token.is_some() || self.redirect_port.is_some() {
                return Err(format!(
                    "{}'s server trades the code itself, so it takes no `token` or `redirect_port`",
                    self.provider
                ));
            }
        }
        if self.scopes.iter().any(|scope| !plain(scope)) {
            return Err(format!(
                "{}'s scopes are words with no spaces",
                self.provider
            ));
        }
        match self.provider.as_str() {
            "spotify" if self.authorize.is_some() || self.token.is_some() || self.redirect.is_some() => Err(
                "Icebreak knows Spotify's addresses, so `spotify` takes no `authorize`, `token` or `redirect`"
                    .to_owned(),
            ),
            "spotify" => Ok(()),
            other => {
                let https = |url: &Option<String>| {
                    url.as_deref()
                        .is_some_and(|url| url.starts_with("https://") && url.len() > 8)
                };
                if https(&self.authorize) && (https(&self.token) || self.redirect.is_some()) {
                    Ok(())
                } else {
                    Err(format!(
                        "`{other}` needs an `authorize` and a `token` (or `redirect`) address, each https"
                    ))
                }
            }
        }
    }
}

/// The host of the deep link a service's server sends a token back with:
/// `icebreak://plugin-oauth/<plugin id>?provider=…&state=…&token=…`.
pub const OAUTH_LINK_HOST: &str = "plugin-oauth";

/// `oauth.login`, `oauth.token` and `oauth.logout`'s payload.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OAuthRequest {
    pub provider: String,
}

/// A signed-in account's access token, for the plugin to send to the
/// service's API itself with `http.fetch`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct OAuthToken {
    pub provider: String,
    pub access_token: String,
    /// `Bearer`, as services say.
    pub token_type: String,
    /// When it stops working, in Unix milliseconds; `oauth.token` asks for a
    /// new one before then.
    pub expires_at_ms: u64,
    #[serde(default)]
    pub scopes: Vec<String>,
}

/// What a Spotify control call asks for. The method names it; the payload
/// carries what the call needs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SpotifyAction {
    Now,
    Play,
    Pause,
    Next,
    Previous,
    Seek { position_ms: u64 },
    Volume { percent: u8 },
    Shuffle { on: bool },
    Repeat { mode: String },
}

/// `spotify.seek`'s payload.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpotifySeek {
    pub position_ms: u64,
}

/// `spotify.volume`'s payload: 0 to 100.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpotifyVolume {
    pub percent: u8,
}

/// `spotify.shuffle`'s payload.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpotifyShuffle {
    pub on: bool,
}

/// `spotify.repeat`'s payload: `off`, `track` or `context`, Spotify's words
/// (developer.spotify.com, Set Repeat Mode).
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpotifyRepeat {
    pub mode: String,
}

impl SpotifyAction {
    /// The action a Spotify method names with its payload, or why it isn't one.
    pub fn of(method: &str, payload: &serde_json::Value) -> Result<Self, String> {
        use crate::call::method;
        let parse = |what: &str| -> Result<serde_json::Value, String> {
            Ok(payload
                .get(what)
                .cloned()
                .unwrap_or(serde_json::Value::Null))
        };
        let wrong = |error: serde_json::Error| format!("`{method}`'s payload: {error}");
        Ok(match method {
            method::SPOTIFY_NOW => SpotifyAction::Now,
            method::SPOTIFY_PLAY => SpotifyAction::Play,
            method::SPOTIFY_PAUSE => SpotifyAction::Pause,
            method::SPOTIFY_NEXT => SpotifyAction::Next,
            method::SPOTIFY_PREVIOUS => SpotifyAction::Previous,
            method::SPOTIFY_SEEK => {
                let seek: SpotifySeek = serde_json::from_value(payload.clone()).map_err(wrong)?;
                SpotifyAction::Seek {
                    position_ms: seek.position_ms,
                }
            }
            method::SPOTIFY_VOLUME => {
                let volume: SpotifyVolume =
                    serde_json::from_value(payload.clone()).map_err(wrong)?;
                if volume.percent > 100 {
                    return Err("`spotify.volume` is 0 to 100".to_owned());
                }
                SpotifyAction::Volume {
                    percent: volume.percent,
                }
            }
            method::SPOTIFY_SHUFFLE => {
                let shuffle: SpotifyShuffle =
                    serde_json::from_value(payload.clone()).map_err(wrong)?;
                SpotifyAction::Shuffle { on: shuffle.on }
            }
            method::SPOTIFY_REPEAT => {
                let mode = parse("mode")?;
                let mode = mode.as_str().unwrap_or_default();
                if !matches!(mode, "off" | "track" | "context") {
                    return Err("`spotify.repeat` is `off`, `track` or `context`".to_owned());
                }
                SpotifyAction::Repeat {
                    mode: mode.to_owned(),
                }
            }
            other => return Err(format!("`{other}` isn't a Spotify call")),
        })
    }
}

/// `spotify.now`'s answer, and the `spotify_state` event's payload: what the
/// linked Spotify plays, as Spotify's player says it. `null` when nothing does.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct SpotifyNow {
    pub playing: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub artists: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album: Option<String>,
    /// Spotify's URI for what plays, `spotify:track:…`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub uri: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub duration_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub position_ms: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shuffle: Option<bool>,
    /// `off`, `track` or `context`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub volume: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub device: Option<String>,
}

/// A keybind action a manifest names: what the person binds a key to in
/// Settings → Keybinds, where it shows as "<plugin>: <label>". The plugin is
/// told the `action` ran, through `ib_input`, and nothing about the key.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeybindDecl {
    pub action: String,
    pub label: String,
    /// The keys it is bound to when the plugin is first turned on, such as
    /// `Ctrl+Shift+X` ([`crate::keys::parse`]), unless Icebreak or another
    /// keybind has them; the person changes or removes them as any keybind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub default: Option<String>,
    /// Where its keys work, one of [`KEYBIND_SCOPES`]: `global` (left out)
    /// wherever the desktop lets Icebreak watch keys, as any keybind; `window`
    /// only while Icebreak's own window has the keys, so keys every app uses,
    /// such as `Ctrl+Tab` and `Ctrl+W`, are safe to suggest.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope: Option<String>,
    /// With `scope: "window"`, when the keys work; out of it, they type as
    /// they would.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub when: Option<KeybindWhen>,
}

/// Where a keybind's keys work: `global` or `window`.
pub const KEYBIND_SCOPES: [&str; 2] = ["global", "window"];

/// When a window keybind's keys work, each left out for any time.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeybindWhen {
    /// `split`: only while a room shows in split view beside the
    /// conversation (`ui.open_beside`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub beside: Option<String>,
}

/// What [`KeybindWhen::beside`] may name.
pub const KEYBIND_BESIDE: [&str; 1] = ["split"];

impl KeybindDecl {
    /// Its keys work only in Icebreak's window.
    pub fn in_window(&self) -> bool {
        self.scope.as_deref() == Some("window")
    }

    /// Its keys work only while a room shows in split view.
    pub fn when_split(&self) -> bool {
        self.when
            .as_ref()
            .is_some_and(|when| when.beside.as_deref() == Some("split"))
    }
}
