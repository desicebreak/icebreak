//! The `Action`s for selects, modals, commands, discovery, connected apps and onboarding: arms of the `match` in `mod.rs`, which sends this file only its own.

use icebreak_app_account::prelude::*;
#[cfg(feature = "plugins")]
use icebreak_app_plugins::prelude::*;
use icebreak_app_state::state::prelude::*;

/// The arms of the `match` in `mod.rs` for selects, modals, commands, discovery, connected apps and onboarding. It sends this only the [`Action`]s of this group.
pub(super) trait ActionsOverlays {
    fn actions_overlays(&mut self, action: Action) -> Vec<Effect>;
}

impl ActionsOverlays for Application {
    fn actions_overlays(&mut self, action: Action) -> Vec<Effect> {
        match action {
            Action::UseButton { item, custom_id } => self.use_button(item, custom_id),
            Action::OpenSelect { item, custom_id } => self.open_select(item, custom_id),
            Action::OpenModalSelect(index) => self.open_modal_select(index),
            Action::ToggleSelect(index) => self.toggle_select(index),
            Action::SearchSelect(query) => self.search_select(query),
            Action::SubmitSelect => self.submit_select(),
            Action::CloseSelect => self.close_select(),
            Action::SetModalField { index, value } => self.set_modal_field(index, value),
            Action::AddModalFiles { index, files } => self.add_modal_files(index, files),
            Action::RemoveModalFile { index, file } => self.remove_modal_file(index, file),
            Action::SubmitModal => self.submit_modal(),
            Action::SlashQuery(_)
            | Action::PickCommand(_)
            | Action::SetCommandOption { .. }
            | Action::RunAppCommand { .. }
            | Action::AskAppCommands
            | Action::FocusCommandOption(_)
            | Action::CloseCommand(_) => self.command_action(action),
            Action::DismissEphemeral(item) => self.dismiss_ephemeral(item),
            Action::CloseModal => {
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
            Action::VisibleMessages { room, items, .. } if self.state.preview => {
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
            Action::VisibleMessages {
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
            Action::VisibleMessages {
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
            Action::VisibleMembers { room, ids } => {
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
            Action::Navigate(navigation) => self.navigate(navigation),
            #[cfg(feature = "plugins")]
            Action::PluginInput(input) => self.plugin_input(input),
            Action::OpenDmScreen(screen) => self.open_dm_screen(screen),
            Action::OpenDiscover => self.open_discover(),
            Action::DiscoverCategory(category) => self.discover_category(category),
            Action::DiscoverQuery(query) => {
                if let Some(discover) = &mut self.state.discover {
                    discover.query = query;
                }
                vec![]
            }
            Action::DiscoverSearch => {
                if let Some(discover) = &mut self.state.discover {
                    discover.searched = discover.query.trim().to_owned();
                }
                self.discover_search(false)
            }
            Action::DiscoverMore => self.discover_search(true),
            Action::OpenDiscoveredServer(guild_id) => self.open_discovered_server(guild_id),
            Action::BrowseChannels => self.open_browse(),
            Action::BrowseFollow { room, follow } => self.browse_follow(room, follow),
            Action::LoadConnectedApps => self.load_connected_apps(),
            Action::SetLinkedAccount {
                kind,
                id,
                on_profile,
                show_activity,
            } => self.set_linked_account(kind, id, on_profile, show_activity),
            Action::RemoveLinkedAccount { kind, id } => self.remove_linked_account(kind, id),
            Action::LinkAccount(kind) => self.link_account(kind),
            Action::Deauthorize(id) => self.deauthorize(id),
            Action::OpenOnboarding {
                server,
                edit_prompts,
            } => self.open_onboarding(server, edit_prompts),
            Action::ToggleOnboardingOption { prompt, option } => {
                self.toggle_onboarding_option(prompt, option);
                vec![]
            }
            Action::OnboardingNext => self.onboarding_next(),
            Action::OnboardingBack => {
                self.onboarding_back();
                vec![]
            }
            Action::SubmitOnboarding => self.submit_onboarding(),
            Action::DismissOnboarding => {
                self.dismiss_onboarding();
                vec![]
            }
            Action::SetVerificationTerms { index, agreed } => {
                self.set_verification_terms(index, agreed);
                vec![]
            }
            Action::SetVerificationText { index, text } => {
                self.set_verification_text(index, text);
                vec![]
            }
            Action::SetVerificationChoice { index, choice } => {
                self.set_verification_choice(index, choice);
                vec![]
            }
            _ => unreachable!("the `match` in `mod.rs` sends only this group's actions here"),
        }
    }
}
