use super::*;

impl Discord {
    /// Plays `sound` for everyone in the call `channel`; see
    /// [`Api::send_soundboard_sound`].
    pub async fn send_sound(&self, channel: &str, sound: &soundboard::Sound) -> Result<()> {
        self.api.send_soundboard_sound(channel, sound).await
    }

    /// The account's favourite sounds, in the order the picker shows them.
    pub async fn favorite_sounds(&self) -> Result<Vec<String>> {
        let settings = self.api.frecency_settings().await?;
        Ok(soundboard::read_favorites(&settings).unwrap_or_default())
    }

    /// Keeps `favorites` as the account's favourite sounds, in place of
    /// the old.
    pub async fn set_favorite_sounds(&self, favorites: &[String]) -> Result<()> {
        self.api
            .set_frecency_settings(&soundboard::write_favorites(favorites))
            .await
    }

    /// Sets how loud the soundboard plays, from 0 to 100, for every client
    /// of the account. The settings come back in USER_SETTINGS_PROTO_UPDATE.
    pub async fn set_soundboard_volume(&self, volume: f32) -> Result<()> {
        let current = self.api.user_settings().await?;
        self.api
            .set_user_settings(&soundboard::write_volume(&current, volume))
            .await
    }

    /// Sets a server's privacy switches (DMs, message requests, activity
    /// status, activity joining) in `PreloadedUserSettings.privacy`.
    pub async fn set_server_privacy(
        &self,
        guild: &str,
        privacy: settings::ServerPrivacy,
    ) -> Result<()> {
        let current = self.api.user_settings().await?;
        let raw = settings::privacy_field(&current).unwrap_or_default();
        let next = settings::write_server_privacy(&raw, guild, privacy);
        self.api
            .set_user_settings(&settings::encode_privacy(&next))
            .await
    }

    /// Sets the sound that plays as this account joins a voice channel of
    /// `server`, or of any server without one of its own, or takes it away.
    /// `sound` is its id and its own server's, none for Discord's own.
    pub async fn set_join_sound(
        &self,
        server: Option<&str>,
        sound: Option<(&str, Option<&str>)>,
    ) -> Result<()> {
        let current = self.api.user_settings().await?;
        self.api
            .set_user_settings(&soundboard::write_join_sound(&current, server, sound))
            .await
    }

    /// Has Discord play this account's join sound for the others in the
    /// call `channel`; see [`Api::custom_call_sound`].
    pub async fn play_join_sound(&self, channel: &str) -> Result<()> {
        let animation = rand::random_range(10..=15);
        self.api.custom_call_sound(channel, animation).await
    }

    /// A sound's file, MP3 or Ogg, at once rather than behind the pictures
    /// queued: it plays as soon as it's here.
    pub async fn sound_file(&self, id: &str) -> Result<Vec<u8>> {
        self.download_wanted(&soundboard::file(id), SOUND_FILE_LIMIT)
            .await
    }
}

/// Discord takes sounds up to 512 KiB.
pub(super) const SOUND_FILE_LIMIT: usize = 1 << 20;

/// The server a channel is in, or none for DMs.
pub(super) fn server(guild: &str) -> Option<&str> {
    (guild != PRIVATE).then_some(guild)
}

/// Whether a request body has any fields to send.
pub(super) fn some(body: &Value) -> bool {
    body.as_object().is_some_and(|fields| !fields.is_empty())
}

/// The status that silences notifications, as [`Snapshot::presence`] gives it.
pub const DO_NOT_DISTURB: &str = "dnd";

/// How long a member search waits for Discord.
pub(super) const SEARCH_TIMEOUT: Duration = Duration::from_secs(5);

/// Keeps the favourite GIFs on disk, off the async threads.
pub async fn keep_favorite_gifs(favorites: Vec<icebreak_discord_proto::gifs::Favorite>) {
    let _ = tokio::task::spawn_blocking(move || cache::keep_favorite_gifs(&favorites)).await;
}

/// The bans in a list of them, skipping any without a user.
pub(super) fn parse_bans(bans: &Value) -> Vec<server_settings::Ban> {
    bans.as_array()
        .into_iter()
        .flatten()
        .filter_map(server_settings::parse_ban)
        .collect()
}

/// An overwrite as Discord's client sends it: type 0 for a role and 1 for
/// a member, and the bits as decimal strings.
pub(super) fn overwrite_body(overwrite: &ready::Overwrite) -> Value {
    json!({
        "id": overwrite.id,
        "type": u8::from(overwrite.member),
        "allow": overwrite.allow.to_string(),
        "deny": overwrite.deny.to_string(),
    })
}

pub(super) fn find_people(snapshot: &Snapshot, names: &Names, query: &str) -> Vec<Person> {
    let me = snapshot.user_id.as_deref().unwrap_or_default();

    let person = |id: &String, friend: bool| Person {
        id: id.clone(),
        name: names.user_name(id).unwrap_or("Discord user").to_owned(),
        username: names.username(id).map(str::to_owned),
        avatar: names.avatar(None, id),
        friend,
    };
    let lower = query.to_lowercase();
    let mut friends: Vec<_> = snapshot
        .friends
        .iter()
        .filter_map(|id| {
            let name = names.user_name(id).unwrap_or("Discord user").to_lowercase();
            (name.starts_with(&lower)
                || name.split_whitespace().any(|word| word.starts_with(&lower))
                || names
                    .username(id)
                    .is_some_and(|username| username.starts_with(&lower)))
            .then_some((name, id))
        })
        .collect();
    friends.sort_by(|a, b| a.0.cmp(&b.0));
    let mut people: Vec<_> = friends
        .into_iter()
        .map(|(_, id)| person(id, true))
        .collect();
    if !query.is_empty() {
        for id in names.find_users(query) {
            if id != me && !snapshot.friends.contains(&id) {
                people.push(person(&id, false));
            }
        }
    }
    people
}

#[test]
pub(super) fn friend_search_matches_words_and_preserves_equal_names() {
    let mut names = Names::default();
    for (id, name) in [("1", "Zoë Яна"), ("2", "zoë яна"), ("3", "Ann")] {
        names.learn_user(&serde_json::json!({"id": id, "username": name}));
    }
    let snapshot = Snapshot {
        friends: ["2", "1", "3"].map(String::from).into(),
        ..Default::default()
    };
    let ids = |q: &str| {
        find_people(&snapshot, &names, q)
            .into_iter()
            .map(|p| p.id)
            .collect::<Vec<_>>()
    };
    assert_eq!(ids("ЯН"), ["2", "1"]);
    assert_eq!(ids(""), ["3", "2", "1"]);
    assert!(ids("missing").is_empty());
}
