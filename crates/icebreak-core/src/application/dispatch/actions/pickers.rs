//! The `Action`s for reactions, GIFs, stickers, threads and forum posts: arms of the `match` in `mod.rs`, which sends this file only its own.

use icebreak_app_account::prelude::*;
use icebreak_app_expressions::prelude::*;
use icebreak_app_state::state::prelude::*;

/// The arms of the `match` in `mod.rs` for reactions, GIFs, stickers, threads and forum posts. It takes this group's [`PickerAction`]s.
pub(super) trait ActionsPickers {
    fn actions_pickers(&mut self, action: PickerAction) -> Vec<Effect>;
}

impl ActionsPickers for Application {
    fn actions_pickers(&mut self, action: PickerAction) -> Vec<Effect> {
        match action {
            PickerAction::HoverReaction(hovered) => self.hover_reaction(hovered),
            PickerAction::OpenGifs => self.open_gifs(),
            PickerAction::OpenStickers => self.open_stickers(),
            PickerAction::CloseStickers => self.close_stickers(),
            PickerAction::StickersShown(shown) => self.stickers_shown(shown),
            PickerAction::SearchStickers(query) => self.search_stickers(query),
            PickerAction::PickSticker(id) => self.pick_sticker(id),
            PickerAction::FavoriteSticker(id) => self.favorite_sticker(id),
            PickerAction::FavoriteEmoji(key) => self.favorite_emoji(key),
            PickerAction::AskTopEmojis => self.ask_top_emojis(),
            PickerAction::CloseGifs => self.close_gifs(),
            PickerAction::SearchGifs(query) => self.search_gifs(query),
            PickerAction::ShowGifs(view) => self.show_gifs(view),
            PickerAction::SearchGifCategory(name) => self.search_gif_category(name),
            PickerAction::GifsShown { shown, near_end } => self.gifs_shown(shown, near_end),
            PickerAction::PickGif { url, insert } => self.pick_gif(url, insert),
            PickerAction::FavoriteGif(url) => self.favorite_gif(url),
            PickerAction::FavoriteMessageGif { item, index } => {
                self.favorite_message_gif(item, index)
            }
            PickerAction::LoadFavoriteGifs => self.load_favorite_gifs(),
            PickerAction::ShowReactions { item, key } => self.show_reactions(item, key),
            PickerAction::CloseReactions => self.close_reactions(),
            PickerAction::ShowReactors(key) => self.show_reactors(key),
            PickerAction::MoreReactors => self.more_reactors(),
            PickerAction::RemoveReactor(user) => self.remove_reactor(user),
            PickerAction::ShowThreads(shown) => self.show_threads(shown),
            PickerAction::SearchThreads(query) => self.search_threads(query),
            PickerAction::MoreThreads => self.more_threads(),
            PickerAction::SearchPosts(query) => self.search_posts(query),
            PickerAction::ToggleForumTag(tag) => self.toggle_forum_tag(tag),
            PickerAction::ClearForumTags => self.clear_forum_tags(),
            PickerAction::SetForumSort(by_creation) => self.set_forum_sort(by_creation),
            PickerAction::SetForumGallery(gallery) => {
                self.set_forum_gallery(gallery);
                vec![]
            }
            PickerAction::MorePosts => self.more_posts(),
            PickerAction::NewPost => {
                self.open_new_post();
                vec![]
            }
            PickerAction::WriteNewPost { title, body } => {
                self.write_new_post(title, body);
                vec![]
            }
            PickerAction::TogglePostTag(tag) => {
                self.toggle_post_tag(tag);
                vec![]
            }
            PickerAction::CreatePost => self.create_post(),
            PickerAction::CloseNewPost => {
                self.close_new_post(false);
                vec![]
            }
            PickerAction::LeaveNewPost => {
                self.close_new_post(true);
                vec![]
            }
            PickerAction::StayInNewPost => {
                if let Some(post) = &mut self.state.new_post {
                    post.leaving = false;
                }
                vec![]
            }
            PickerAction::NewThread { message, from } => self.open_new_thread(message, from),
            PickerAction::WriteNewThread { name, body } => {
                self.write_new_thread(name, body);
                vec![]
            }
            PickerAction::SetThreadPrivate(private) => {
                self.set_thread_private(private);
                vec![]
            }
            PickerAction::StageFirst(paths) => {
                self.stage_first(paths);
                vec![]
            }
            PickerAction::UnstageFirst(index) => {
                self.unstage_first(index);
                vec![]
            }
            PickerAction::ToggleFirstSpoiler(index) => {
                self.toggle_first_spoiler(index);
                vec![]
            }
            PickerAction::CreateThread => self.create_thread(),
            PickerAction::CloseNewThread => {
                self.close_new_thread(false);
                vec![]
            }
            PickerAction::LeaveNewThread => {
                self.close_new_thread(true);
                vec![]
            }
            PickerAction::StayInNewThread => {
                if let Some(form) = &mut self.state.new_thread {
                    form.leaving = false;
                }
                vec![]
            }
        }
    }
}
