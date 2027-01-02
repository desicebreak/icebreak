//! The `Event`s for groups, invites, joining, linked apps, channels, server settings and roles: arms of the `match` in `mod.rs`, which sends this file only its own.

use crate::application::prelude::*;
use icebreak_app_account::prelude::*;
use icebreak_app_admin::prelude::*;
use icebreak_app_state::state::prelude::*;

/// The arms of the `match` in `mod.rs` for groups, invites, joining, linked apps, channels, server settings and roles. It sends this only the [`Event`]s of this group.
pub(super) trait EventsServers {
    fn events_servers(&mut self, event: Event) -> Vec<Effect>;
}

impl EventsServers for Application {
    fn events_servers(&mut self, event: Event) -> Vec<Effect> {
        match event {
            Event::People(PeopleEvent::GroupChanged(result)) => self.group_changed(result),
            Event::People(PeopleEvent::GroupIconRead(result)) => self.group_icon_read(result),
            Event::People(PeopleEvent::GroupEdited(result)) => self.group_edited(result),
            Event::Server(ServerEvent::DiscoverLoaded {
                category,
                query,
                offset,
                result,
            }) => self.discover_loaded(category, query, offset, result),
            Event::Server(ServerEvent::ServerCreateIconRead(result)) => {
                self.server_create_icon_read(result);
            }
            Event::Server(ServerEvent::ServerCreated(result)) => {
                return self.server_created(result);
            }
            Event::Media(MediaEvent::VoiceRecordingProgress {
                room,
                duration_ms,
                levels,
            }) => {
                if let Some(recording) = &mut self.state.voice_recording
                    && recording.room == room
                    && !recording.sending
                {
                    recording.duration_ms = duration_ms;
                    recording.levels = levels;
                }
            }
            Event::Media(MediaEvent::VoiceRecordingEnded(result)) => match result {
                Ok(()) => self.state.voice_recording = None,
                Err(error) => {
                    self.state.voice_recording = None;
                    self.state.show_error(error);
                }
            },
            Event::Server(ServerEvent::InviteMade { room, result }) => {
                let made = result.is_ok();
                self.invite_made(room.clone(), result);
                if made {
                    return self.invites_after(&room);
                }
            }
            Event::Server(ServerEvent::InviteSent { user, result, .. }) => {
                self.invite_sent(&user, result);
            }
            Event::Server(ServerEvent::InviteResolved { code, result }) => {
                return self.invite_resolved(code, result);
            }
            Event::Server(ServerEvent::JoinCaptcha { code, page }) => {
                return self.join_captcha(code, page);
            }
            Event::Account(_, AccountEvent::Captcha(Some(page))) => {
                self.state.show_error(CAPTCHA_NOTICE);
                return vec![Effect::OpenPage(page)];
            }
            Event::Account(_, AccountEvent::Captcha(None)) => {
                if self.state.notice.as_deref() == Some(CAPTCHA_NOTICE) {
                    self.state.notice = None;
                }
            }
            Event::Server(ServerEvent::ServerJoined { code, result }) => {
                return self.server_joined(code, result);
            }
            Event::Apps(AppsEvent::ConnectedAppsLoaded(result)) => {
                self.connected_apps_loaded(result);
            }
            Event::Apps(AppsEvent::LinkedAccountChanged { kind, id, result }) => {
                return self.linked_account_changed(kind, id, result);
            }
            Event::Apps(AppsEvent::LinkAccountAt { kind, result }) => {
                return self.link_account_at(kind, result);
            }
            Event::Apps(AppsEvent::Deauthorized { id, result }) => self.deauthorized(id, result),
            Event::Server(ServerEvent::OnboardingLoaded { server, result }) => {
                self.onboarding_loaded(server, result);
            }
            Event::Server(ServerEvent::OnboardingSubmitted { server, result }) => {
                self.onboarding_submitted(server, result);
            }
            Event::Apps(AppsEvent::OAuthResolved { query, result }) => {
                return self.oauth_resolved(query, result);
            }
            Event::Apps(AppsEvent::OAuthAuthorized { query, result }) => {
                return self.oauth_authorized(query, result);
            }
            Event::Server(ServerEvent::EventResolved { event, result }) => {
                return self.event_resolved(event, result);
            }
            Event::Server(ServerEvent::EventInterestSet {
                event,
                interested,
                result,
            }) => return self.event_interest_set(event, interested, result),
            Event::Account(_, AccountEvent::GiftResolved { code, result }) => {
                return self.gift_resolved(code, result);
            }
            Event::Account(_, AccountEvent::GiftRedeemed { code, result }) => {
                return self.gift_redeemed(code, result);
            }
            Event::Room(RoomEvent::CallRegions(regions)) => self.state.call_regions = Some(regions),
            Event::Server(ServerEvent::ChannelLoaded { room, result }) => {
                self.channel_settings_loaded(&room, result);
            }
            Event::Server(ServerEvent::ChannelSaved(result)) => {
                if !self.channel_settings_saved(&result) {
                    return self.channel_saved(result);
                }
            }
            Event::Server(ServerEvent::OverwritesChanged { room, result }) => {
                self.overwrites_changed(room, result);
            }
            Event::Server(ServerEvent::OverwriteNames { room, members }) => {
                self.overwrite_names(room, members);
            }
            Event::Server(ServerEvent::Left { place, result }) => self.left(place, result),
            Event::Server(ServerEvent::ChannelScores(scores)) => {
                self.state.channel_scores = scores;
                // The sidebar suggests by them.
                self.state.list_changes += 1;
            }
            Event::Server(ServerEvent::EventCreated { server, result }) => {
                self.event_created(&server, result);
            }
            Event::Server(ServerEvent::ServerPrivacySaved { server, result }) => {
                self.server_privacy_saved(server, result);
            }
            Event::Server(ServerEvent::ServerDeleted { server, result }) => {
                self.server_deleted(server, result);
            }
            Event::Server(ServerEvent::ServerTransferred { server, result }) => {
                self.server_transferred(server, result);
            }
            Event::Server(ServerEvent::ServerPincodeSent { server, result }) => {
                self.server_pincode_sent(server, result);
            }
            Event::Account(_, AccountEvent::OwnProfile { server, result }) => {
                return self.own_profile_loaded(server, result.map(|profile| *profile));
            }
            Event::Account(_, AccountEvent::ProfilePicture { kind, path, result }) => {
                self.profile_picture_read(kind, path, result);
            }
            Event::Account(_, AccountEvent::ProfileSaved { server, result }) => {
                return self.profile_saved(server, result);
            }
            Event::Account(_, AccountEvent::UsernameChanged(result)) => {
                self.username_changed(result);
            }
            Event::Account(_, AccountEvent::MfaRequired { id, methods }) => {
                return self.mfa_required(id, methods);
            }
            Event::Account(_, AccountEvent::MfaFinished { id, result }) => {
                return self.mfa_finished(id, result);
            }
            Event::Account(_, AccountEvent::MfaTexted { id, result }) => {
                self.mfa_texted(id, result);
            }
            Event::Server(ServerEvent::ServerSettingsLoaded {
                server,
                section,
                result,
            }) => self.server_settings_loaded(server, section, result),
            Event::Server(ServerEvent::ServerGames { server, top, games }) => {
                self.server_games(&server, top, games);
            }
            Event::Server(ServerEvent::ServerGamesFound {
                server,
                query,
                result,
                whole,
            }) => self.server_games_found(&server, &query, result, whole),
            Event::Server(ServerEvent::ServerPicture { kind, path, result }) => {
                return self.server_picture_read(kind, path, result);
            }
            Event::Server(ServerEvent::ServerSettingsChanged { server, settings }) => {
                self.server_settings_changed(server, *settings);
            }
            Event::Server(ServerEvent::ServerSettingsSaved { server, result }) => {
                self.server_settings_saved(server, result);
            }
            Event::Server(ServerEvent::ServerSettingsExtraDone { server, result }) => {
                self.server_settings_extra_done(server, result);
            }
            Event::Server(ServerEvent::ServerRoleChanged { server, role }) => {
                self.server_role_changed(server, Some(*role), None);
            }
            Event::Server(ServerEvent::ServerRoleDeleted { server, role }) => {
                self.server_role_changed(server, None, Some(role));
            }
            Event::Server(ServerEvent::BansLoaded {
                server,
                searched,
                result,
            }) => self.bans_loaded(server, searched, result),
            Event::Server(ServerEvent::Unbanned {
                server,
                user,
                result,
            }) => self.unbanned(server, user, result),
            Event::Server(ServerEvent::BanTraced {
                server,
                user,
                found,
            }) => self.ban_traced(server, user, found),
            Event::Server(ServerEvent::AuditLogLoaded {
                server,
                query,
                result,
            }) => self.audit_log_loaded(server, query, result),
            Event::Server(ServerEvent::MembersFound {
                server,
                query,
                result,
            }) => return self.members_found(server, query, result),
            Event::Server(ServerEvent::MembersDone {
                server,
                action,
                result,
            }) => return self.members_done(server, action, result),
            Event::Server(ServerEvent::MembersIndexing { server, query }) => {
                self.members_indexing(server, query);
            }
            Event::Server(ServerEvent::InvitesLoaded { server, result }) => {
                self.invites_loaded(server, result);
            }
            Event::Server(ServerEvent::InviteRevoked {
                server,
                code,
                result,
            }) => self.invite_revoked(server, code, result),
            Event::Server(ServerEvent::ServerPaused { server, result }) => {
                self.server_paused(server, result);
            }
            Event::Server(ServerEvent::ServerPreview { server, result }) => {
                self.show_server_preview(server, result);
            }
            Event::Server(ServerEvent::TagServer { server, result }) => {
                self.show_tag_server(server, result);
            }
            Event::Server(ServerEvent::EmojisChanged {
                server,
                upload,
                result,
                emojis,
            }) => return self.emojis_changed(server, upload, result, emojis),
            Event::Server(ServerEvent::StickersChanged {
                server,
                form,
                result,
                stickers,
            }) => self.stickers_changed(server, form, result, stickers),
            Event::Server(ServerEvent::ServerStickers { server, stickers }) => {
                self.server_stickers(server, stickers);
            }
            Event::Server(ServerEvent::SoundboardChanged {
                server,
                form,
                result,
                sounds,
            }) => self.soundboard_changed(server, form, result, sounds),
            Event::Server(ServerEvent::ServerSoundFile { path, result }) => {
                self.server_sound_file(path, result);
            }
            Event::Server(ServerEvent::ServerBan {
                server,
                ban,
                banned,
            }) => self.server_ban(server, *ban, banned),
            Event::Server(ServerEvent::RoleHolders {
                server,
                role,
                result,
            }) => self.role_holders(server, role, result),
            Event::Server(ServerEvent::RoleCount {
                server,
                role,
                count,
            }) => self.role_count(&server, &role, count),
            Event::Server(ServerEvent::RoleCandidates {
                server,
                query,
                members,
            }) => {
                if !self.overwrite_candidates(&server, &query, &members) {
                    self.role_candidates(server, query, members);
                }
            }
            _ => unreachable!("the `match` in `mod.rs` sends only this group's events here"),
        }
        vec![]
    }
}
