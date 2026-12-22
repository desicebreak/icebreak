//! The `Action`s for selects, modals, commands, discovery, connected apps and onboarding: arms of the `match` in `mod.rs`, which sends this file only its own.

use icebreak_app_account::prelude::*;
#[cfg(feature = "plugins")]
use icebreak_app_plugins::prelude::*;
use icebreak_app_state::state::prelude::*;

/// The arms of the `match` in `mod.rs` for selects, modals, commands, discovery, connected apps and onboarding. It takes this group's [`OverlayAction`]s.
pub(super) trait ActionsOverlays {
    fn actions_overlays(&mut self, action: OverlayAction) -> Vec<Effect>;
}

impl ActionsOverlays for Application {
    fn actions_overlays(&mut self, action: OverlayAction) -> Vec<Effect> {
        match action {
            OverlayAction::UseButton { item, custom_id } => self.use_button(item, custom_id),
            OverlayAction::OpenSelect { item, custom_id } => self.open_select(item, custom_id),
            OverlayAction::OpenModalSelect(index) => self.open_modal_select(index),
            OverlayAction::ToggleSelect(index) => self.toggle_select(index),
            OverlayAction::SearchSelect(query) => self.search_select(query),
            OverlayAction::SubmitSelect => self.submit_select(),
            OverlayAction::CloseSelect => self.close_select(),
            OverlayAction::SetModalField { index, value } => self.set_modal_field(index, value),
            OverlayAction::AddModalFiles { index, files } => self.add_modal_files(index, files),
            OverlayAction::RemoveModalFile { index, file } => self.remove_modal_file(index, file),
            OverlayAction::SubmitModal => self.submit_modal(),
            OverlayAction::SlashQuery(_)
            | OverlayAction::PickCommand(_)
            | OverlayAction::WriteCommand { .. }
            | OverlayAction::SetCommandOption { .. }
            | OverlayAction::RunAppCommand { .. }
            | OverlayAction::AskAppCommands
            | OverlayAction::FocusCommandOption(_)
            | OverlayAction::CloseCommand(_) => self.command_action(action),
            OverlayAction::DismissEphemeral(item) => self.dismiss_ephemeral(item),
            OverlayAction::CloseModal => {
                // A form being sent stays until Discord answers.
                if self
                    .state
                    .interaction_modal
                    .as_ref()
                    .is_none_or(|modal| modal.nonce.is_none())
                {
                    self.state.interaction_modal = None;
                }
                vec![]
            }
            // The preview has no backend to tell, and its messages are all
            // there.
            // The preview has no backend to tell what is on screen, and its
            // plugins still draw over the sample conversation: a decoration and
            // a code block's colours are asked for the rows in view there too.
            OverlayAction::VisibleMessages { room, items, .. } if self.state.preview => {
                #[cfg(feature = "plugins")]
                if self.state.selected.as_ref() == Some(&room) && self.visible_messages != items {
                    self.visible_messages.clone_from(&items);
                    self.plugins_decorate_visible(&room, &items);
                    self.plugins_colour_code_visible(&room, &items);
                }
                #[cfg(not(feature = "plugins"))]
                let _ = (room, items);
                vec![]
            }
            OverlayAction::VisibleMessages {
                room,
                items,
                at_end,
            } if self
                .state
                .aside
                .as_ref()
                .is_some_and(|aside| aside.room == room) =>
            {
                self.aside_latest_visible = if at_end { items.last().cloned() } else { None };
                let mut effects = self.mark_aside_read();
                if self.aside_visible != items {
                    self.aside_visible.clone_from(&items);
                    effects.push(Effect::Backend(Command::Room(
                        RoomCommand::VisibleMessages {
                            room,
                            items,
                            at_end,
                        },
                    )));
                }
                effects
            }
            OverlayAction::VisibleMessages {
                room,
                items,
                at_end,
            } => {
                if self.state.selected.as_ref() != Some(&room) || self.visible_messages == items {
                    return vec![];
                }
                self.visible_messages.clone_from(&items);
                self.pictured_timeline = Arc::new(Vec::new());
                // A plugin that draws under messages is asked about the rows on
                // screen and no others, so a long channel costs what a screen
                // costs. The same pass asks a plugin that colours code blocks
                // about the fences in those rows.
                #[cfg(feature = "plugins")]
                self.plugins_decorate_visible(&room, &items);
                #[cfg(feature = "plugins")]
                self.plugins_colour_code_visible(&room, &items);
                vec![Effect::Backend(Command::Room(
                    RoomCommand::VisibleMessages {
                        room,
                        items,
                        at_end,
                    },
                ))]
            }
            OverlayAction::VisibleMembers { room, ids } => {
                if self.state.selected.as_ref() != Some(&room) {
                    return vec![];
                }
                // Only a list that changed asks anyone: scrolling a list that
                // nobody badges costs one compare.
                if self.visible_members == ids {
                    return vec![];
                }
                self.visible_members.clone_from(&ids);
                #[cfg(feature = "plugins")]
                self.plugins_decorate_members(&room, &ids);
                vec![]
            }
            OverlayAction::Navigate(navigation) => self.navigate(navigation),
            #[cfg(feature = "plugins")]
            OverlayAction::PluginInput(input) => self.plugin_input(input),
            OverlayAction::OpenDmScreen(screen) => self.open_dm_screen(screen),
            OverlayAction::OpenDiscover => self.open_discover(),
            OverlayAction::DiscoverCategory(category) => self.discover_category(category),
            OverlayAction::DiscoverQuery(query) => {
                if let Some(discover) = &mut self.state.discover {
                    discover.query = query;
                }
                vec![]
            }
            OverlayAction::DiscoverSearch => {
                if let Some(discover) = &mut self.state.discover {
                    discover.searched = discover.query.trim().to_owned();
                }
                self.discover_search(false)
            }
            OverlayAction::DiscoverMore => self.discover_search(true),
            OverlayAction::OpenDiscoveredServer(guild_id) => self.open_discovered_server(guild_id),
            OverlayAction::BrowseChannels => self.open_browse(),
            OverlayAction::BrowseFollow { room, follow } => self.browse_follow(room, follow),
            OverlayAction::LoadConnectedApps => self.load_connected_apps(),
            OverlayAction::SetLinkedAccount {
                kind,
                id,
                on_profile,
                show_activity,
            } => self.set_linked_account(kind, id, on_profile, show_activity),
            OverlayAction::RemoveLinkedAccount { kind, id } => self.remove_linked_account(kind, id),
            OverlayAction::LinkAccount(kind) => self.link_account(kind),
            OverlayAction::Deauthorize(id) => self.deauthorize(id),
            OverlayAction::OpenOnboarding {
                server,
                edit_prompts,
            } => self.open_onboarding(server, edit_prompts),
            OverlayAction::ToggleOnboardingOption { prompt, option } => {
                self.toggle_onboarding_option(prompt, option);
                vec![]
            }
            OverlayAction::OnboardingNext => self.onboarding_next(),
            OverlayAction::OnboardingBack => {
                self.onboarding_back();
                vec![]
            }
            OverlayAction::SubmitOnboarding => self.submit_onboarding(),
            OverlayAction::DismissOnboarding => {
                self.dismiss_onboarding();
                vec![]
            }
            OverlayAction::SetVerificationTerms { index, agreed } => {
                self.set_verification_terms(index, agreed);
                vec![]
            }
            OverlayAction::SetVerificationText { index, text } => {
                self.set_verification_text(index, text);
                vec![]
            }
            OverlayAction::SetVerificationChoice { index, choice } => {
                self.set_verification_choice(index, choice);
                vec![]
            }
        }
    }
}
