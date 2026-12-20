//! What each `Event` from the backend does: the one `match` that calls into the areas.

use crate::application::*;
use crate::application::{prelude::*, state::prelude::*};

#[doc(hidden)]
pub trait ApplierActions {
    /// `messages` as the timeline shows them: without those from people
    /// this account blocked when they're hidden. The whole timeline is kept
    /// aside then, sharing its messages, to show them again.
    fn without_blocked(&mut self, messages: TimelineArc) -> TimelineArc;
    /// A notification titled with who wrote where: the person alone in a DM, else with
    /// the group, the Matrix room, or the Discord channel and its server.
    fn alert(&self, notification: chat::Notification) -> chat::Alert;
    fn apply_event(&mut self, event: Event) -> Vec<Effect>;
    fn start(&mut self, start: chat::Start) -> Vec<Effect>;
}

impl ApplierActions for Application {
    fn without_blocked(&mut self, messages: TimelineArc) -> TimelineArc {
        if !self.state.hide_blocked || !messages.iter().any(|message| message.blocked) {
            self.with_blocked = None;
            return messages;
        }
        let shown: TimelineArc = Arc::new(
            messages
                .iter()
                .filter(|message| !message.blocked)
                .cloned()
                .collect(),
        );
        self.with_blocked = Some((messages, shown.clone()));
        shown
    }

    fn alert(&self, notification: chat::Notification) -> chat::Alert {
        let chat::Notification {
            room,
            author,
            body,
            avatar,
            mention,
            ..
        } = notification;
        let place = self.state.rooms.iter().find(|known| known.id == room);
        let server = self
            .state
            .servers
            .iter()
            .find(|server| server.channels.contains(&room));
        let title = match (place, server) {
            (Some(place), _) if place.direct && place.person.is_some() => author,
            (Some(place), Some(server)) if server.discord => {
                format!("{author} in #{} ({})", place.name, server.name)
            }
            (Some(place), _) => format!("{author} in {}", place.name),
            (None, _) => author,
        };
        let picture = avatar.and_then(|avatar| self.state.pictures.get(&avatar).cloned());
        chat::Alert {
            room,
            title,
            body,
            picture,
            call: false,
            mention,
            quiet: false,
            volume: None,
            plugin: None,
        }
    }

    fn apply_event(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::InteractionModal(modal) => self.open_interaction_modal(modal),
            Event::InteractionFailed { nonce, reason } => {
                self.interaction_answered(&nonce, Some(reason), false);
            }
            #[cfg(feature = "plugins")]
            Event::PluginSlot(output) => {
                if let Some(slots) = &mut self.state.plugin_slots {
                    slots.apply(output);
                }
            }
            Event::InteractionSucceeded(nonce) => self.interaction_answered(&nonce, None, false),
            Event::InteractionSettled(nonce) => self.interaction_answered(&nonce, None, true),
            // Phase 1 of the bot commands: application/commands.rs.
            Event::InteractionCreated { .. }
            | Event::CommandIndex { .. }
            | Event::CommandIndexChanged { .. }
            | Event::AutocompleteChoices { .. } => return self.command_event(event),
            Event::Voice(state) => {
                let sounds = call_sounds(&self.state.voice, &state);
                // Someone moved the call to another channel, as a bot does
                // from one that makes rooms: its view goes along.
                if let (Some(from), Some(to)) = (&self.state.voice.room, &state.room)
                    && from != to
                    && self.state.voice.active()
                    && self.state.selected.as_ref() == Some(from)
                {
                    self.pending_open = Some(to.clone());
                }
                // The call a stream waited for failed to join, or was left.
                if let Some((room, _)) = &self.state.pending_watch
                    && self.state.voice.room.as_ref() == Some(room)
                    && state.room.as_ref() != Some(room)
                {
                    self.state.pending_watch = None;
                }
                // The same for a video call's camera.
                if let Some(room) = &self.state.pending_camera
                    && self.state.voice.room.as_ref() == Some(room)
                    && state.room.as_ref() != Some(room)
                {
                    self.state.pending_camera = None;
                }
                // What the call is now, before the state takes it: a plugin is
                // told when the call, its mute or its people change.
                #[cfg(feature = "plugins")]
                let before = std::mem::take(&mut self.state.voice);
                #[cfg(feature = "plugins")]
                self.plugins_voice(&before, &state);
                self.state.voice = state;
                // The call's own cameras, then those plugins hide taken out.
                #[cfg(feature = "plugins")]
                self.plugins_hide_video(true);
                let mut effects = sounds;
                effects.extend(self.watch_when_connected());
                effects.extend(self.film_when_connected());
                return effects;
            }
            Event::Connected {
                user,
                trusted,
                storage,
            } => {
                #[cfg(feature = "plugins")]
                let told = user.clone();
                self.state.account = Some(user);
                #[cfg(feature = "plugins")]
                self.plugins_account_ready(&told, trusted);
                self.state.trusted = trusted;
                self.state.storage = Some(storage);
                self.state.busy = false;
                self.state.notice = None;
            }
            Event::Rooms(index) => {
                // Those that didn't change stay shared with the state's.
                chat::share_list(&mut self.matrix_rooms, index.rooms);
                chat::share_list(&mut self.matrix_servers, index.servers);
                return self.show_lists();
            }
            Event::Image {
                request,
                room,
                item,
                index,
                picture,
            } => {
                // The room it came from: the selected one, or the thread
                // beside it.
                if self.state.room_of(&item) == Some(&room)
                    && let Some(viewer) = &mut self.state.viewer
                    && viewer.item == item
                    && viewer.request == request
                {
                    viewer.pictures.insert(index, Some(picture));
                }
            }
            Event::Picture { url, picture } => {
                if self.requested_pictures.contains(&url) {
                    self.keep_picture(url, picture);
                }
            }
            Event::Video(video) => {
                self.state.video = video.filter(|video| self.state.shows_room(&video.room));
            }
            Event::VoiceMessage(playback) => {
                // One that played to its end, for a plugin's loop: it was
                // playing, and comes back stopped at its start.
                #[cfg(feature = "plugins")]
                let ended = match (&self.state.voice_message, &playback) {
                    (Some(was), Some(now)) => {
                        was.playing
                            && was.item == now.item
                            && !now.playing
                            && !now.loading
                            && now.position_ms == 0
                            && now.error.is_none()
                    }
                    _ => false,
                };
                self.state.voice_message =
                    playback.filter(|playback| self.state.shows_room(&playback.room));
                // A plugin's loop starts it again (`ui.media_options`
                // `voice_loop`).
                #[cfg(feature = "plugins")]
                if ended
                    && self.plugin_media().voice_loop == Some(true)
                    && let Some(item) = self
                        .state
                        .voice_message
                        .as_ref()
                        .map(|playback| playback.item.clone())
                {
                    return self.toggle_voice_message(item);
                }
            }
            // Do Not Disturb holds back message notifications, as in Discord.
            // A plugin that gates notifications hears of it first, even in
            // Do Not Disturb, which it may show through.
            #[cfg(feature = "plugins")]
            Event::PluginPresence { id, activities } => {
                return self.plugins_activities(id, activities);
            }
            #[cfg(feature = "plugins")]
            Event::Notify(notification) if self.plugins_gate_notifications() => {
                return self.plugins_hold_alert(notification);
            }
            Event::Notify(_) if self.state.do_not_disturb() => {}
            Event::Notify(notification) => return vec![Effect::Notify(self.alert(notification))],
            Event::Typing { room, names } => {
                // A Discord DM's id names it; a Matrix room says it's one,
                // and counts only while it's open: Matrix says who types
                // only there, so a late word for a room closed since would
                // never be taken back.
                let direct = match discord::parse_room(&room) {
                    Some((guild, _)) => guild == discord::DM_GUILD,
                    None => {
                        self.state.selected.as_deref() == Some(room.as_str())
                            && self
                                .state
                                .rooms
                                .iter()
                                .any(|known| known.id == room && known.direct)
                    }
                };
                if !direct || names.is_empty() {
                    self.state.typing_dms.remove(&room);
                } else if !self.state.typing_dms.contains(&room) {
                    self.state.typing_dms.insert(room.clone());
                }
                if names.is_empty() {
                    self.state.typing.remove(&room);
                } else {
                    self.state.typing.insert(room, names);
                }
            }
            #[cfg(feature = "discord")]
            Event::Discord(snapshot) => return self.show_snapshot(snapshot),
            Event::Timeline { room, messages }
                if self
                    .state
                    .aside
                    .as_ref()
                    .is_some_and(|aside| aside.room == room) =>
            {
                return self.aside_timeline(messages);
            }
            Event::Timeline { room, messages } => {
                // A window on its way replaces what showed before.
                if self.state.selected.as_ref() == Some(&room) && !self.focusing {
                    // A backend can drop its oldest messages, as Discord does
                    // after missing many; what came before them loads again.
                    if let Some(first) = self.state.messages.first()
                        && !messages.iter().any(|message| message.item == first.item)
                    {
                        self.state.history_start = false;
                    }
                    self.state.room_ready = true;
                    // A plugin that asked for `messages.retain` wants a row the
                    // backend dropped kept, flagged, so the person sees what
                    // went and can read what the plugin kept of it.
                    //
                    // What an earlier run kept of this conversation comes back
                    // too, and what is newly kept is written down for the next.
                    #[cfg(feature = "plugins")]
                    let messages = if self
                        .state
                        .plugins
                        .as_ref()
                        .is_some_and(|plugins| plugins.retains())
                    {
                        let kept = crate::plugins::retention::keep(messages, self.messages_made());
                        let mut at = std::mem::take(&mut self.state.retained_at);
                        let kept = match self.state.plugins.as_mut() {
                            Some(plugins) => plugins.retained.restore(&room, kept, &mut at),
                            None => kept,
                        };
                        // When each newly kept row went, for its tag.
                        let now = crate::clock::now_ms();
                        for message in kept.iter().filter(|message| message.deleted) {
                            at.entry(message.item.clone()).or_insert(now);
                        }
                        if let Some(plugins) = self.state.plugins.as_mut() {
                            plugins.retained.remember(&room, &kept, &at);
                        }
                        self.state.retained_at = at;
                        kept
                    } else {
                        messages
                    };
                    self.state.messages = self.without_blocked(Arc::new(messages));
                    self.show_sent_commands();
                    let mut effects = self.place_unread();
                    effects.extend(self.seek());
                    effects.extend(self.read_latest());
                    return effects;
                }
            }
            Event::RoomError { room, message } => {
                if self.state.selected.as_ref() == Some(&room)
                    || self
                        .state
                        .aside
                        .as_ref()
                        .is_some_and(|aside| aside.room == room)
                {
                    self.state.notice = Some(message);
                }
            }
            Event::Profile { user, result } => return self.show_fetched_profile(user, result),
            Event::ActivityFeed(entries) => return self.show_activity_feed(entries),
            Event::ActivityFeedDue => return self.activity_feed_due(),
            Event::ActivityPeople { room, people } => self.show_activity_people(room, people),
            Event::KeptProfile { user, profile } => return self.show_kept_profile(user, profile),
            Event::Wishlist { id, wishlist } => self.wishlist_loaded(&id, wishlist),
            Event::ProfileBoard { user, widgets } => self.profile_board_named(&user, widgets),
            Event::ProfileRecent { user, recent } => self.profile_recent_came(&user, recent),
            Event::ActivityLinks {
                user,
                session,
                application,
                result,
            } => return self.activity_links_came(&user, &session, &application, result),
            Event::BadgeLevels { user, badges } => self.show_badge_levels(&user, badges),
            Event::ProfileFrame { user, frame } => self.show_profile_frame(&user, &frame),
            Event::ProfilePresence {
                user,
                presence,
                activity,
                activities,
            } => self.show_profile_presence(&user, presence, activity, activities),
            Event::ProfileEffect(effect) => {
                // The few of the cards seen lately.
                let profile_effects = &mut self.state.profile_effects;
                profile_effects.retain(|kept| kept.sku != effect.sku);
                profile_effects.push(effect);
                if profile_effects.len() > 8 {
                    profile_effects.remove(0);
                }
            }
            Event::Members { room, members } => self.show_members(&room, members, None),
            Event::MemberRows {
                room,
                members,
                rows,
            } => self.show_members(&room, Ok(members), Some(rows)),
            Event::People {
                query,
                discord,
                people,
            } => {
                if let Some(new_dm) = &mut self.state.new_dm
                    && new_dm.query.trim() == query.trim()
                {
                    if discord {
                        new_dm.discord = people;
                    } else {
                        new_dm.matrix = people;
                    }
                }
            }
            Event::DmStarted(Ok(room)) => {
                if self.state.new_dm.is_some() || std::mem::take(&mut self.starting_dm) {
                    self.state.new_dm = None;
                    self.pending_open = Some(room);
                }
            }
            Event::ThreadOpened { room, result } => self.thread_opened(room, result),
            Event::Pins { room, result } => self.pins_came(room, result),
            Event::Peeked { room, result } => self.peeked(room, result),
            Event::Unreads { room, result } => self.unreads_came(room, result),
            Event::RecentMentions { query, result } => self.recent_mentions_came(query, result),
            Event::GifCategories(result) => self.gif_categories_came(result),
            Event::Gifs { query, result } => self.gifs_came(query, result),
            Event::GifSuggestions { query, terms } => self.gif_suggestions_came(query, terms),
            Event::FavoriteGifs(result) => return self.favorite_gifs_came(result),
            Event::KeptFavoriteGifs(favorites) => self.kept_favorite_gifs_came(favorites),
            Event::PlacesUsed(result) => self.state.places_used.came(result),
            Event::DiscordEmojis(emojis) => {
                let (known, now) = (&mut self.state.discord_emojis, crate::clock::now_ms());
                if let Some(favorites) = emojis.favorites {
                    known.favorites = favorites;
                }
                if let Some(used) = emojis.used {
                    known.frequent =
                        crate::application::state::place_search::rank_emojis(used, now);
                }
                if let Some(reactions) = emojis.reactions {
                    known.reactions =
                        crate::application::state::place_search::rank_emojis(reactions, now);
                }
                let stickers = &mut self.state.stickers;
                if let Some(favorites) = emojis.sticker_favorites {
                    stickers.discord_favorites = favorites;
                }
                if let Some(used) = emojis.stickers_used {
                    stickers.discord_used = used;
                }
            }
            Event::GifPicture { url, picture } => self.gif_picture_came(url, picture),
            Event::StickerPacks(result) => return self.sticker_packs_came(result),
            Event::KeptStickerPacks(packs) => return self.kept_sticker_packs_came(packs),
            Event::StickerPicture { url, picture } => self.sticker_picture_came(url, picture),
            Event::StickerSent { room, result } => self.sticker_sent(room, result),
            Event::Reactors {
                item,
                key,
                after,
                limit,
                result,
                ..
            } => self.reactors_came(item, key, after, limit, result),
            Event::Threads {
                room,
                query,
                tags,
                offset,
                result,
                starters,
            } => return self.threads_came(room, query, tags, offset, result, starters),
            Event::Posts { room, result } => return self.posts_came(room, result),
            Event::ThreadStarted { room, result } => return self.thread_started(room, result),
            Event::ForumPosted { room, result } => return self.forum_posted(room, result),
            Event::Found {
                place,
                query,
                sort,
                offset,
                result,
            } => self.found(place, query, sort, offset, result),
            Event::Topic { room, topic } => {
                if self.state.selected.as_ref() == Some(&room) {
                    self.state.topic = topic;
                }
            }
            Event::GroupChanged(result) => self.group_changed(result),
            Event::GroupIconRead(result) => self.group_icon_read(result),
            Event::GroupEdited(result) => self.group_edited(result),
            Event::DiscoverLoaded {
                category,
                query,
                offset,
                result,
            } => self.discover_loaded(category, query, offset, result),
            Event::ServerCreateIconRead(result) => self.server_create_icon_read(result),
            Event::ServerCreated(result) => return self.server_created(result),
            Event::VoiceRecordingProgress {
                room,
                duration_ms,
                levels,
            } => {
                if let Some(recording) = &mut self.state.voice_recording
                    && recording.room == room
                    && !recording.sending
                {
                    recording.duration_ms = duration_ms;
                    recording.levels = levels;
                }
            }
            Event::VoiceRecordingEnded(result) => match result {
                Ok(()) => self.state.voice_recording = None,
                Err(error) => {
                    self.state.voice_recording = None;
                    self.state.notice = Some(error);
                }
            },
            Event::InviteMade { room, result } => {
                let made = result.is_ok();
                self.invite_made(room.clone(), result);
                if made {
                    return self.invites_after(&room);
                }
            }
            Event::InviteSent { result, .. } => self.invite_sent(result),
            Event::InviteResolved { code, result } => return self.invite_resolved(code, result),
            Event::JoinCaptcha { code, page } => return self.join_captcha(code, page),
            Event::Captcha(Some(page)) => {
                self.state.notice = Some(CAPTCHA_NOTICE.into());
                return vec![Effect::OpenPage(page)];
            }
            Event::Captcha(None) => {
                if self.state.notice.as_deref() == Some(CAPTCHA_NOTICE) {
                    self.state.notice = None;
                }
            }
            Event::ServerJoined { code, result } => return self.server_joined(code, result),
            Event::ConnectedAppsLoaded(result) => self.connected_apps_loaded(result),
            Event::LinkedAccountChanged { kind, id, result } => {
                return self.linked_account_changed(kind, id, result);
            }
            Event::LinkAccountAt { kind, result } => return self.link_account_at(kind, result),
            Event::Deauthorized { id, result } => self.deauthorized(id, result),
            Event::OnboardingLoaded { server, result } => self.onboarding_loaded(server, result),
            Event::OnboardingSubmitted { server, result } => {
                self.onboarding_submitted(server, result);
            }
            Event::OAuthResolved { query, result } => return self.oauth_resolved(query, result),
            Event::OAuthAuthorized { query, result } => {
                return self.oauth_authorized(query, result);
            }
            Event::EventResolved { event, result } => return self.event_resolved(event, result),
            Event::EventInterestSet {
                event,
                interested,
                result,
            } => return self.event_interest_set(event, interested, result),
            Event::GiftResolved { code, result } => return self.gift_resolved(code, result),
            Event::GiftRedeemed { code, result } => return self.gift_redeemed(code, result),
            Event::CallRegions(regions) => self.state.call_regions = Some(regions),
            Event::ChannelLoaded { room, result } => self.channel_settings_loaded(&room, result),
            Event::ChannelSaved(result) => {
                if !self.channel_settings_saved(&result) {
                    return self.channel_saved(result);
                }
            }
            Event::OverwritesChanged { room, result } => self.overwrites_changed(room, result),
            Event::OverwriteNames { room, members } => self.overwrite_names(room, members),
            Event::Left { place, result } => self.left(place, result),
            Event::ServerPrivacySaved { server, result } => {
                self.server_privacy_saved(server, result);
            }
            Event::ServerDeleted { server, result } => self.server_deleted(server, result),
            Event::ServerTransferred { server, result } => self.server_transferred(server, result),
            Event::ServerPincodeSent { server, result } => self.server_pincode_sent(server, result),
            Event::OwnProfile { server, result } => return self.own_profile_loaded(server, result),
            Event::ProfilePicture { kind, path, result } => {
                self.profile_picture_read(kind, path, result);
            }
            Event::ProfileSaved { server, result } => return self.profile_saved(server, result),
            Event::UsernameChanged(result) => self.username_changed(result),
            Event::MfaRequired { id, methods } => return self.mfa_required(id, methods),
            Event::MfaFinished { id, result } => return self.mfa_finished(id, result),
            Event::MfaTexted { id, result } => self.mfa_texted(id, result),
            Event::ServerSettingsLoaded {
                server,
                section,
                result,
            } => self.server_settings_loaded(server, section, result),
            Event::ServerPicture { kind, path, result } => {
                self.server_picture_read(kind, path, result);
            }
            Event::ServerSettingsChanged { server, settings } => {
                self.server_settings_changed(server, *settings);
            }
            Event::ServerSettingsSaved { server, result } => {
                self.server_settings_saved(server, result);
            }
            Event::ServerSettingsExtraDone { server, result } => {
                self.server_settings_extra_done(server, result);
            }
            Event::ServerRoleChanged { server, role } => {
                self.server_role_changed(server, Some(*role), None);
            }
            Event::ServerRoleDeleted { server, role } => {
                self.server_role_changed(server, None, Some(role));
            }
            Event::BansLoaded {
                server,
                searched,
                result,
            } => self.bans_loaded(server, searched, result),
            Event::Unbanned {
                server,
                user,
                result,
            } => self.unbanned(server, user, result),
            Event::AuditLogLoaded {
                server,
                query,
                result,
            } => self.audit_log_loaded(server, query, result),
            Event::MembersFound {
                server,
                query,
                result,
            } => return self.members_found(server, query, result),
            Event::MembersIndexing { server, query } => self.members_indexing(server, query),
            Event::InvitesLoaded { server, result } => self.invites_loaded(server, result),
            Event::InviteRevoked {
                server,
                code,
                result,
            } => self.invite_revoked(server, code, result),
            Event::ServerPaused { server, result } => self.server_paused(server, result),
            Event::ServerPreview { server, result } => self.show_server_preview(server, result),
            Event::TagServer { server, result } => self.show_tag_server(server, result),
            Event::EmojisChanged {
                server,
                upload,
                result,
                emojis,
            } => self.emojis_changed(server, upload, result, emojis),
            Event::StickersChanged {
                server,
                form,
                result,
                stickers,
            } => self.stickers_changed(server, form, result, stickers),
            Event::ServerStickers { server, stickers } => self.server_stickers(server, stickers),
            Event::SoundboardChanged {
                server,
                form,
                result,
                sounds,
            } => self.soundboard_changed(server, form, result, sounds),
            Event::ServerSoundFile { path, result } => self.server_sound_file(path, result),
            Event::ServerBan {
                server,
                ban,
                banned,
            } => self.server_ban(server, *ban, banned),
            Event::RoleHolders {
                server,
                role,
                result,
            } => self.role_holders(server, role, result),
            Event::RoleCount {
                server,
                role,
                count,
            } => self.role_count(&server, &role, count),
            Event::RoleCandidates {
                server,
                query,
                members,
            } => {
                if !self.overwrite_candidates(&server, &query, &members) {
                    self.role_candidates(server, query, members);
                }
            }
            Event::FriendAdded(outcome) => {
                if let Some(dialog) = &mut self.state.add_friend {
                    dialog.sending = false;
                    dialog.outcome = Some(outcome);
                }
            }
            Event::DiscordUnlinked => return self.forget_discord(),
            Event::DiscordSwitched => return self.switched_discord(),
            Event::DiscordAccounts { accounts, active } => {
                // An account no longer linked takes its drafts with it; the
                // active one's come back.
                self.discord_composers
                    .retain(|id, _| accounts.iter().any(|account| account.id == *id));
                if let Some(kept) = self.discord_composers.remove(&active) {
                    self.state.drafts.extend(kept.drafts);
                    self.state.compose.extend(kept.replies);
                    self.state.staged.extend(kept.files);
                }
                self.state.discord_accounts = accounts;
                self.state.discord_active = active;
                // The list is what was stored, which may not have the connected
                // account's name yet.
                #[cfg(feature = "discord")]
                let own = self.discord.as_deref().and_then(|snapshot| {
                    let account = snapshot.account.as_ref()?;
                    Some((
                        account.username.clone(),
                        account.name.clone(),
                        account.avatar.clone(),
                    ))
                });
                #[cfg(feature = "discord")]
                if let Some((username, name, avatar)) = own {
                    self.describe_active_account(&username, &name, &avatar);
                }
                if self.state.discord_accounts.is_empty() {
                    self.state.manage_accounts = None;
                }
            }
            Event::DiscordSessionKept => self.state.discord_session_kept = true,
            Event::Note { user, result } => {
                if let Ok(note) = &result {
                    for view in [&mut self.state.profile, &mut self.state.panel_profile]
                        .into_iter()
                        .flatten()
                        .filter(|view| view.profile.id == user && view.profile.note != *note)
                        .map(Arc::make_mut)
                    {
                        view.profile.note.clone_from(note);
                    }
                }
                if let Some(dialog) = self
                    .state
                    .person_dialog
                    .as_mut()
                    .filter(|dialog| dialog.user == user && dialog.ask == PersonAsk::Note)
                {
                    match result {
                        Ok(note) => dialog.text = Some(note),
                        Err(error) => {
                            dialog.text = Some(String::new());
                            dialog.error = Some(format!("Couldn't load your note: {error}"));
                        }
                    }
                }
            }
            Event::PersonSaved(result) => {
                if let Some(dialog) = &mut self.state.person_dialog {
                    match result {
                        // Members shows the change.
                        Ok(()) => {
                            self.state.person_dialog = None;
                            return self.members_again();
                        }
                        Err(error) => {
                            dialog.saving = false;
                            dialog.error = Some(error);
                        }
                    }
                } else if let Err(error) = result {
                    // Remove From Group asks nothing first, so has no dialog
                    // to show its failure in.
                    self.state.notice = Some(error);
                }
            }
            Event::CustomStatusSet(Ok(())) => {
                self.state.status_editor = None;
            }
            Event::ChannelFavorited(result) => {
                if let Err(error) = result {
                    self.state.notice = Some(format!("Couldn't save your Favorites: {error}"));
                }
            }
            Event::ServerFiled(result) => {
                if let Err(error) = result {
                    self.state.notice = Some(format!("Couldn't save your server folders: {error}"));
                }
            }
            Event::StatusSet(result) => {
                if let Err(error) = result {
                    self.state.notice = Some(format!("Couldn't change your status: {error}"));
                }
            }
            Event::SoundboardVolumeSet(Err(error)) => {
                self.state.notice = Some(format!("Couldn't change the soundboard volume: {error}"));
            }
            Event::JoinSoundSet(Err(error)) => {
                self.state.notice = Some(format!("Couldn't change your entrance sound: {error}"));
            }
            Event::SoundboardVolumeSet(Ok(())) | Event::JoinSoundSet(Ok(())) => {}
            Event::SoundCatalog(result) => match result {
                Ok(groups) => {
                    // The sounds' custom emoji, for the chooser.
                    let pictures = groups
                        .iter()
                        .flat_map(|group| &group.sounds)
                        .filter_map(|sound| sound.picture.clone())
                        .collect();
                    self.state.sound_catalog = Some(groups);
                    return self.load_pictures(pictures);
                }
                Err(error) => {
                    self.state.notice =
                        Some(format!("Couldn't list the soundboard's sounds: {error}"));
                }
            },
            Event::ShowGameSet(result) => {
                if let Err(error) = result {
                    self.state.discord_show_game = !self.state.discord_show_game;
                    self.state.notice = Some(format!(
                        "Couldn't change sharing the game you play: {error}"
                    ));
                }
            }
            Event::CustomStatusSet(Err(error)) => {
                if let Some(editor) = &mut self.state.status_editor {
                    editor.saving = false;
                    editor.error = Some(error);
                }
            }
            Event::DmStarted(Err(error)) => {
                if let Some(new_dm) = &mut self.state.new_dm {
                    new_dm.starting = false;
                    new_dm.error = Some(error);
                } else if std::mem::take(&mut self.starting_dm) {
                    self.pending_call = false;
                    self.pending_message = None;
                    self.state.notice = Some(error);
                }
            }
            Event::RoleMembers {
                room,
                role,
                name,
                color,
                members,
            } => {
                if self.state.selected.as_ref() == Some(&room)
                    && let Some(view) = self.state.role.as_mut().filter(|view| view.id == role)
                {
                    view.name = name;
                    view.color = color;
                    view.members = Some(members);
                }
            }
            Event::MentionGroups { room, groups } => {
                if self.state.selected.as_ref() == Some(&room) {
                    self.state.mention_groups = groups;
                }
            }
            Event::MemberMatches {
                room,
                query,
                members,
            } => {
                self.select_member_matches(&room, &query, &members);
                if self.state.selected.as_ref() == Some(&room) {
                    for member in members {
                        if !self
                            .state
                            .found_members
                            .iter()
                            .any(|known| known.id == member.id)
                        {
                            self.state.found_members.push(member);
                        }
                    }
                }
            }
            Event::HistoryLoaded {
                room,
                direction,
                history,
            } => {
                if self
                    .state
                    .aside
                    .as_ref()
                    .is_some_and(|aside| aside.room == room)
                {
                    self.aside_history(direction, history);
                } else if self.state.selected.as_ref() == Some(&room) {
                    return self.history_loaded(direction, history);
                }
            }
            Event::SendResult { room, body, result } => {
                if self.state.sending.as_ref() == Some(&room) {
                    self.state.sending = None;
                }
                let sent = self.sent_draft.take().unwrap_or(SentDraft::Visible(body));
                let files = std::mem::take(&mut self.sent_files);
                let reply = self.sent_reply.take();
                match result {
                    Ok(()) => {
                        self.slowmode_starts(&room);
                        if matches!(sent, SentDraft::Visible(ref text) if self.state.drafts.get(&room) == Some(text))
                        {
                            self.state.drafts.remove(&room);
                        }
                        if let Some(staged) = self.state.staged.get_mut(&room) {
                            staged.retain(|file| !files.contains(&file.path));
                        }
                        if matches!(self.state.compose.get(&room), Some(Compose::Reply { item, .. }) if Some(item) == reply.as_ref())
                        {
                            self.state.compose.remove(&room);
                        }
                        self.state.notice = None;
                    }
                    Err(error) => {
                        #[cfg(feature = "plugins")]
                        if let SentDraft::Cleared(text) = sent
                            && self.state.drafts.get(&room).is_none_or(String::is_empty)
                        {
                            self.state.drafts.insert(room, text);
                        }
                        self.state.notice = Some(error.into());
                    }
                }
            }
            Event::EditResult { room, item, result } => {
                if self.state.sending.as_ref() == Some(&room) {
                    self.state.sending = None;
                }
                match result {
                    Ok(()) => {
                        if self
                            .state
                            .edit
                            .as_ref()
                            .is_some_and(|edit| edit.room == room && edit.item == item)
                        {
                            self.state.edit = None;
                        }
                        self.state.notice = None;
                    }
                    Err(error) => self.state.notice = Some(error),
                }
            }
            Event::Forwarded {
                request,
                room,
                result,
            } => self.forwarded(request, room, result),
            Event::PollPosted { room, result } => self.poll_posted(room, result),
            Event::Draft { room, body } => {
                // Text typed since opening the room wins over the saved draft.
                if self.state.drafts.get(&room).is_none_or(String::is_empty)
                    && !self.state.compose.contains_key(&room)
                {
                    self.state.drafts.insert(room, body);
                }
            }
            Event::Saved { room, name, result } => {
                if self.state.selected.as_ref() == Some(&room) {
                    self.state.notice = Some(match result {
                        Ok(()) => format!("Saved {name}."),
                        Err(error) => error.into(),
                    });
                }
            }
            // Asked for just now, from the conversation or the thread beside it.
            Event::Copied(picture) => match picture {
                Ok(picture) => return vec![Effect::CopyPicture(picture)],
                Err(error) => self.state.notice = Some(error.into()),
            },
            Event::Trust { trusted, error } => {
                self.state.busy = false;
                self.state.trusted = trusted;
                self.state.notice = error.map(str::to_owned).or_else(|| {
                    (!trusted).then(|| "This device is still unverified. Verify it in another client or enter your recovery key.".into())
                });
            }
            Event::Sync(online) => self.state.online = online,
            Event::Error(error) => {
                self.state.busy = false;
                self.state.notice = Some(error);
            }
            // The plugin system tells the application what a hook answered and
            // what a tap saw here, on the path every other event takes.
            #[cfg(feature = "plugins")]
            Event::Plugin(news) => return self.plugins_news_watched(news),
            #[cfg(feature = "plugins")]
            Event::PluginAnswered {
                plugin,
                call,
                answer,
            } => self.plugins_answered(&plugin, call, answer),
            #[cfg(feature = "plugins")]
            Event::PluginRate { plugin, note } => self.plugins_rate(&plugin, &note),
            #[cfg(feature = "plugins")]
            Event::SpotifyShared(now) => self.plugins_spotify_shared(now),
            Event::LoggedOut => {
                // Signing out stops the helper too: what it was granted names
                // the account, and the state reset takes the plugin system
                // with it. A plugin runs again once Icebreak reopens plugins.
                #[cfg(feature = "plugins")]
                if let Some(mut plugins) = self.state.plugins.take() {
                    plugins.shutdown();
                }
                self.reset();
            }
        }
        vec![]
    }

    fn start(&mut self, start: chat::Start) -> Vec<Effect> {
        self.state.busy = true;
        self.state.notice = Some(if cfg!(feature = "matrix") {
            "Connecting to Matrix...".into()
        } else {
            "Connecting to Discord...".into()
        });
        vec![Effect::Start(start)]
    }
}
