//! Modal dialog for starting a new DM (`AppState::new_dm`).

use icebreak_app_state::{Action, NewDm};
use icebreak_model::chat::Contact;
use icebreak_rune_kit::icons;
use icebreak_text::i18n::tr;
use rune::{Align, El, ScrollSpec, col, el, row, text, text_input};

use icebreak_rune_kit::widgets::{Kind, avatar};
use icebreak_rune_kit::{
    look::{rgb, type_},
    window::Window,
};

/// Modal dialog for starting a new DM (`AppState::new_dm`).
pub fn modal(w: &Window, dm: &NewDm) -> El {
    let look = &w.look;
    let header = row()
        .w_full()
        .items_center()
        .child(
            text("Start a conversation")
                .font(type_::TITLE)
                .color(look.text)
                .grow(1.0),
        )
        .child(icons::icon_button(
            look,
            "new-dm/close",
            &icons::X,
            tr("Close"),
            Kind::Plain,
            |w| {
                w.dispatch(Action::CloseNewDm);
            },
        ));

    let search = text_input(&w.composer_tools.new_dm_query, type_::ROW)
        .key("new-dm/query")
        .label(tr("Search"))
        .placeholder(
            if icebreak_app_state::signs_in(icebreak_model::network::Network::Matrix) {
                tr("Find a friend, or type a Matrix id")
            } else {
                tr("Find a friend")
            },
            look.faint,
        )
        .align_y(Align::Center)
        .color(look.text)
        .w_full()
        .h(36.0)
        .px(10.0)
        .radius(6.0)
        .fill(look.field)
        .on_edit(|w: &mut Window| &mut w.composer_tools.new_dm_query);

    let mut list = col().w_full().gap(4.0);
    let contacts: Vec<&Contact> = dm.discord.iter().chain(&dm.matrix).collect();
    let matrix = icebreak_app_state::signs_in(icebreak_model::network::Network::Matrix);
    if contacts.is_empty() {
        let note = if let Some(error) = &dm.error {
            error.as_str()
        } else if dm.starting {
            tr("Starting the conversation...")
        } else if dm.query.trim().is_empty() {
            if matrix {
                tr(
                    "Type a name to find people you know on Discord, or a full Matrix id such as @name:example.org.",
                )
            } else {
                tr("Type a name to find people you know on Discord.")
            }
        } else if matrix {
            tr("No one found. For Matrix, type a full id such as @name:example.org.")
        } else {
            tr("No one found.")
        };
        list = list.child(text(note).wrap().font(type_::ROW).color(look.muted));
    } else {
        for contact in contacts {
            let picked = contact.clone();
            list = list.child(
                row()
                    .key(format!("new-dm/contact/{}", contact.id))
                    .role("button")
                    .label(&contact.name)
                    .focusable(true)
                    .w_full()
                    .padding(8.0)
                    .gap(10.0)
                    .items_center()
                    .radius(8.0)
                    .fill(look.raised)
                    .hover(look.hover)
                    .on_press(move |w: &mut Window| w.dispatch(Action::StartDm(picked.clone())))
                    .child(avatar(
                        w,
                        contact.avatar.as_deref(),
                        &contact.name,
                        28.0,
                        None,
                        look.raised,
                    ))
                    .child(
                        col()
                            .grow(1.0)
                            .min_w(0.0)
                            .child(
                                text(contact.name.clone())
                                    .font(type_::NAME)
                                    .color(look.text)
                                    .truncate(),
                            )
                            .child(
                                text(contact.detail.clone())
                                    .font(type_::SMALL)
                                    .color(look.muted)
                                    .truncate(),
                            ),
                    ),
            );
        }
    }

    let mut modal = icebreak_rune_kit::widgets::modal_card(w, "new-dm/modal", 420.0, 440.0)
        .gap(12.0)
        .child(header)
        .child(search);
    if let Some(err) = &dm.error {
        modal = modal.child(text(err.clone()).font(type_::SMALL).color(look.danger));
    }
    modal = modal.child(
        col()
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .scroll(ScrollSpec {
                stick_bottom: false,
            })
            .child(list),
    );

    el().w_full()
        .h_full()
        .absolute(0.0, 0.0)
        .child(
            el().key("new-dm/backdrop")
                .w_full()
                .h_full()
                .absolute(0.0, 0.0)
                .fill(rgb(0x000000).alpha(0.55))
                .on_press(|w: &mut Window| w.dispatch(Action::CloseNewDm)),
        )
        .child(el().w_full().h_full().center().child(modal))
}
