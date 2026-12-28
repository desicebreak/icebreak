//! Discord bot interactive message components (buttons, select menus, cards)
//! and window-local sync state for bot interaction modals and select menus.

use icebreak_app_state::{Action, OverlayAction};
use icebreak_model::chat::{Beside, ButtonStyle, Card, CardButton, CardRow, ChatMessage};
use icebreak_rune_kit::{icons, link_tip};
use icebreak_text::i18n::tr;
use rune::{El, TextEdit, col, el, row, text};

use icebreak_rune_kit::widgets::line;
use icebreak_rune_kit::{
    look::{rgb, type_},
    window::Window,
};

pub trait WindowInteractions {
    fn sync_interactions(&mut self);
}

impl WindowInteractions for Window {
    fn sync_interactions(&mut self) {
        let select_state = self
            .client
            .state()
            .select_menu
            .as_ref()
            .map(|m| m.query.clone());
        match select_state {
            None => {
                if self.interactions_ui.select_open {
                    self.interactions_ui.select_open = false;
                    self.interactions_ui.select_query = TextEdit::new("");
                    self.interactions_ui.told_select_query.clear();
                }
            }
            Some(query) => {
                if !self.interactions_ui.select_open {
                    self.interactions_ui.select_open = true;
                    self.interactions_ui.select_query = TextEdit::new(&query);
                    self.interactions_ui.told_select_query = query;
                } else if self.interactions_ui.select_query.text
                    != self.interactions_ui.told_select_query
                {
                    let next = self.interactions_ui.select_query.text.clone();
                    self.interactions_ui.told_select_query.clone_from(&next);
                    self.client
                        .dispatch(Action::Overlay(OverlayAction::SearchSelect(next)));
                }
            }
        }

        let modal_info = self.client.state().interaction_modal.as_ref().map(|m| {
            (
                m.id.clone(),
                m.fields.iter().map(|f| f.value.clone()).collect::<Vec<_>>(),
            )
        });
        match modal_info {
            None => {
                if self.interactions_ui.modal_id.is_some() {
                    self.interactions_ui.modal_id = None;
                    self.interactions_ui.modal_inputs.clear();
                    self.interactions_ui.told_modal_values.clear();
                }
            }
            Some((id, values)) => {
                if self.interactions_ui.modal_id.as_deref() != Some(id.as_str())
                    || self.interactions_ui.modal_inputs.len() != values.len()
                {
                    self.interactions_ui.modal_id = Some(id);
                    self.interactions_ui.modal_inputs = values.iter().map(TextEdit::new).collect();
                    self.interactions_ui.told_modal_values = values;
                } else {
                    for (index, value) in values.iter().enumerate() {
                        if self.interactions_ui.modal_inputs[index].text
                            != self.interactions_ui.told_modal_values[index]
                        {
                            let next = self.interactions_ui.modal_inputs[index].text.clone();
                            self.interactions_ui.told_modal_values[index].clone_from(&next);
                            self.client
                                .dispatch(Action::Overlay(OverlayAction::SetModalField {
                                    index,
                                    value: next,
                                }));
                        } else if value != &self.interactions_ui.told_modal_values[index] {
                            self.interactions_ui.modal_inputs[index].replace_text(value.clone());
                            self.interactions_ui.told_modal_values[index].clone_from(value);
                        }
                    }
                }
            }
        }
    }
}

/// Interactive bot component cards rendered below a message's body/embeds.
pub fn message_cards(w: &Window, message: &ChatMessage) -> Option<El> {
    if message.deleted || message.cards.is_empty() {
        return None;
    }
    let look = &w.look;
    let mut stack = col().w_full().pt(4.0).gap(6.0);
    for (ci, card) in message.cards.iter().enumerate() {
        stack = stack.child(card_view(w, message, ci, card));
    }
    if let Some((failed_item, err)) = &w.client.state().interaction_failed
        && failed_item == &message.item
    {
        stack = stack.child(icebreak_rune_kit::form::error(look, err));
    }
    Some(stack)
}

fn card_view(w: &Window, message: &ChatMessage, ci: usize, card: &Card) -> El {
    let look = &w.look;
    if card.spoiler {
        let spoiler_key = format!("card-spoiler/{}/{ci}", message.item);
        if !w.revealed.contains(&spoiler_key) {
            let k = spoiler_key.clone();
            return row()
                .key(spoiler_key)
                .role("button")
                .label(tr("Spoiler"))
                .focusable(true)
                .px(10.0)
                .py(6.0)
                .radius(6.0)
                .fill(look.raised)
                .hover(look.hover)
                .child(
                    text(tr("Reveal spoiler card"))
                        .font(type_::SMALL)
                        .color(look.muted),
                )
                .on_press(move |w: &mut Window| {
                    w.revealed.insert(k.clone());
                });
        }
    }

    let mut content = col().grow(1.0).gap(6.0);
    for (ri, r) in card.rows.iter().enumerate() {
        content = content.child(card_row(w, message, ci, ri, r));
    }
    if let Some(accent) = card.color {
        row()
            .key(format!("card/{}/{ci}", message.item))
            .max_w(520.0)
            .radius(8.0)
            .fill(look.raised)
            .child(el().w(4.0).h_full().fill(rgb(accent)))
            .child(content.padding(10.0))
    } else {
        content
            .key(format!("card/{}/{ci}", message.item))
            .max_w(520.0)
    }
}

fn card_row(w: &Window, message: &ChatMessage, ci: usize, ri: usize, r: &CardRow) -> El {
    let look = &w.look;
    match r {
        CardRow::Text { text: body, beside } => {
            let mut r = row().w_full().items_center().gap(8.0).child(
                text(body.clone())
                    .font(type_::ROW)
                    .color(look.text)
                    .grow(1.0)
                    .wrap(),
            );
            if let Some(Beside::Button(btn)) = beside {
                r = r.child(card_button(
                    w,
                    &message.item,
                    format!("comp/btn/{}/{ci}/{ri}", message.item),
                    btn,
                ));
            }
            r
        }
        CardRow::Buttons(buttons) => {
            let mut r = row().w_full().gap(6.0).flex_wrap();
            for (bi, btn) in buttons.iter().enumerate() {
                r = r.child(card_button(
                    w,
                    &message.item,
                    format!("comp/btn/{}/{ci}/{ri}/{bi}", message.item),
                    btn,
                ));
            }
            r
        }
        CardRow::Select {
            text: label,
            disabled,
            custom_id,
            ..
        } => {
            let item = message.item.clone();
            let cid = custom_id.clone();
            let display = if label.is_empty() {
                tr("Make a selection").to_owned()
            } else {
                label.clone()
            };
            let mut trigger = row()
                .key(format!("comp/select/{}/{ci}/{ri}", message.item))
                .role("button")
                .label(&display)
                .focusable(!*disabled)
                .w_full()
                .max_w(400.0)
                .h(34.0)
                .px(10.0)
                .items_center()
                .gap(8.0)
                .radius(6.0)
                .fill(look.field)
                .child(
                    text(display)
                        .font(type_::ROW)
                        .color(if *disabled { look.faint } else { look.text })
                        .grow(1.0)
                        .truncate(),
                )
                .child(rune::icon(&icons::CHEVRON_DOWN, 14.0).color(look.muted));
            if !*disabled {
                trigger = trigger.hover(look.hover).on_press(move |w: &mut Window| {
                    w.dispatch(Action::Overlay(OverlayAction::OpenSelect {
                        item: item.clone(),
                        custom_id: cid.clone(),
                    }));
                });
            }
            trigger
        }
        CardRow::Separator { divider, large } => {
            let pad = if *large { 6.0 } else { 2.0 };
            if *divider {
                el().w_full().py(pad).child(line(look))
            } else {
                el().w_full().h(pad * 2.0)
            }
        }
        CardRow::Media(slot) => text(format!("[Attachment slot {slot}]"))
            .font(type_::SMALL)
            .color(look.muted),
        CardRow::Unknown => text(tr("Icebreak can't show this part of the message yet."))
            .font(type_::SMALL)
            .color(look.faint),
    }
}

fn card_button(w: &Window, item: &str, key: String, btn: &CardButton) -> El {
    let look = &w.look;
    let fill = match btn.style {
        ButtonStyle::Primary => look.accent,
        ButtonStyle::Success => rgb(0x248046),
        ButtonStyle::Danger => look.danger,
        ButtonStyle::Secondary | ButtonStyle::Link | ButtonStyle::Premium => look.raised,
    };
    let ink = match btn.style {
        ButtonStyle::Primary | ButtonStyle::Success => look.on_accent,
        ButtonStyle::Danger => look.on_danger,
        _ => look.text,
    };
    let label = if btn.style == ButtonStyle::Premium {
        tr("Open in Discord").to_owned()
    } else if btn.label.is_empty() {
        "Button".to_owned()
    } else if btn.style == ButtonStyle::Link {
        format!("{} ↗", btn.label)
    } else {
        btn.label.clone()
    };
    let mut el_btn = row()
        .key(key)
        .role("button")
        .label(&label)
        .focusable(!btn.disabled)
        .h(30.0)
        .px(12.0)
        .items_center()
        .radius(6.0)
        .fill(if btn.disabled { fill.alpha(0.45) } else { fill })
        .child(text(label).font(type_::SMALL).color(if btn.disabled {
            ink.alpha(0.6)
        } else {
            ink
        }));
    if !btn.disabled {
        let store = store_link(w, item, btn);
        if let Some(url) = btn.url.clone().or(store) {
            // By its label, which may name another site.
            let url = link_tip::titled(&btn.label, &url);
            el_btn = el_btn
                .hover(look.hover)
                .help(link_tip::element_tip(&url))
                .on_press(move |w: &mut Window| link_tip::open(w, &url));
        } else if let Some(cid) = &btn.custom_id {
            let item = item.to_owned();
            let cid = cid.clone();
            el_btn = el_btn.hover(look.hover).on_press(move |w: &mut Window| {
                w.dispatch(Action::Overlay(OverlayAction::UseButton {
                    item: item.clone(),
                    custom_id: cid.clone(),
                }));
            });
        }
    }
    el_btn
}

/// A premium button's page in Discord's store, for the app whose message
/// it is (a bot's message that doesn't say its app is the bot's own).
fn store_link(w: &Window, item: &str, btn: &CardButton) -> Option<String> {
    let sku = btn.sku_id.as_deref()?;
    let message = w.client.state().message(item)?;
    let app = message.application_id.clone().or_else(|| {
        message
            .bot
            .then(|| icebreak_model::ids::sender_of(&message.sender))
            .flatten()
            .map(str::to_owned)
    })?;
    Some(format!(
        "https://discord.com/application-directory/{app}/store/{sku}"
    ))
}
