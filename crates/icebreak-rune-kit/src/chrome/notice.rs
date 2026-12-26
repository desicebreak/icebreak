//! A system notice as Discord's client words it: its author's name in bold
//! opening their card, what it tells of (a pin with links to the message
//! and the pinned messages), then when.

use icebreak_app_state::{Action, PickerAction, PlaceAction};
use icebreak_model::chat::{ChatMessage, Notice, NoticeKind, Presence};
use icebreak_text::i18n::tr;
use rune::{El, Link, Span, rich, row};

use crate::{icons, look::Look, widgets::presence_color, window::Window};

const JUMP: &str = "jump:";
const USER: &str = "user:";
const PINS: &str = "pins";
const EDIT_GROUP: &str = "edit-group";
const THREAD: &str = "thread:";
const THREADS: &str = "threads";

/// The words of a notice as pieces: plain text, or bold words that may link.
#[derive(Default)]
struct Words {
    text: String,
    spans: Vec<Span>,
    links: Vec<Link>,
}

impl Words {
    fn plain(&mut self, words: &str) {
        self.text.push_str(words);
    }

    fn strong(&mut self, words: &str, link: Option<String>, ink: rune::Color) {
        let start = self.text.len();
        self.text.push_str(words);
        let end = self.text.len();
        let mut span = Span::new(start, end);
        span.weight = Some(700.0);
        span.color = Some(ink);
        self.spans.push(span);
        if let Some(link) = link {
            self.links.push(Link::new(start..end, link));
        }
    }

    /// [`Self::fill`] for a template ending in `[Edit Group](<{}>)`: that link's
    /// words, as the language has them, open Edit Group.
    fn fill_edit(&mut self, template: &str, pieces: Vec<(String, Option<String>)>, look: &Look) {
        const LINK: &str = "](<{}>)";
        let marked = template.find('[').and_then(|open| {
            template[open..]
                .find(LINK)
                .map(|close| (open, open + close))
        });
        let Some((open, close)) = marked else {
            return self.fill(template, pieces, look.text);
        };
        self.fill(&template[..open], pieces, look.text);
        self.strong(
            &template[open + 1..close],
            Some(EDIT_GROUP.to_owned()),
            look.accent,
        );
        self.plain(&template[close + LINK.len()..]);
    }

    /// `template`'s text with each `{}` taken by `pieces` in turn, the
    /// words around them in the language's own order.
    fn fill(
        &mut self,
        template: &str,
        mut pieces: Vec<(String, Option<String>)>,
        ink: rune::Color,
    ) {
        pieces.reverse();
        let mut rest = template;
        while let Some(at) = rest.find("{}") {
            self.plain(&rest[..at]);
            if let Some((words, link)) = pieces.pop() {
                self.strong(&words, link, ink);
            }
            rest = &rest[at + 2..];
        }
        self.plain(rest);
    }
}

/// The notice's row, in place of a message's author and body.
pub fn view(w: &Window, message: &ChatMessage, notice: &Notice) -> El {
    let look = &w.look;
    let ink = message
        .color
        .map_or(look.text, |color| look.name(color, look.chat));
    let sender = icebreak_model::ids::sender_of(&message.sender).unwrap_or(&message.sender);
    let author_link = (!sender.is_empty()).then(|| format!("{USER}{sender}"));
    let mut words = Words::default();
    words.strong(&message.author, author_link, ink);
    let person = |id: &str, name: &str| (name.to_owned(), Some(format!("{USER}{id}")));
    match &notice.kind {
        NoticeKind::Pinned(item) => words.fill(
            tr(" pinned {} to this channel. See all {}."),
            vec![
                (
                    tr("a message").to_owned(),
                    item.as_ref().map(|item| format!("{JUMP}{item}")),
                ),
                (tr("pinned messages").to_owned(), Some(PINS.to_owned())),
            ],
            look.text,
        ),
        NoticeKind::RecipientAdd { target, group } => match target {
            Some((id, name)) => words.fill(
                if *group {
                    tr(" added {} to the group.")
                } else {
                    tr(" added {} to the thread.")
                },
                vec![person(id, name)],
                look.text,
            ),
            None => words.plain(if *group {
                tr(" added someone to the group.")
            } else {
                tr(" added someone to the thread.")
            }),
        },
        NoticeKind::RecipientRemove { target, group } => match target {
            Some((id, name)) => words.fill(
                if *group {
                    tr(" removed {} from the group.")
                } else {
                    tr(" removed {} from the thread.")
                },
                vec![person(id, name)],
                look.text,
            ),
            None => words.plain(if *group {
                tr(" left the group.")
            } else {
                tr(" left the thread.")
            }),
        },
        NoticeKind::ChannelNameChange { name, group, post } => match (*group, *post) {
            (true, _) if name.is_empty() => {
                words.fill_edit(
                    tr(" removed the custom group name. [Edit Group](<{}>)"),
                    vec![],
                    look,
                );
            }
            (true, _) => {
                words.fill_edit(
                    tr(" changed the group name: {}. [Edit Group](<{}>)"),
                    vec![(name.clone(), None)],
                    look,
                );
            }
            (false, true) => words.fill(
                tr(" changed the post title: {}"),
                vec![(name.clone(), None)],
                look.text,
            ),
            (false, false) => words.fill(
                tr(" changed the channel name: {}"),
                vec![(name.clone(), None)],
                look.text,
            ),
        },
        NoticeKind::ChannelIconChange => {
            words.fill_edit(
                tr(" changed the group icon. [Edit Group](<{}>)"),
                vec![],
                look,
            );
        }
        NoticeKind::ThreadStarted if message.thread.is_some() => words.fill(
            tr(" started a thread: {}. See all {}."),
            vec![
                message.thread.as_ref().map_or_else(Default::default, |to| {
                    (to.name.clone(), Some(format!("{THREAD}{}", to.room)))
                }),
                (tr("threads").to_owned(), Some(THREADS.to_owned())),
            ],
            look.text,
        ),
        _ if notice.text.starts_with('\'') => words.plain(&notice.text),
        _ => {
            words.plain(" ");
            words.plain(&notice.text);
        }
    }
    let (icon, tint) = icon(look, &notice.kind);
    let at = words.text.len();
    words.text.push_str("  ");
    words.text.push_str(&message.time);
    let mut when = Span::new(at, words.text.len());
    when.color = Some(look.faint);
    words.spans.push(when);
    let mut line = rich(words.text, words.spans);
    for link in words.links {
        line = line.link(link);
    }
    row()
        .key(format!("notice/{}", message.item))
        .w_full()
        .px(16.0)
        .py(6.0)
        .gap(16.0)
        .hover(look.row_hover)
        .child(
            row()
                .w(40.0)
                .h(look.size.body().line_height)
                .center()
                .child(icons::draw(icon, 18.0, tint)),
        )
        .child(
            line.on_link(|w: &mut Window, id, _| follow(w, id))
                .font(look.size.body())
                .color(look.secondary)
                .wrap()
                .grow(1.0)
                .shrink()
                .min_w(0.0),
        )
}

/// What stands in place of the avatar, as in Discord's client: green for who
/// came, red for who went.
fn icon(look: &Look, kind: &NoticeKind) -> (&'static rune::Icon, rune::Color) {
    let online = presence_color(look, Presence::Online);
    match kind {
        NoticeKind::Pinned(_) => (&icons::PIN, look.secondary),
        NoticeKind::Joined | NoticeKind::RecipientAdd { .. } => (&icons::ARROW_RIGHT, online),
        NoticeKind::RecipientRemove { .. } => (&icons::ARROW_LEFT, look.danger),
        NoticeKind::ThreadStarted => (&icons::THREAD, look.secondary),
        NoticeKind::Call => (&icons::PHONE, online),
        NoticeKind::PollResult => (&icons::CHART_BAR, look.secondary),
        NoticeKind::ChannelNameChange { .. } | NoticeKind::ChannelIconChange => {
            (&icons::PENCIL, look.secondary)
        }
    }
}

fn follow(w: &mut Window, id: &str) {
    if let Some(item) = id.strip_prefix(JUMP) {
        w.dispatch(Action::Jump(item.to_owned()));
    } else if id == PINS {
        w.dispatch(Action::ShowPins(true));
    } else if let Some(room) = id.strip_prefix(THREAD) {
        w.dispatch(Action::OpenAside(room.to_owned()));
    } else if id == THREADS {
        w.dispatch(Action::Picker(PickerAction::ShowThreads(true)));
    } else if id == EDIT_GROUP {
        if let Some(room) = w.client.state().selected.clone() {
            w.dispatch(Action::Place(PlaceAction::OpenGroupEdit(room)));
        }
    } else if let Some(user) = id.strip_prefix(USER) {
        w.dispatch(Action::ShowProfile {
            user: user.to_owned(),
            large: false,
        });
    }
}
