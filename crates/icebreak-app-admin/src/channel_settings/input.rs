//! What the person does on a channel's settings pages.

use super::*;

#[doc(hidden)]
pub trait ChannelSettingsInputActions {
    fn channel_input(&mut self, input: ChannelInput) -> Vec<Effect>;
}
impl ChannelSettingsInputActions for Application {
    fn channel_input(&mut self, input: ChannelInput) -> Vec<Effect> {
        let Some(room) = self
            .state
            .channel_settings
            .as_ref()
            .map(|screen| screen.room.clone())
        else {
            return vec![];
        };
        if input == ChannelInput::Delete {
            return self.delete_from_channel_settings(room);
        }
        let sections = self.channel_sections(&room);
        let rules = self.overwrite_rules(&room);
        let synced = self.synced(&room);
        let category = self.category_of(&room);
        let category_overwrites = category
            .as_deref()
            .and_then(|category| self.snapshot_overwrites(category));
        // Discord's client refuses a change that would take a permission
        // from this account in the channel, unless it has every one.
        let refusal = match &input {
            ChannelInput::Set(bit, state) if !rules.all => {
                self.state.channel_settings.as_ref().and_then(|screen| {
                    let page = &screen.permissions;
                    let changed = page.with(&page.shown(), *bit, *state);
                    let mut draft = page.draft();
                    draft.retain(|known| known.id != changed.id);
                    draft.push(changed);
                    (!self.keeps(&room, &draft, *bit)).then(|| page.selected.clone())
                })
            }
            _ => None,
        };
        let refused_name = refusal.map(|id| {
            let shown = self
                .state
                .channel_settings
                .as_ref()
                .map(|screen| screen.permissions.shown())
                .unwrap_or(ChannelOverwrite {
                    id,
                    ..Default::default()
                });
            self.overwrite_name(&room, &shown)
        });
        let Some(screen) = self.state.channel_settings.as_mut() else {
            return vec![];
        };
        let changed = screen.changed();
        let command = |change: OverwriteChange| {
            vec![Effect::Backend(Command::Discord(
                DiscordCommand::ChangeOverwrites {
                    room: room.clone(),
                    change,
                },
            ))]
        };
        let editable = !screen.saving && sections.contains(&ChannelSection::Permissions);
        match input {
            ChannelInput::Section(section) => {
                if section == screen.section || !sections.contains(&section) {
                    return vec![];
                }
                if changed || screen.saving {
                    screen.nudge = screen.nudge.wrapping_add(1);
                    return vec![];
                }
                screen.region_picker = false;
                screen.section = section;
                screen.error = None;
            }
            ChannelInput::Name(text) => {
                if let Some((_, draft)) = &mut screen.overview {
                    draft.name = text;
                }
            }
            ChannelInput::Topic(text) => {
                if let Some((_, draft)) = &mut screen.overview {
                    draft.topic = text;
                }
            }
            ChannelInput::Slowmode(seconds) => {
                if let Some((_, draft)) = &mut screen.overview
                    && SLOWMODES.contains(&seconds)
                {
                    draft.slowmode = seconds;
                }
            }
            ChannelInput::Nsfw(on) => {
                if let Some((_, draft)) = &mut screen.overview {
                    draft.nsfw = on;
                }
            }
            ChannelInput::ToggleRegionPicker => {
                if !screen.saving && screen.region_override {
                    screen.region_picker = !screen.region_picker;
                }
            }
            ChannelInput::Region(region) => {
                screen.region_picker = false;
                if !screen.saving
                    && screen.region_override
                    && sections.contains(&ChannelSection::Overview)
                    && let Some((_, draft)) = &mut screen.overview
                    && region
                        .as_ref()
                        .is_none_or(|id| draft.voice_regions.iter().any(|known| known.id == *id))
                {
                    draft.rtc_region = region;
                }
            }
            ChannelInput::Select(id) => {
                let page = &mut screen.permissions;
                if page.draft().iter().any(|known| known.id == id) || id == page.everyone {
                    page.selected = id;
                }
            }
            ChannelInput::Set(bit, state) => {
                if !editable || rules.locked(bit) {
                    return vec![];
                }
                if let Some(name) = refused_name {
                    screen.permissions.confirm = Some(OverwriteConfirm::DenySelf(name));
                    return vec![];
                }
                let page = &mut screen.permissions;
                let changed = page.with(&page.shown(), bit, state);
                page.edit(changed);
            }
            ChannelInput::Private(on) => {
                let access = match screen.kind {
                    ChannelKind::Voice => VIEW_CHANNEL | CONNECT,
                    _ => VIEW_CHANNEL,
                };
                let locked = (0..64).any(|bit| access & (1 << bit) != 0 && rules.locked(bit));
                if !editable || locked {
                    return vec![];
                }
                screen.permissions.make_private(on, access, &rules);
            }
            ChannelInput::Adding(open) => {
                if open && !editable {
                    return vec![];
                }
                screen.permissions.adding = open.then(Default::default);
            }
            ChannelInput::FindMembers(query) => {
                let Some(adding) = &mut screen.permissions.adding else {
                    return vec![];
                };
                adding.query.clone_from(&query);
                adding.found.clear();
                if query.trim().is_empty() {
                    return vec![];
                }
                return vec![Effect::Backend(Command::Discord(
                    DiscordCommand::RoleAction {
                        server: screen.server.clone(),
                        action: icebreak_app_state::chat::RoleAction::FindMembers(query),
                    },
                ))];
            }
            ChannelInput::Add(id, member) => {
                let page = &mut screen.permissions;
                if !editable
                    || page.adding.is_none()
                    || page.draft().iter().any(|known| known.id == id)
                {
                    return vec![];
                }
                let overwrite = ChannelOverwrite {
                    id: id.clone(),
                    member: member.is_some(),
                    ..Default::default()
                };
                if let Some(member) = member
                    && !page.names.iter().any(|known| known.id == member.id)
                {
                    page.names.push(member);
                }
                page.adding = None;
                page.pending = Some(OverwriteChange::Put(vec![overwrite.clone()]));
                page.selected = id;
                screen.saving = true;
                screen.error = None;
                return command(OverwriteChange::Put(vec![overwrite]));
            }
            ChannelInput::Remove => {
                let page = &mut screen.permissions;
                if editable && page.selected != page.everyone && page.has(&page.selected) {
                    page.confirm = Some(OverwriteConfirm::Remove(page.selected.clone()));
                }
            }
            ChannelInput::Sync => {
                if editable && !synced && category_overwrites.is_some() {
                    screen.permissions.confirm = Some(OverwriteConfirm::Sync);
                }
            }
            ChannelInput::Cancel => screen.permissions.confirm = None,
            ChannelInput::Confirm => {
                // Asked before Discord went away: it waits for Discord.
                if !sections.contains(&ChannelSection::Permissions) {
                    return vec![];
                }
                let confirm = screen.permissions.confirm.take();
                let change = match confirm {
                    Some(OverwriteConfirm::Remove(id)) => OverwriteChange::Delete(id),
                    Some(OverwriteConfirm::Sync) => {
                        let mut theirs = category_overwrites.unwrap_or_default();
                        let everyone = screen.permissions.everyone.clone();
                        if !theirs
                            .iter()
                            .any(|known| !known.member && known.id == everyone)
                        {
                            theirs.push(ChannelOverwrite {
                                id: everyone,
                                ..Default::default()
                            });
                        }
                        OverwriteChange::Sync(theirs)
                    }
                    Some(OverwriteConfirm::DenySelf(_)) | None => return vec![],
                };
                if changed || screen.saving {
                    screen.nudge = screen.nudge.wrapping_add(1);
                    return vec![];
                }
                screen.permissions.pending = Some(change.clone());
                screen.saving = true;
                screen.error = None;
                return command(change);
            }
            ChannelInput::Undo => {
                if screen.saving {
                    return vec![];
                }
                if let Some((original, draft)) = &mut screen.overview {
                    *draft = original.clone();
                }
                screen.permissions.undo();
                screen.error = None;
            }
            ChannelInput::Save => return self.save_channel_settings(),
            ChannelInput::Close => {
                if changed || screen.saving {
                    screen.nudge = screen.nudge.wrapping_add(1);
                    return vec![];
                }
                self.state.channel_settings = None;
            }
            ChannelInput::Delete => {}
        }
        vec![]
    }
}
