//! Discord forum channel view: a search of its posts' titles and New Post,
//! Sort & View with the tag filters, then its posts as cards (the active
//! ones, then older ones a page at a time, or what a search found) in a
//! list or a gallery; New Post replaces them with the form for one.

mod cards;
mod post_bar;
mod post_form;

pub use post_bar::post_bar;

use icebreak_core::application::prelude::*;
use icebreak_core::{
    application::{Action, ForumInfo, ForumView},
    chat::{ChatRoom, Permission},
    i18n::tr,
};
use rune::{Align, El, ScrollSpec, TextEdit, col, el, row, text, text_input};

use super::kit::{Kind, line, small_button};
use crate::{
    look::{Look, type_},
    window::Window,
};

/// UI state for the forum search box, the menus and the inline "New Post"
/// form.
pub struct ForumUi {
    pub search: TextEdit,
    told_search: String,
    pub post_title: TextEdit,
    pub post_body: TextEdit,
    post_room: Option<String>,
    told_title: String,
    told_body: String,
    /// The Sort & View menu, and the new post's tags menu, while open.
    pub(crate) sort_menu: bool,
    pub(crate) tags_menu: bool,
    pub(super) guidelines_hidden: bool,
    /// What the forum's pictures were last asked for at.
    pictures_for: usize,
}

impl Default for ForumUi {
    fn default() -> Self {
        Self {
            search: TextEdit::new(""),
            told_search: String::new(),
            post_title: TextEdit::new(""),
            post_body: TextEdit::new(""),
            post_room: None,
            told_title: String::new(),
            told_body: String::new(),
            sort_menu: false,
            tags_menu: false,
            guidelines_hidden: false,
            pictures_for: usize::MAX,
        }
    }
}

impl Window {
    pub(crate) fn sync_forum(&mut self) {
        self.sync_forum_search();
        self.sync_forum_form();
        self.forum_pictures();
    }

    /// Clearing the search box shows the posts again.
    fn sync_forum_search(&mut self) {
        let ui = &mut self.forum_ui;
        if ui.search.text != ui.told_search {
            ui.told_search.clone_from(&ui.search.text);
            if ui.search.text.is_empty() {
                self.client.dispatch(Action::SearchPosts(String::new()));
            }
        }
        if self.client.state().forum().is_none() {
            let ui = &mut self.forum_ui;
            if ui.sort_menu || !ui.search.text.is_empty() {
                ui.sort_menu = false;
                ui.search = TextEdit::new("");
                ui.told_search.clear();
            }
        }
    }

    fn sync_forum_form(&mut self) {
        let form = self
            .client
            .state()
            .new_post()
            .map(|p| (p.room.clone(), p.title.clone(), p.body.clone()));
        match form {
            None => {
                if self.forum_ui.post_room.take().is_some() {
                    self.forum_ui.post_title = TextEdit::new("");
                    self.forum_ui.post_body = TextEdit::new("");
                    self.forum_ui.told_title.clear();
                    self.forum_ui.told_body.clear();
                    self.forum_ui.tags_menu = false;
                }
            }
            Some((room, title, body)) => {
                if self.forum_ui.post_room.as_deref() != Some(room.as_str()) {
                    self.forum_ui.post_room = Some(room);
                    self.forum_ui.post_title = TextEdit::new(title.clone());
                    self.forum_ui.post_body = TextEdit::new(body.clone());
                    self.forum_ui.told_title = title;
                    self.forum_ui.told_body = body;
                } else {
                    let title_changed = self.forum_ui.post_title.text != self.forum_ui.told_title;
                    let body_changed = self.forum_ui.post_body.text != self.forum_ui.told_body;
                    if title_changed || body_changed {
                        let next_title = title_changed.then(|| {
                            self.forum_ui
                                .told_title
                                .clone_from(&self.forum_ui.post_title.text);
                            self.forum_ui.told_title.clone()
                        });
                        let next_body = body_changed.then(|| {
                            self.forum_ui
                                .told_body
                                .clone_from(&self.forum_ui.post_body.text);
                            self.forum_ui.told_body.clone()
                        });
                        self.client.dispatch(Action::WriteNewPost {
                            title: next_title,
                            body: next_body,
                        });
                    }
                }
            }
        }
    }

    /// Asks for the pictures the cards and tags show, when the posts changed.
    fn forum_pictures(&mut self) {
        let Some(forum) = self.client.state().forum() else {
            self.forum_ui.pictures_for = usize::MAX;
            return;
        };
        let key = forum.list.archived.len() + forum.starters.len() * 1000;
        if key == self.forum_ui.pictures_for {
            return;
        }
        self.forum_ui.pictures_for = key;
        let Some(posts) = self.client.app.forum_posts() else {
            return;
        };
        let urls = cards::pictures(&posts);
        let urls = self.missing(urls.iter().map(String::as_str));
        self.load(urls);
    }
}

/// Main-area view for a Discord forum channel.
pub fn view(w: &Window, room: &ChatRoom, forum: &ForumView) -> El {
    let look = &w.look;
    let state = w.client.state();
    let app = &w.client.app;
    let mut root = col()
        .key("forum/view")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .fill(look.chat);
    if let Some(form) = state.new_post() {
        return root.child(post_form::view(w, room, form));
    }
    let info = app.forum_info(&room.id).unwrap_or_default();
    let posts = app.forum_posts().unwrap_or_default();
    let searchable = app.may(&room.id, Permission::ReadHistory);
    let can_post = app.can_post();

    if searchable || can_post {
        let mut top = row()
            .key("forum/toolbar")
            .w_full()
            .px(16.0)
            .pt(16.0)
            .pb(8.0)
            .gap(8.0)
            .items_center();
        if searchable {
            top = top.child(
                text_input(&w.forum_ui.search, type_::ROW)
                    .key("forum/search")
                    .label(tr("Search posts"))
                    .placeholder(tr("Search posts"), look.faint)
                    .align_y(Align::Center)
                    .color(look.text)
                    .grow(1.0)
                    .h(36.0)
                    .px(10.0)
                    .radius(6.0)
                    .fill(look.field)
                    .on_edit(|w: &mut Window| &mut w.forum_ui.search)
                    .on_submit(|w: &mut Window, _| {
                        let q = w.forum_ui.search.text.trim().to_owned();
                        w.dispatch(Action::SearchPosts(q));
                    }),
            );
        } else {
            top = top.child(el().grow(1.0));
        }
        if can_post {
            top = top.child(small_button(
                look,
                "forum/new-post",
                tr("New Post"),
                Kind::Primary,
                |w| w.dispatch(Action::NewPost),
            ));
        }
        root = root.child(top);
    }
    root = root.child(controls(w, forum, &info));

    let by_creation = forum.by_creation;
    let cards = cards::list(w, &posts, &info, by_creation);
    let loading_first = cards.is_empty() && forum.list.loading;
    let body = match &posts.found {
        Some(None) => Some(tr("Searching...").to_owned()),
        Some(Some(Err(error))) => Some(error.clone()),
        None if loading_first => Some(tr("Loading posts...").to_owned()),
        None if cards.is_empty() => forum.list.error.clone(),
        _ => None,
    };
    let empty = cards.is_empty() && body.is_none() && !forum.list.loading;
    if let Some(note) = body {
        root = root.child(
            col().w_full().grow(1.0).padding(24.0).center().child(
                text(note)
                    .font(type_::ROW)
                    .color(look.muted)
                    .align(Align::Center),
            ),
        );
    } else if empty {
        let words = if posts.found.is_some() {
            tr("No results found")
        } else if !forum.tags().is_empty() {
            tr("No posts match the selected tags.")
        } else {
            tr("There are no posts yet.")
        };
        root = root.child(
            col()
                .key("forum/empty")
                .w_full()
                .grow(1.0)
                .padding(32.0)
                .center()
                .child(text(words).font(type_::TITLE).color(look.text)),
        );
    } else {
        let mut list = if forum.gallery {
            cards::gallery(w, &cards)
        } else {
            cards::list_view(w, &cards)
        };
        if forum.loading() {
            list = list.child(
                text(tr("Loading..."))
                    .font(type_::SMALL)
                    .color(look.muted)
                    .align(Align::Center)
                    .w_full(),
            );
        }
        let total = posts.active.len() + posts.older.len();
        if forum.wants_more(total) && !forum.loading() {
            list = list.child(small_button(
                look,
                "forum/more",
                tr("Load more"),
                Kind::Plain,
                |w| w.dispatch(Action::MorePosts),
            ));
        }
        root = root.child(line(look)).child(
            col()
                .key("forum/scroll")
                .w_full()
                .grow(1.0)
                .min_h(0.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                })
                .child(list),
        );
    }
    if w.forum_ui.sort_menu {
        root = root.child(sort_menu(
            look,
            forum.by_creation,
            forum.gallery,
            info.media,
        ));
    }
    root
}

/// The bar under the search: Sort & View, and the forum's tags as filters.
fn controls(w: &Window, forum: &ForumView, info: &ForumInfo) -> El {
    let look = &w.look;
    let label = if info.media {
        tr("Sort")
    } else {
        tr("Sort & View")
    };
    let mut bar = row()
        .key("forum/controls")
        .w_full()
        .px(16.0)
        .pb(10.0)
        .gap(8.0)
        .items_start()
        .child(
            row()
                .key("forum/sort")
                .role("button")
                .label(label)
                .focusable(true)
                .h(28.0)
                .px(10.0)
                .gap(6.0)
                .items_center()
                .radius(14.0)
                .fill(look.hover)
                .hover(look.raised)
                .on_press(|w: &mut Window| w.forum_ui.sort_menu = !w.forum_ui.sort_menu)
                .child(text(label).font(type_::NAME).color(look.text))
                .child(text("▾").font(type_::SMALL).color(look.muted)),
        );
    if !info.tags.is_empty() {
        let active_tags = forum.tags();
        let mut pills = row().grow(1.0).min_w(0.0).gap(6.0).wrap();
        for tag in &info.tags {
            let selected = active_tags.iter().any(|t| t == &tag.id);
            let tag_id = tag.id.clone();
            let label = match &tag.emoji {
                Some(e) if !e.text.is_empty() => format!("{} {}", e.text, tag.name),
                _ => tag.name.clone(),
            };
            pills = pills.child(
                row()
                    .key(format!("forum/tag/{}", tag.id))
                    .role("button")
                    .label(label.as_str())
                    .focusable(true)
                    .h(28.0)
                    .px(10.0)
                    .items_center()
                    .radius(14.0)
                    .fill(if selected {
                        look.accent.alpha(0.25)
                    } else {
                        look.hover
                    })
                    .hover(look.raised)
                    .on_press(move |w: &mut Window| {
                        w.dispatch(Action::ToggleForumTag(tag_id.clone()));
                    })
                    .child(text(label).font(type_::NAME).color(if selected {
                        look.text
                    } else {
                        look.secondary
                    })),
            );
        }
        if !active_tags.is_empty() {
            pills = pills.child(
                row()
                    .key("forum/clear-tags")
                    .role("button")
                    .label(tr("Clear"))
                    .focusable(true)
                    .h(28.0)
                    .px(8.0)
                    .items_center()
                    .radius(14.0)
                    .hover(look.hover)
                    .on_press(|w: &mut Window| w.dispatch(Action::ClearForumTags))
                    .child(text(tr("Clear")).font(type_::HEADING).color(look.muted)),
            );
        }
        bar = bar.child(pills);
    }
    bar
}

/// The Sort & View menu for forums and media channels.
fn sort_menu(look: &Look, by_creation: bool, gallery: bool, media: bool) -> El {
    let heading = |words: &str| {
        text(words.to_owned())
            .font(type_::HEADING)
            .color(look.muted)
            .px(8.0)
            .py(6.0)
    };
    let option = |key: &str, label: &str, selected: bool, press: fn(&mut Window)| {
        row()
            .key(format!("forum/sort/{key}"))
            .role("option")
            .label(label)
            .focusable(true)
            .w_full()
            .h(34.0)
            .px(8.0)
            .items_center()
            .radius(4.0)
            .hover(look.hover)
            .on_press(press)
            .child(
                text(label.to_owned())
                    .font(type_::ROW)
                    .color(look.text)
                    .grow(1.0),
            )
            .child(
                text(if selected { "✓" } else { "" })
                    .font(type_::ROW)
                    .color(look.accent),
            )
    };
    let mut menu = col()
        .key("forum/sort-menu")
        .w(220.0)
        .padding(6.0)
        .gap(2.0)
        .radius(8.0)
        .fill(look.raised)
        .absolute(16.0, 110.0)
        .child(heading(tr("SORT BY")))
        .child(option("active", tr("Recently Active"), !by_creation, |w| {
            w.forum_ui.sort_menu = false;
            w.dispatch(Action::SetForumSort(false));
        }))
        .child(option("date", tr("Date Posted"), by_creation, |w| {
            w.forum_ui.sort_menu = false;
            w.dispatch(Action::SetForumSort(true));
        }));
    if !media {
        menu = menu
            .child(line(look))
            .child(heading(tr("VIEW AS")))
            .child(option("list", tr("List View"), !gallery, |w| {
                w.forum_ui.sort_menu = false;
                w.dispatch(Action::SetForumGallery(false));
            }))
            .child(option("gallery", tr("Gallery View"), gallery, |w| {
                w.forum_ui.sort_menu = false;
                w.dispatch(Action::SetForumGallery(true));
            }));
    }
    menu
}
