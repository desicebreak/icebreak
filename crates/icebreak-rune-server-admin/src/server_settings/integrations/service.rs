//! Twitch's and YouTube's part of Integrations: what becomes of subscribers
//! whose subscription ends, counting them again, and connecting this
//! account's own channels.

use icebreak_app_state::{IntegrationsPage, ServerExtraInput};
use icebreak_protocol::chat::{GRACE_DAYS, LinkedAccount, ServiceRules, service_name};
use icebreak_rune_kit::{
    form, icons,
    look::Look,
    widgets::{Kind, small_button},
    window::Window,
};
use icebreak_text::i18n::{fill, tr, trn};
use rune::{El, col, row};

use super::{Drop, card, head, send};

fn with(rules: ServiceRules) -> form::Press {
    form::act(ServerExtraInput::ServiceRules(rules), send)
}

pub fn rules(w: &Window, page: &IntegrationsPage, rules: ServiceRules, key: &str) -> El {
    let look = &w.look;
    let free = !page.busy;
    let choice = |title: &str, kick: bool| form::Choice {
        title: title.to_owned(),
        meaning: None,
        colour: None,
        action: free.then(|| with(ServiceRules { kick, ..rules })),
    };
    let mut part = col()
        .w_full()
        .gap(10.0)
        .child(form::heading(look, tr("When a subscription ends")))
        .child(form::options(
            look,
            &format!("{key}/expired"),
            vec![
                choice(tr("Take the subscribers' role away"), false),
                choice(tr("Kick them from the server"), true),
            ],
            Some(usize::from(rules.kick)),
        ))
        .child(form::heading(look, tr("Grace period")))
        .child(form::dropdown(
            w,
            Drop::Grace,
            GRACE_DAYS
                .iter()
                .map(|days| trn("{n} day", "{n} days", *days as usize))
                .collect(),
            GRACE_DAYS
                .iter()
                .position(|days| *days == rules.grace_days)
                .unwrap_or_default(),
            GRACE_DAYS
                .iter()
                .map(|days| {
                    with(ServiceRules {
                        grace_days: *days,
                        ..rules
                    })
                })
                .collect(),
            free,
        ));
    if let Some(on) = rules.emoticons {
        part = part.child(form::switch(
            look,
            format!("{key}/emoticons"),
            tr("Sync Twitch emoji"),
            None,
            on,
            free.then(|| {
                with(ServiceRules {
                    emoticons: Some(!on),
                    ..rules
                })
            }),
        ));
    }
    part.child(row().child(form::gated(
        free,
        look,
        format!("{key}/sync"),
        tr("Sync Now"),
        Kind::Plain,
        |w| w.dispatch(send(ServerExtraInput::SyncService)),
    )))
}

/// An account of this account's own the server could connect.
pub fn connect(w: &Window, page: &IntegrationsPage, account: &LinkedAccount) -> El {
    let look: &Look = &w.look;
    let key = format!("server-settings/connect/{}/{}", account.kind, account.id);
    let (kind, id) = (account.kind.clone(), account.id.clone());
    let busy = page.busy;
    card(look, key.clone()).child(
        head(
            w,
            None,
            &account.name,
            vec![fill(
                tr("Your {} account, not connected to this server"),
                &[&service_name(&account.kind)],
            )],
        )
        .children(
            icebreak_rune_kit::services::icon(&account.kind)
                .map(|icon| icons::draw(icon, 20.0, look.secondary)),
        )
        .child(small_button(
            look,
            format!("{key}/connect"),
            if busy {
                tr("Working...")
            } else {
                tr("Connect")
            },
            Kind::Primary,
            move |w| {
                w.dispatch(send(ServerExtraInput::ConnectService {
                    kind: kind.clone(),
                    id: id.clone(),
                }));
            },
        )),
    )
}
