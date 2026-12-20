//! The `Action`s for reactions, GIFs, stickers, threads and forum posts: arms of the `match` in `mod.rs`, which sends this file only its own.

use icebreak_app_account::prelude::*;
use icebreak_app_expressions::prelude::*;
use icebreak_app_state::state::prelude::*;

/// The arms of the `match` in `mod.rs` for reactions, GIFs, stickers, threads and forum posts. It sends this only the [`Action`]s of this group.
pub(super) trait ActionsPickers {
    fn actions_pickers(&mut self, action: Action) -> Vec<Effect>;
}

impl ActionsPickers for Application {
    fn actions_pickers(&mut self, action: Action) -> Vec<Effect> {
        match action {
            Action::HoverReaction(hovered) => self.hover_reaction(hovered),
            Action::OpenGifs => self.open_gifs(),
            Action::OpenStickers => self.open_stickers(),
            Action::CloseStickers => self.close_stickers(),
            Action::StickersShown(shown) => self.stickers_shown(shown),
            Action::SearchStickers(query) => self.search_stickers(query),
            Action::PickSticker(id) => self.pick_sticker(id),
            Action::FavoriteSticker(id) => self.favorite_sticker(id),
            Action::FavoriteEmoji(key) => self.favorite_emoji(key),
            Action::CloseGifs => self.close_gifs(),
            Action::SearchGifs(query) => self.search_gifs(query),
            Action::ShowGifs(view) => self.show_gifs(view),
            Action::SearchGifCategory(name) => self.search_gif_category(name),
            Action::GifsShown { shown, near_end } => self.gifs_shown(shown, near_end),
            Action::PickGif { url, insert } => self.pick_gif(url, insert),
            Action::FavoriteGif(url) => self.favorite_gif(url),
            Action::FavoriteMessageGif { item, index } => self.favorite_message_gif(item, index),
            Action::LoadFavoriteGifs => self.load_favorite_gifs(),
            Action::ShowReactions { item, key } => self.show_reactions(item, key),
            Action::CloseReactions => self.close_reactions(),
            Action::ShowReactors(key) => self.show_reactors(key),
            Action::MoreReactors => self.more_reactors(),
            Action::RemoveReactor(user) => self.remove_reactor(user),
            Action::ShowThreads(shown) => self.show_threads(shown),
            Action::SearchThreads(query) => self.search_threads(query),
            Action::MoreThreads => self.more_threads(),
            Action::SearchPosts(query) => self.search_posts(query),
            Action::ToggleForumTag(tag) => self.toggle_forum_tag(tag),
            Action::ClearForumTags => self.clear_forum_tags(),
            Action::SetForumSort(by_creation) => self.set_forum_sort(by_creation),
            Action::SetForumGallery(gallery) => {
                self.set_forum_gallery(gallery);
                vec![]
            }
            Action::MorePosts => self.more_posts(),
            Action::NewPost => {
                self.open_new_post();
                vec![]
            }
            Action::WriteNewPost { title, body } => {
                self.write_new_post(title, body);
                vec![]
            }
            Action::TogglePostTag(tag) => {
                self.toggle_post_tag(tag);
                vec![]
            }
            Action::CreatePost => self.create_post(),
            Action::CloseNewPost => {
                self.close_new_post(false);
                vec![]
            }
            Action::LeaveNewPost => {
                self.close_new_post(true);
                vec![]
            }
            Action::StayInNewPost => {
                if let Some(post) = &mut self.state.new_post {
                    post.leaving = false;
                }
                vec![]
            }
            Action::NewThread { message, from } => self.open_new_thread(message, from),
            Action::WriteNewThread { name, body } => {
                self.write_new_thread(name, body);
                vec![]
            }
            Action::SetThreadPrivate(private) => {
                self.set_thread_private(private);
                vec![]
            }
            Action::StageFirst(paths) => {
                self.stage_first(paths);
                vec![]
            }
            Action::UnstageFirst(index) => {
                self.unstage_first(index);
                vec![]
            }
            Action::ToggleFirstSpoiler(index) => {
                self.toggle_first_spoiler(index);
                vec![]
            }
            Action::CreateThread => self.create_thread(),
            Action::CloseNewThread => {
                self.close_new_thread(false);
                vec![]
            }
            Action::LeaveNewThread => {
                self.close_new_thread(true);
                vec![]
            }
            Action::StayInNewThread => {
                if let Some(form) = &mut self.state.new_thread {
                    form.leaving = false;
                }
                vec![]
            }
            _ => unreachable!("the `match` in `mod.rs` sends only this group's actions here"),
        }
    }
}
