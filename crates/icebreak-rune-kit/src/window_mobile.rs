//! The compact (phone) layout's state and navigation: which page a narrow
//! window shows, and how Back (Escape) steps out of it (docs/client/rune.md,
//! "Compact layout"). The pages draw in `view/mobile/`.
//!
//! The window owns the stack, not the core: `AppState.selected` stays what
//! it is, so drafts, history and unread marks work as on the desktop. The
//! stack has two levels of its own, [`Pane::Home`] (the servers and the
//! channel list) and [`Pane::Conversation`] (the open room, or the Friends,
//! Browse Channels and onboarding screens). The panels (members, threads,
//! pins, search, a profile, the inbox) and the dialogs are layers over the
//! conversation that the core and the areas already keep, and Escape
//! already closes them one by one; Back is Escape, so it pops the topmost
//! of all of them through the same chain.

use icebreak_app_state::{Action, OverlayAction};
use icebreak_text::i18n::tr;
use rune::{
    Autocapitalize, Color, ColorScheme, El, EnterKeyHint, Haptic, ImpactStrength, ScrollSpec, Tx,
    col, row,
};

pub use crate::ui::mobile::Layout;
pub use crate::ui::mobile::Pane;
use crate::{icons, mobile::TAP, window::Window};

/// Narrower than this many logical points, the window draws one page at a
/// time.
pub const BREAKPOINT: f32 = 700.0;

/// The most a message's field grows to on a phone before it scrolls.
const MESSAGE_FIELD_MAX: f32 = 144.0;

/// Under this width of its row, a touch screen lays the composer out as a
/// phone does.
const NARROW_COMPOSER: f32 = 520.0;

/// Whether a ground is dark enough for light icons to read on it.
fn dark_ground(ground: Color) -> bool {
    ground.luminance() < 0.18
}

/// A touch screen wider than [`BREAKPOINT`] but lower than this is a phone
/// on its side: it has no room for the columns.
const SHORT: f32 = 500.0;

/// Whether a window `width` by `height` points draws the compact layout. The
/// only place that decides.
pub fn is_compact(width: f32, height: f32, touch: bool) -> bool {
    width < BREAKPOINT || (touch && height < SHORT)
}

impl Window {
    /// True when the window draws the compact layout.
    pub fn compact(&self) -> bool {
        self.mobile.layout().compact
    }

    /// True on a phone or a tablet, at any width: the screen is the system's
    /// to share, so the window keeps clear of its bars and the keyboard.
    pub fn touch(&self) -> bool {
        self.mobile.touch
    }

    /// A long press that opens a menu, and a reaction, are felt, as in
    /// Discord's phone app. The system's own touch feedback setting decides
    /// whether they are.
    pub fn felt(&self, tx: &mut Tx) {
        if self.touch() {
            tx.haptic(Haptic::Impact(ImpactStrength::Light));
        }
    }

    /// Whether a finger let go of a row or tile about where holding it
    /// lifted it (`lifted`, in window points): it asks for the menu a long
    /// press opens, which a draggable thing has no other way to, and moves
    /// nothing.
    pub fn held_in_place(&self, lifted: Option<[f32; 2]>, at: [f32; 2]) -> bool {
        const SLOP: f32 = 10.0;
        self.touch() && lifted.is_some_and(|[x, y]| (at[0] - x).hypot(at[1] - y) < SLOP)
    }

    /// True when a finger may be what presses: the compact layout, or a
    /// tablet's wide one. Targets are a finger's size, Return adds a line and
    /// nothing waits for a pointer to hover.
    pub fn fingers(&self) -> bool {
        self.compact() || self.touch()
    }

    /// Whether the composer is laid out as a phone's: in the compact layout,
    /// and under a finger where the conversation's column leaves too little
    /// room to type beside the desktop's buttons (a tablet held upright).
    pub fn phone_composer(&self) -> bool {
        let narrow = |[_, _, width, _]: [f32; 4]| width < NARROW_COMPOSER;
        self.compact() || (self.touch() && self.picker.composer_bounds.is_some_and(narrow))
    }

    /// `wide` points on the desktop; across the window in the compact layout,
    /// for a panel that is a page there.
    pub fn side(&self, wide: f32) -> f32 {
        let layout = self.mobile.layout();
        if layout.compact { layout.width } else { wide }
    }

    /// Back, at the head of a panel's header on a phone, where the panel is
    /// a page.
    pub fn back_lead(&self) -> Option<El> {
        self.compact()
            .then(|| crate::mobile::back(self, "mobile/back"))
    }

    /// A panel's header, its parts to follow. On a phone, where the panel is
    /// a page, it is laid out as a conversation's, after Back.
    pub fn panel_head(&self) -> El {
        if self.compact() {
            row()
                .w_full()
                .h(TAP + 8.0)
                .pl(4.0)
                .pr(12.0)
                .gap(4.0)
                .items_center()
                .children(self.back_lead())
        } else {
            row().w_full().h(48.0).px(12.0).gap(8.0).items_center()
        }
    }

    /// The X that closes a panel, at its header's end. A phone's page has
    /// Back in its place.
    pub fn panel_close(&self, key: &str, label: &str, press: fn(&mut Window)) -> Option<El> {
        (!self.compact()).then(|| {
            icons::icon_button(
                &self.look,
                key,
                &icons::X,
                label,
                crate::widgets::Kind::Plain,
                press,
            )
        })
    }

    /// `desktop` points on the desktop, and a finger's 44 on a phone: the
    /// height of a row or button that is pressed.
    pub fn tap(&self, desktop: f32) -> f32 {
        if self.fingers() {
            desktop.max(crate::mobile::TAP)
        } else {
            desktop
        }
    }

    /// `el`, no smaller than a finger's 44 each way on a phone; as it is on
    /// the desktop.
    pub fn tapped(&self, el: El) -> El {
        if self.fingers() {
            el.min_h(TAP).min_w(TAP)
        } else {
            el
        }
    }

    /// What the on-screen keyboard does in a field a message is written in:
    /// sentences start with a capital, and on a phone Return adds a line, as
    /// Discord's phone app does, with a button that sends. A hardware
    /// keyboard's Enter still sends.
    pub fn message_input(&self, field: El) -> El {
        let field = field.autocapitalize(Autocapitalize::Sentences);
        if self.fingers() {
            field
                .enter_key_hint(EnterKeyHint::Enter)
                .max_h(MESSAGE_FIELD_MAX)
        } else {
            field
        }
    }

    /// [`Self::message_input`] for a field `height` points tall on the
    /// desktop, which on a phone grows with its lines.
    pub fn message_field(&self, field: El, height: f32) -> El {
        let field = self.message_input(field);
        if self.fingers() {
            field.min_h(self.tap(height))
        } else {
            field.h(height)
        }
    }

    /// The round button that sends what a field holds, where a phone's
    /// Return adds a line. It leaves the field focused, so the keyboard
    /// stays up for the next message.
    pub fn send_button(&self, key: &str, enabled: bool, press: fn(&mut Window)) -> El {
        let look = &self.look;
        let mut button = row()
            .key(key.to_owned())
            .role("button")
            .label(tr("Send"))
            .help(tr("Send"))
            .size(TAP, TAP)
            .center()
            .radius(TAP / 2.0)
            .fill(if enabled { look.accent } else { look.active })
            .child(icons::draw(
                &icons::SEND,
                22.0,
                if enabled { look.on_accent } else { look.faint },
            ));
        if enabled {
            button = button
                .focusable(true)
                .preserve_focus_on_press(true)
                .on_press(press);
        }
        button
    }

    /// The room kept around a field scrolled into view. Rune brings the
    /// caret's line above the keyboard; on a phone this brings the field
    /// around it too.
    pub fn field_margin(&self) -> f32 {
        if self.fingers() { TAP / 2.0 } else { 0.0 }
    }

    /// The status and navigation bars draw over the window's own ground:
    /// their icons are dark over a light theme and light over a dark one, as
    /// the theme is now, whatever the system's own setting.
    pub fn sync_system_bars(&mut self, tx: &mut Tx) {
        let dark = dark_ground(self.look.chat);
        if self.touch() && self.mobile.bars_dark.replace(dark) != Some(dark) {
            tx.set_color_scheme(if dark {
                ColorScheme::Dark
            } else {
                ColorScheme::Light
            });
        }
    }

    /// A dialog card's width: `wide` points on the desktop, and on a phone no
    /// wider than the window less a margin.
    pub fn card_width(&self, wide: f32) -> f32 {
        let layout = self.mobile.layout();
        if layout.compact {
            wide.min((layout.width - 24.0).max(0.0))
        } else {
            wide
        }
    }

    /// A dialog card's height, as [`Self::card_width`] is its width.
    pub fn card_height(&self, wide: f32) -> f32 {
        let layout = self.mobile.layout();
        let room = layout.height - layout.inset[0] - layout.inset[2] - 48.0;
        if layout.compact || self.touch() {
            wide.min(room.max(0.0))
        } else {
            wide
        }
    }

    /// `card`, to be centred over the window: on a phone it's kept clear of
    /// the system's bars and the keyboard.
    pub fn clear(&self, card: El) -> El {
        let layout = self.mobile.layout();
        if !(layout.compact || self.touch()) {
            return card;
        }
        col().pt(layout.inset[0]).pb(layout.inset[2]).child(card)
    }

    /// `parts` added to a dialog's `card`. On a phone the card is no taller
    /// than what shows, and the parts scroll between what is in it already
    /// and what is added after.
    pub fn scrolling(&self, card: El, key: &str, parts: Vec<El>) -> El {
        if !self.fingers() {
            return parts.into_iter().fold(card, |card, part| card.child(part));
        }
        let body = parts.into_iter().fold(
            col()
                .key(format!("{key}/body"))
                .w_full()
                .min_h(0.0)
                .gap(12.0)
                .scroll(ScrollSpec {
                    stick_bottom: false,
                }),
            |body, part| body.child(part),
        );
        card.max_h(self.card_height(f32::MAX))
            .min_h(0.0)
            .child(body)
    }

    /// The same for the channel list, which shares the Home page with the
    /// rail.
    pub fn sidebar_width(&self, wide: f32) -> f32 {
        let layout = self.mobile.layout();
        if layout.compact {
            (layout.width - crate::mobile::rail_width()).max(0.0)
        } else {
            wide
        }
    }

    /// A press that opens a conversation or the screen beside it pushes the
    /// Conversation page, once the conversation shows. Called before the
    /// action reaches the core.
    pub fn mobile_enters(&self, action: &Action) -> bool {
        let state = self.client.state();
        match action {
            Action::SelectRoom(_)
            | Action::Open(_)
            | Action::OpenChat(_)
            | Action::Jump(_)
            | Action::GoToCall
            | Action::JumpInRoom { .. }
            | Action::Overlay(OverlayAction::OpenDmScreen(_))
            | Action::Overlay(OverlayAction::OpenDiscover)
            | Action::Overlay(OverlayAction::OpenDiscoveredServer(_))
            | Action::Overlay(OverlayAction::BrowseChannels)
            | Action::Overlay(OverlayAction::OpenOnboarding { .. }) => true,
            Action::SwitchTo(id) => state.rooms.iter().any(|room| room.id == *id),
            _ => false,
        }
    }

    /// What a tap on a voice channel does on a phone: it opens the call's
    /// page and joins from there, where a wide window joins and stays on
    /// what it shows, with the call in the sidebar's dock. A channel whose
    /// chat mentions this account still opens on its chat.
    pub fn mobile_joins(&mut self, action: Action) -> Action {
        let Action::SelectRoom(id) = action else {
            return action;
        };
        let state = self.client.state();
        let joins = self.compact()
            && state.can_join_voice(&id)
            && !(state.voice.active() && state.voice.room.as_ref() == Some(&id))
            && state
                .rooms
                .iter()
                .any(|room| room.id == id && room.voice && room.mentions == 0);
        if !joins {
            return Action::SelectRoom(id);
        }
        self.client.dispatch(Action::Open(id.clone()));
        self.mobile_enter();
        Action::RequestJoinVoice(id)
    }

    /// Pushes the Conversation page for a press that enters it, or notes the
    /// conversation on its way, for [`Self::mobile_sync`] to push its page.
    pub fn mobile_enter(&mut self) {
        match &self.client.state().opening {
            Some(opening) => self.mobile.entering = Some(opening.room.clone()),
            None => {
                self.mobile.entering = None;
                self.mobile.pane = Pane::Conversation;
            }
        }
    }

    /// Each frame: a wide window keeps its conversation for a later narrow
    /// one, and the "more" sheet goes once what it opened shows. True when
    /// the view has something new to show.
    pub fn mobile_sync(&mut self) -> bool {
        let layout = self.mobile.layout();
        if !layout.known {
            return false;
        }
        let state = self.client.state();
        // The sign-in screen notes the window too, but has no pane to keep.
        if !(state.preview || state.primary().signed_in.is_some()) {
            return false;
        }
        let before = (self.mobile.pane, self.mobile.more_open, self.mobile.detail);
        // Another conversation chosen since, or a screen, isn't entered.
        let entered = self.mobile.entering.take_if(|entering| {
            state
                .opening
                .as_ref()
                .is_none_or(|opening| opening.room != *entering)
        });
        if entered.is_some() && entered == state.selected {
            self.mobile.pane = Pane::Conversation;
        }
        if !layout.compact {
            self.mobile.pane = Pane::Conversation;
        }
        if self.mobile.detail
            && !(self.settings.open
                || state.server_settings.is_some()
                || state.channel_settings.is_some())
        {
            self.mobile.detail = false;
        }
        if !layout.compact || crate::mobile::panel_open(self, self.roster.open == Some(true)) {
            self.mobile.more_open = false;
        }
        before != (self.mobile.pane, self.mobile.more_open, self.mobile.detail)
    }

    /// The end of Escape's chain, after every dialog, menu and panel: the
    /// members page, the "more" sheet, then the Conversation page. True when
    /// one closed; false on Home, where Back leaves the app to the system.
    pub fn mobile_escape(&mut self) -> bool {
        if !self.compact() {
            return false;
        }
        if self.mobile.more_open {
            self.mobile.more_open = false;
            return true;
        }
        if self.roster.open == Some(true) {
            self.roster.open = Some(false);
            return true;
        }
        if self.mobile.pane == Pane::Conversation {
            self.mobile.pane = Pane::Home;
            self.glide_home();
            return true;
        }
        false
    }

    /// Back from a settings screen's section to its list of sections.
    pub fn mobile_detail_back(&mut self) -> bool {
        let back = self.compact() && self.mobile.detail;
        self.mobile.detail = false;
        self.mobile.sections_back = back;
        back
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::look::rgb;

    #[test]
    fn the_bars_icons_follow_the_ground() {
        assert!(dark_ground(rgb(0x31_33_38)));
        assert!(!dark_ground(rgb(0xff_ff_ff)));
        assert!(!dark_ground(rgb(0xe3_e5_e8)));
    }
}
