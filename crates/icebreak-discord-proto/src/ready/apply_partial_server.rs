use super::*;

/// Merges a `data_mode: "partial"` READY guild onto its cached `Server`.
pub(super) fn apply_partial_server(known: &Server, guild: &Value) -> Server {
    let mut server = known.clone();
    server.unavailable = false;
    server.my_timeout = None;
    if guild["properties"].is_object() {
        apply_guild_properties(&mut server, guild);
    }
    if let Some(count) = guild["member_count"].as_u64() {
        server.member_count = Some(count);
    }
    // Beside `properties`, which comes only when they changed.
    if let Some(count) = guild["premium_subscription_count"].as_u64() {
        server.boosts = u32::try_from(count).unwrap_or(u32::MAX);
    }
    if let Some(joined) = guild["joined_at"].as_str() {
        server.joined_at = Some(joined.to_owned());
    }
    if guild["guild_scheduled_events"].is_array() {
        server.events = Arc::new(scheduled_events(&guild["guild_scheduled_events"]));
    }
    if let Some(updates) = guild.get("partial_updates").filter(|v| v.is_object()) {
        for id in updates["deleted_channel_ids"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            server.remove_channel(id);
        }
        // Sorted once at the end, as `server` does, rather than for each
        // channel as `put_channel` would.
        for channel in updates["channels"].as_array().into_iter().flatten() {
            if is_thread(channel) {
                server.put_thread(channel);
            } else if let Some(id) = channel["id"].as_str() {
                server.forget(id);
                server.add_channel(channel);
            }
        }
        for id in updates["deleted_role_ids"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            server.remove_role(id);
        }
        for role in updates["roles"].as_array().into_iter().flatten() {
            server.put_role(role);
        }
        let deleted_emojis: HashSet<&str> = updates["deleted_emoji_ids"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let updated_emojis = emojis(&updates["emojis"]);
        if !deleted_emojis.is_empty() || !updated_emojis.is_empty() {
            let list = Arc::make_mut(&mut server.emojis);
            if !deleted_emojis.is_empty() {
                list.retain(|emoji| !deleted_emojis.contains(emoji.id.as_str()));
            }
            for emoji in updated_emojis {
                if let Some(existing) = list.iter_mut().find(|known| known.id == emoji.id) {
                    *existing = emoji;
                } else {
                    list.push(emoji);
                }
            }
            list.sort_by_cached_key(|emoji| emoji.name.to_lowercase());
        }
        let deleted_stickers: HashSet<&str> = updates["deleted_sticker_ids"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .collect();
        let updated_stickers = crate::stickers::parse_all(&updates["stickers"]);
        if !deleted_stickers.is_empty() || !updated_stickers.is_empty() {
            let list = Arc::make_mut(&mut server.stickers);
            if !deleted_stickers.is_empty() {
                list.retain(|sticker| !deleted_stickers.contains(sticker.id.as_str()));
            }
            for sticker in updated_stickers {
                if let Some(existing) = list.iter_mut().find(|known| known.id == sticker.id) {
                    *existing = sticker;
                } else {
                    list.push(sticker);
                }
            }
        }
    }
    if guild["threads"].is_array() {
        let mut threads: Vec<Channel> = guild["threads"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(parse_thread)
            .collect();
        for details in threads
            .iter_mut()
            .filter_map(|thread| thread.thread.as_deref_mut())
        {
            details.joined = true;
        }
        threads
            .sort_by_cached_key(|thread| std::cmp::Reverse(thread.id.parse::<u64>().unwrap_or(0)));
        threads.dedup_by(|later, earlier| later.id == earlier.id);
        server.threads = Arc::new(threads);
    }
    server.sort_channels();
    server
}

/// Applies guild-level properties (from a full guild, `GUILD_UPDATE`, or a
/// partial guild's `properties` object) onto `server`.
pub(super) fn apply_guild_properties(server: &mut Server, guild: &Value) {
    let id = &server.id;
    let name = guild["name"]
        .as_str()
        .or_else(|| guild["properties"]["name"].as_str())
        .unwrap_or(id)
        .to_owned();
    let owner_id = guild["owner_id"]
        .as_str()
        .or_else(|| guild["properties"]["owner_id"].as_str())
        .map(str::to_owned);
    let icon = guild["icon"]
        .as_str()
        .or_else(|| guild["properties"]["icon"].as_str())
        .map(|hash| server_icon(id, hash));
    let banner = guild["banner"]
        .as_str()
        .or_else(|| guild["properties"]["banner"].as_str())
        .map(|hash| super::banner(id, hash));
    let features = guild["features"]
        .as_array()
        .or_else(|| guild["properties"]["features"].as_array());
    let has = |name: &str| {
        features
            .into_iter()
            .flatten()
            .any(|feature| feature.as_str() == Some(name))
    };
    let premium_tier = guild["premium_tier"]
        .as_u64()
        .or_else(|| guild["properties"]["premium_tier"].as_u64())
        .unwrap_or_default();
    server.tag = offered_tag(guild);
    server.name = name;
    server.icon = icon;
    server.banner = banner;
    if owner_id.is_some() {
        server.owner_id = owner_id;
    }
    server.premium_tier = u8::try_from(premium_tier).unwrap_or(u8::MAX);
    server.age_restricted = matches!(
        guild["nsfw_level"]
            .as_u64()
            .or_else(|| guild["properties"]["nsfw_level"].as_u64()),
        Some(1 | 3)
    );
    server.role_icons_allowed = premium_tier >= 2 || has("ROLE_ICONS");
    server.role_gradients_allowed = has("ENHANCED_ROLE_COLORS");
    server.activity_feed = if has("ACTIVITY_FEED_ENABLED_BY_USER") {
        Some(true)
    } else if has("ACTIVITY_FEED_DISABLED_BY_USER") {
        Some(false)
    } else {
        None
    };
    server.mfa_level = guild["mfa_level"]
        .as_u64()
        .or_else(|| guild["properties"]["mfa_level"].as_u64())
        .map_or(0, |level| u8::try_from(level).unwrap_or(1));
    if let Some(count) = guild["premium_subscription_count"]
        .as_u64()
        .or_else(|| guild["properties"]["premium_subscription_count"].as_u64())
    {
        server.boosts = u32::try_from(count).unwrap_or(u32::MAX);
    }
    if let Some(bar) = guild["premium_progress_bar_enabled"]
        .as_bool()
        .or_else(|| guild["properties"]["premium_progress_bar_enabled"].as_bool())
    {
        server.boost_bar = bar;
    }
    if let Some(level) = Level::from(&guild["properties"]["default_message_notifications"])
        .or_else(|| Level::from(&guild["default_message_notifications"]))
    {
        server.default_level = level;
    }
    server.forwarding_disabled = has("FORWARDING_DISABLED");
    server.verified = has("VERIFIED") || has("PARTNERED");
    server.community = has("COMMUNITY");
    server.onboarding = has("GUILD_ONBOARDING") && has("GUILD_ONBOARDING_HAS_PROMPTS");
    server.member_verification = has("MEMBER_VERIFICATION_GATE_ENABLED");
    server.invites_disabled = has("INVITES_DISABLED");
    server.invites_paused_until =
        crate::server_settings::parse_incidents(if guild["incidents_data"].is_null() {
            &guild["properties"]["incidents_data"]
        } else {
            &guild["incidents_data"]
        })
        .0;
    server.rules_channel = guild["rules_channel_id"]
        .as_str()
        .or_else(|| guild["properties"]["rules_channel_id"].as_str())
        .map(str::to_owned);
    server.afk_channel = guild["afk_channel_id"]
        .as_str()
        .or_else(|| guild["properties"]["afk_channel_id"].as_str())
        .map(str::to_owned);
}

/// One guild object, from READY or GUILD_CREATE.
pub fn server(guild: &Value) -> Option<Server> {
    let id = guild["id"].as_str()?.to_owned();
    let name = guild["name"]
        .as_str()
        .or_else(|| guild["properties"]["name"].as_str())
        .unwrap_or(&id)
        .to_owned();
    let owner_id = guild["owner_id"]
        .as_str()
        .or_else(|| guild["properties"]["owner_id"].as_str())
        .map(str::to_owned);
    let icon = guild["icon"]
        .as_str()
        .or_else(|| guild["properties"]["icon"].as_str())
        .map(|hash| server_icon(&id, hash));
    let banner = guild["banner"]
        .as_str()
        .or_else(|| guild["properties"]["banner"].as_str())
        .map(|hash| super::banner(&id, hash));
    let features = guild["features"]
        .as_array()
        .or_else(|| guild["properties"]["features"].as_array());
    let has = |name: &str| {
        features
            .into_iter()
            .flatten()
            .any(|feature| feature.as_str() == Some(name))
    };
    let premium_tier = guild["premium_tier"]
        .as_u64()
        .or_else(|| guild["properties"]["premium_tier"].as_u64())
        .unwrap_or_default();
    let mut server = Server {
        tag: offered_tag(guild),
        id,
        name,
        icon,
        banner,
        member_count: guild["member_count"].as_u64(),
        owner_id,
        premium_tier: u8::try_from(premium_tier).unwrap_or(u8::MAX),
        // EXPLICIT and AGE_RESTRICTED.
        age_restricted: matches!(
            guild["nsfw_level"]
                .as_u64()
                .or_else(|| guild["properties"]["nsfw_level"].as_u64()),
            Some(1 | 3)
        ),
        role_icons_allowed: premium_tier >= 2 || has("ROLE_ICONS"),
        role_gradients_allowed: has("ENHANCED_ROLE_COLORS"),
        activity_feed: if has("ACTIVITY_FEED_ENABLED_BY_USER") {
            Some(true)
        } else if has("ACTIVITY_FEED_DISABLED_BY_USER") {
            Some(false)
        } else {
            None
        },
        mfa_level: guild["mfa_level"]
            .as_u64()
            .or_else(|| guild["properties"]["mfa_level"].as_u64())
            .map_or(0, |level| u8::try_from(level).unwrap_or(1)),
        emojis: Arc::new(emojis(&guild["emojis"])),
        stickers: Arc::new(crate::stickers::parse_all(&guild["stickers"])),
        events: Arc::new(scheduled_events(&guild["guild_scheduled_events"])),
        boosts: guild["premium_subscription_count"]
            .as_u64()
            .or_else(|| guild["properties"]["premium_subscription_count"].as_u64())
            .map_or(0, |count| u32::try_from(count).unwrap_or(u32::MAX)),
        boost_bar: guild["premium_progress_bar_enabled"]
            .as_bool()
            .or_else(|| guild["properties"]["premium_progress_bar_enabled"].as_bool())
            .unwrap_or(false),
        joined_at: guild["joined_at"].as_str().map(str::to_owned),
        default_level: Level::from(&guild["properties"]["default_message_notifications"])
            .or_else(|| Level::from(&guild["default_message_notifications"]))
            .unwrap_or_default(),
        unavailable: guild["unavailable"].as_bool().unwrap_or(false),
        forwarding_disabled: has("FORWARDING_DISABLED"),
        verified: has("VERIFIED") || has("PARTNERED"),
        community: has("COMMUNITY"),
        onboarding: has("GUILD_ONBOARDING") && has("GUILD_ONBOARDING_HAS_PROMPTS"),
        member_verification: has("MEMBER_VERIFICATION_GATE_ENABLED"),
        invites_disabled: has("INVITES_DISABLED"),
        invites_paused_until: crate::server_settings::parse_incidents(
            if guild["incidents_data"].is_null() {
                &guild["properties"]["incidents_data"]
            } else {
                &guild["incidents_data"]
            },
        )
        .0,
        rules_channel: guild["rules_channel_id"]
            .as_str()
            .or_else(|| guild["properties"]["rules_channel_id"].as_str())
            .map(str::to_owned),
        afk_channel: guild["afk_channel_id"]
            .as_str()
            .or_else(|| guild["properties"]["afk_channel_id"].as_str())
            .map(str::to_owned),
        ..Default::default()
    };
    for role in guild["roles"].as_array().into_iter().flatten() {
        server.put_role(role);
    }
    let channels = guild["channels"].as_array().into_iter().flatten();
    // Sorted once all are in: one sort a channel, each copying every key,
    // took 10.7 ms for a server of 500 channels.
    for channel in channels {
        if is_thread(channel) {
            server.put_thread(channel);
        } else {
            server.add_channel(channel);
        }
    }
    server.sort_channels();
    // A user account hears only of the active threads it joined. The newest
    // first, as put_thread keeps them.
    let mut threads: Vec<Channel> = guild["threads"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(parse_thread)
        .collect();
    for details in threads
        .iter_mut()
        .filter_map(|thread| thread.thread.as_deref_mut())
    {
        details.joined = true;
    }
    threads.append(Arc::make_mut(&mut server.threads));
    threads.sort_by_cached_key(|thread| std::cmp::Reverse(thread.id.parse::<u64>().unwrap_or(0)));
    threads.dedup_by(|later, earlier| later.id == earlier.id);
    server.threads = Arc::new(threads);
    Some(server)
}

/// Reorders `list` to hold what was at each of `order` in turn, as
/// `sort_by_cached_key` applies its sorted indices.
pub(super) fn permute<T>(list: &mut [T], mut order: Vec<usize>) {
    for at in 0..list.len() {
        let mut from = order[at];
        // What was there has moved on already, to where `from` was.
        while from < at {
            from = order[from];
        }
        order[at] = from;
        list.swap(at, from);
    }
}

/// Whether a channel object is a thread.
pub fn is_thread(channel: &Value) -> bool {
    matches!(
        channel["type"].as_u64(),
        Some(ANNOUNCEMENT_THREAD | PUBLIC_THREAD | PRIVATE_THREAD)
    )
}

/// A channel object's permission overwrites.
pub(super) fn overwrites(channel: &Value) -> Vec<Overwrite> {
    channel["permission_overwrites"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|overwrite| {
            Some(Overwrite {
                id: overwrite["id"].as_str()?.to_owned(),
                // Type 1, or "member" in older payloads, targets one member.
                member: overwrite["type"].as_u64() == Some(1) || overwrite["type"] == "member",
                allow: bits(&overwrite["allow"]),
                deny: bits(&overwrite["deny"]),
            })
        })
        .collect()
}

/// A thread from its channel object, with this account's thread member
/// when it carries one; none for anything but a thread.
pub fn parse_thread(value: &Value) -> Option<Channel> {
    if !is_thread(value) {
        return None;
    }
    let mut thread = parse_channel(value)?;
    let metadata = &value["thread_metadata"];
    let mut details = Thread {
        owner: value["owner_id"].as_str().map(str::to_owned),
        private: value["type"].as_u64() == Some(PRIVATE_THREAD),
        archived: metadata["archived"].as_bool().unwrap_or(false),
        locked: metadata["locked"].as_bool().unwrap_or(false),
        messages: value["message_count"].as_u64().unwrap_or_default(),
        last_message: value["last_message_id"].as_str().map_or(0, snowflake),
        archive_after: metadata["auto_archive_duration"]
            .as_u64()
            .and_then(|minutes| u16::try_from(minutes).ok())
            .unwrap_or_default(),
        archive_changed: metadata["archive_timestamp"]
            .as_str()
            .and_then(crate::message::iso_ms)
            .unwrap_or_default(),
        members: value["member_count"]
            .as_u64()
            .and_then(|count| u32::try_from(count).ok())
            .unwrap_or_default(),
        member_preview: member_preview(&value["member_ids_preview"]).unwrap_or_default(),
        tags: forum::applied_tags(value),
        pinned: forum::pinned(value),
        ..Default::default()
    };
    if value["member"].is_object() {
        details.join(&value["member"]);
    }
    thread.thread = Some(Box::new(details));
    Some(thread)
}

/// Whether Discord hides `channel` from this account, as its `OBFUSCATED`
/// flag says.
pub(super) fn obfuscated(channel: &Value) -> bool {
    channel["flags"]
        .as_u64()
        .is_some_and(|flags| flags & OBFUSCATED != 0)
}

/// A channel's or category's name: [`NO_ACCESS`] for a hidden one, or one
/// whose name Discord sends as [`HIDDEN_NAME`].
pub(super) fn shown_name(channel: &Value, obfuscated: bool) -> String {
    let name = channel["name"].as_str().unwrap_or_default();
    if obfuscated || name == HIDDEN_NAME {
        NO_ACCESS
    } else {
        name
    }
    .to_owned()
}
