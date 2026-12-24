//! State the window keeps between frames for `view/members`.

use icebreak_app_state::AppState;
use icebreak_model::chat::ChatMember;
use icebreak_model::chat::Role;
use icebreak_text::i18n::tr;
use std::ops::Range;
use std::sync::Arc;
use std::sync::Weak;

#[derive(Default)]
pub struct Roster {
    pub open: Option<bool>,
    pub pointed: Option<String>,
    pub source: Weak<Vec<ChatMember>>,
    pub headings: Vec<(usize, String)>,
    pub told: Option<(u64, Range<usize>)>,
}

/// The narrowest window whose list shows without being asked for. Narrower,
/// as on a portrait monitor, the messages would have less than half of it.
const OPEN_FROM: f32 = 1100.0;

impl Roster {
    /// Whether the list shows in a window `width` wide: as chosen with its
    /// button, else where there's room.
    pub fn shows(&self, width: f32) -> bool {
        self.open.unwrap_or(width >= OPEN_FROM)
    }

    pub fn follow(&mut self, state: &AppState) {
        let Some(members) = people(state).filter(|_| state.member_rows.is_none()) else {
            self.source = Weak::new();
            self.headings.clear();
            return;
        };
        if std::ptr::eq(self.source.as_ptr(), Arc::as_ptr(members)) {
            return;
        }
        self.source = Arc::downgrade(members);
        self.headings.clear();
        let mut i = 0;
        while let Some(member) = members.get(i) {
            let count = members[i..]
                .iter()
                .take_while(|m| {
                    m.group == member.group && (member.group.is_some() || m.role == member.role)
                })
                .count();
            let label = member.group.clone().unwrap_or_else(|| {
                let role = match member.role {
                    Role::Admin => tr("ADMINS"),
                    Role::Moderator => tr("MODERATORS"),
                    Role::Member => tr("MEMBERS"),
                };
                format!("{role} — {count}")
            });
            self.headings.push((i + self.headings.len(), label));
            i += count;
        }
    }

    pub fn len(&self, state: &AppState) -> usize {
        state.member_rows.as_ref().map_or_else(
            || people(state).map_or(0, |members| members.len() + self.headings.len()),
            |rows| rows.total,
        )
    }

    pub fn line<'a>(&'a self, state: &'a AppState, index: usize) -> Line<'a> {
        let at = if let Some(rows) = &state.member_rows {
            if let Ok(i) = rows.headings.binary_search_by_key(&index, |h| h.0) {
                return Line::Heading(&rows.headings[i].1);
            }
            rows.members.binary_search(&index).ok()
        } else {
            match self.headings.binary_search_by_key(&index, |h| h.0) {
                Ok(i) => return Line::Heading(&self.headings[i].1),
                Err(prior) => index.checked_sub(prior),
            }
        };
        at.and_then(|i| people(state)?.get(i))
            .map_or(Line::Waiting, Line::Person)
    }
}

pub enum Line<'a> {
    Heading(&'a str),
    Person(&'a ChatMember),
    Waiting,
}

pub fn people(state: &AppState) -> Option<&Arc<Vec<ChatMember>>> {
    state.members.as_ref()?.as_ref().ok()
}
