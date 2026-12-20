//! A Discord gift, such as Nitro, that a clicked gift link opens. The
//! gift is looked up and shown first; redeeming it waits for the click,
//! as joining a server by an invite does, and a gift this account
//! redeemed, or anyone used up, offers nothing to redeem. A gift only
//! Discord can redeem, one that needs a payment source or is from a
//! promotion, offers its link in the browser instead.

use crate::application::account::prelude::*;
use crate::application::state::gift::*;
use crate::application::*;
use crate::chat::GiftPreview;

#[doc(hidden)]
pub trait GiftActions {
    /// Opens the dialog for a clicked gift link, by its code, and looks
    /// the gift up.
    fn open_gift_link(&mut self, code: String) -> Vec<Effect>;
    fn gift_resolved(&mut self, code: String, result: Result<GiftPreview, String>) -> Vec<Effect>;
    /// Redeems the gift the dialog shows, when it still can be.
    fn redeem_gift(&mut self) -> Vec<Effect>;
    fn gift_redeemed(&mut self, code: String, result: Result<(), String>) -> Vec<Effect>;
    /// Opens the gift's link in the browser, for a gift only Discord can
    /// redeem, and closes the dialog.
    fn open_gift_in_browser(&mut self) -> Vec<Effect>;
}

impl GiftActions for Application {
    fn open_gift_link(&mut self, code: String) -> Vec<Effect> {
        if !self.state.discord_online && !self.state.preview {
            return vec![];
        }
        self.state.gift = Some(GiftDialog {
            code: code.clone(),
            room: self.state.selected.clone(),
            resolving: true,
            ..GiftDialog::default()
        });
        if self.state.preview {
            return vec![];
        }
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::ResolveGift { code },
        ))]
    }

    fn gift_resolved(&mut self, code: String, result: Result<GiftPreview, String>) -> Vec<Effect> {
        let Some(gift) = self
            .state
            .gift
            .as_mut()
            .filter(|gift| gift.resolving && gift.code == code)
        else {
            return vec![];
        };
        gift.resolving = false;
        match result {
            Ok(preview) => gift.preview = Some(preview),
            Err(error) => gift.error = Some(error),
        }
        vec![]
    }

    fn redeem_gift(&mut self) -> Vec<Effect> {
        let Some(gift) = self.state.gift.as_mut() else {
            return vec![];
        };
        if gift.redeemed
            || self.state.preview
            || !gift.preview.as_ref().is_some_and(GiftPreview::redeemable)
            || self.state.redeeming_gifts.contains(&gift.code)
        {
            return vec![];
        }
        gift.error = None;
        self.state.redeeming_gifts.push(gift.code.clone());
        vec![Effect::Backend(Command::Discord(
            DiscordCommand::RedeemGift {
                code: gift.code.clone(),
                room: gift.room.clone(),
            },
        ))]
    }

    fn gift_redeemed(&mut self, code: String, result: Result<(), String>) -> Vec<Effect> {
        let before = self.state.redeeming_gifts.len();
        self.state.redeeming_gifts.retain(|gift| *gift != code);
        if self.state.redeeming_gifts.len() == before {
            return vec![];
        }
        // The dialog shows the answer, whether it stayed open or was
        // opened again by the same link.
        let Some(gift) = self.state.gift.as_mut().filter(|gift| gift.code == code) else {
            return vec![];
        };
        match result {
            Ok(()) => {
                gift.redeemed = true;
                if let Some(preview) = gift.preview.as_mut() {
                    preview.redeemed = true;
                }
            }
            Err(error) => gift.error = Some(error),
        }
        vec![]
    }

    fn open_gift_in_browser(&mut self) -> Vec<Effect> {
        match self.state.gift.take() {
            Some(gift) => vec![Effect::OpenPage(format!(
                "https://discord.com/gifts/{}",
                gift.code
            ))],
            None => vec![],
        }
    }
}
