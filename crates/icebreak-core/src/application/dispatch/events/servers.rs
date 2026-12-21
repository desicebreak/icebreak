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
            _ => unreachable!("the `match` in `mod.rs` sends only this group's events here"),
        }
        vec![]
    }
}
