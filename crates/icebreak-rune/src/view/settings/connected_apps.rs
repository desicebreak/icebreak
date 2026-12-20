//! Connected Apps, as Discord's settings have it under Games & Apps: the
//! accounts on other services linked to this one, with a grid to link more,
//! then the apps it authorized. See "Connected Apps" in
//! docs/discord/people.md.

use std::rc::Rc;

use icebreak_core::{
    application::{Action, account_key},
    chat::{ADDABLE_SERVICES, AuthorizedApp, LinkedAccount, service_colour, service_name},
    i18n::{self, tr},
};
use rune::{El, TextEdit, col, el, row, text};

use super::Section;
use crate::{
    look::{rgb, type_},
    view::{
        kit::{Kind, avatar, small_button},
        profile_kit::section,
        server_settings::form,
    },
    window::Window,
};

/// A service's tile in the grid, and in a linked account's card.
const TILE: f32 = 44.0;
const CARD_TILE: f32 = 32.0;

/// What the page keeps of its own: the search, the app opened to show what
/// it may do, and the account or app whose unlinking or deauthorizing asks
/// to be sure.
#[derive(Default)]
pub struct AppsUi {
    pub search: TextEdit,
    pub expanded: Option<String>,
    /// A linked account's [`account_key`] or an app's id.
    pub confirming: Option<String>,
    /// The page was entered, and the core asked.
    asked: bool,
}

/// Entering the page asks Discord for the links and the apps, once.
pub fn sync(w: &mut Window) -> bool {
    let here = w.settings.open && w.settings.section == Section::ConnectedApps;
    if here && !w.areas.profile.apps.asked {
        w.areas.profile.apps.asked = true;
        w.dispatch(Action::LoadConnectedApps);
        return true;
    }
    if !here {
        w.areas.profile.apps.asked = false;
    }
    false
}

/// A service's tile: its initials on its brand colour.
fn tile(kind: &str, side: f32) -> El {
    let initials: String = service_name(kind)
        .split([' ', '.'])
        .filter_map(|word| word.chars().next())
        .take(2)
        .collect();
    el().size(side, side)
        .radius(side * 0.25)
        .fill(rgb(service_colour(kind)))
        .center()
        .child(
            text(initials)
                .font(type_::NAME)
                .color(rune::Color::srgb(0xffffff)),
        )
}

fn confirm_apps(w: &mut Window, key: Option<String>) {
    w.areas.profile.apps.confirming = key;
}

pub(super) fn page(w: &Window) -> El {
    let look = &w.look;
    let page = &w.client.state().connected_apps;
    let apps_ui = &w.areas.profile.apps;
    let mut about = col().w_full().gap(8.0).child(form::note(
        look,
        tr("These are accounts from other platforms. Connecting them here can unlock new features on Discord, like the ability to share what you're currently listening to, get paid safely and securely, and more."),
    ));
    if let Some(error) = page.error.as_deref() {
        about = about.child(
            row()
                .w_full()
                .gap(12.0)
                .items_center()
                .child(form::error(look, error).grow(1.0))
                .child(small_button(
                    look,
                    "apps/retry",
                    tr("Try again"),
                    Kind::Plain,
                    |w| w.dispatch(Action::LoadConnectedApps),
                )),
        );
    }
    let mut add = col().w_full().gap(8.0).child(
        text(tr("Add a new connection"))
            .font(type_::NAME)
            .color(look.text),
    );
    add = add.child(service_grid(w));
    if let Some(kind) = page.linked_in_browser.as_deref() {
        add = add.child(form::note(
            look,
            &i18n::fill(
                tr("Finish linking {} in your browser, signed in to Discord there. It shows here once Discord has it."),
                &[&service_name(kind)],
            ),
        ));
    }
    let mut connections = vec![about, add];
    if page.loading && page.accounts.is_empty() && page.apps.is_empty() {
        connections.push(form::note(look, tr("Loading...")));
        return col()
            .w_full()
            .gap(16.0)
            .child(section(look, tr("Connections"), connections));
    }
    if page.accounts.is_empty() {
        connections.push(
            col()
                .w_full()
                .gap(4.0)
                .child(
                    text(tr("No Connections"))
                        .font(type_::NAME)
                        .color(look.text),
                )
                .child(form::note(
                    look,
                    tr("Connect your accounts to unlock special Discord integrations"),
                )),
        );
    }
    for account in &page.accounts {
        connections.push(account_card(w, account));
    }

    let mut apps = vec![
        col()
            .w_full()
            .gap(8.0)
            .child(form::note(
                look,
                tr("These include third-party services you've given permission to access your Discord account. You can review what each app can do and revoke access anytime."),
            ))
            .child(form::field(
                look,
                &apps_ui.search,
                "apps/search",
                tr("Search installed apps"),
                tr("Search installed apps"),
                |w| &mut w.areas.profile.apps.search,
            )),
    ];
    let search = apps_ui.search.text.trim().to_lowercase();
    let shown: Vec<&AuthorizedApp> = page
        .apps
        .iter()
        .filter(|app| search.is_empty() || app.name.to_lowercase().contains(&search))
        .collect();
    if shown.is_empty() {
        apps.push(form::note(
            look,
            if page.apps.is_empty() {
                tr("You haven't authorized any apps.")
            } else {
                tr("No apps match your search.")
            },
        ));
    }
    for app in shown {
        apps.push(app_card(w, app));
    }
    col()
        .w_full()
        .gap(16.0)
        .child(section(look, tr("Connections"), connections))
        .child(section(look, tr("Authorized apps"), apps))
}

/// The services to link, those already linked last, each naming itself.
fn service_grid(w: &Window) -> El {
    let look = &w.look;
    let page = &w.client.state().connected_apps;
    let linking = page.linking.is_some();
    let mut kinds: Vec<&str> = ADDABLE_SERVICES.to_vec();
    kinds.sort_by_key(|kind| page.accounts.iter().any(|account| account.kind == *kind));
    let mut grid = row().w_full().gap(8.0).flex_wrap();
    for kind in kinds {
        let mut face = row()
            .key(format!("apps/link/{kind}"))
            .role("button")
            .label(service_name(kind))
            .focusable(!linking)
            .padding(4.0)
            .radius(8.0)
            .hover(look.hover)
            .child(tile(kind, TILE));
        if !linking {
            let kind = kind.to_owned();
            face =
                face.on_press(move |w: &mut Window| w.dispatch(Action::LinkAccount(kind.clone())));
        }
        grid = grid.child(face);
    }
    grid
}

/// A switch pressing `act`, which is built again each press.
fn switch(w: &Window, key: &str, label: &str, on: bool, act: Option<Rc<dyn Fn() -> Action>>) -> El {
    form::switch(&w.look, key, label, None, on, act)
}

fn account_card(w: &Window, account: &LinkedAccount) -> El {
    let look = &w.look;
    let key = account_key(&account.kind, &account.id);
    let busy = w.client.state().connected_apps.busy.contains(&key);
    let confirming = w.areas.profile.apps.confirming.as_deref() == Some(key.as_str());
    let (kind, id) = (account.kind.clone(), account.id.clone());
    let mut name = row().gap(6.0).items_center().child(
        text(&account.name)
            .font(type_::NAME)
            .color(look.text)
            .truncate(),
    );
    if account.verified {
        name = name.child(text("✓").font(type_::SMALL).color(look.secondary));
    }
    let mut remove = row()
        .key(format!("apps/disconnect/{key}"))
        .role("button")
        .label(tr("Disconnect"))
        .focusable(!busy && !confirming)
        .size(28.0, 28.0)
        .center()
        .radius(14.0)
        .child(text("×").font(type_::TITLE).color(look.secondary));
    if !busy && !confirming {
        let key = key.clone();
        remove = remove
            .hover(look.hover)
            .on_press(move |w: &mut Window| confirm_apps(w, Some(key.clone())));
    }
    let head = row()
        .w_full()
        .gap(12.0)
        .items_center()
        .child(tile(&account.kind, CARD_TILE))
        .child(
            col().grow(1.0).min_w(0.0).gap(2.0).child(name).child(
                text(service_name(&account.kind))
                    .font(type_::SMALL)
                    .color(look.secondary),
            ),
        )
        .child(remove);
    let mut body = col().w_full().gap(12.0).child(head);
    if confirming {
        let service = service_name(&account.kind);
        let (kind, id) = (kind.clone(), id.clone());
        body = body.child(confirm(
            w,
            "apps/unlink",
            &i18n::fill(tr("Unlink {}"), &[&service]),
            &i18n::fill(
                tr("You will no longer be able to access features of the \"{}\" connection on your Discord account. You will also be removed from servers that require it."),
                &[&service],
            ),
            tr("Unlink"),
            (!busy).then(|| {
                Box::new(move |w: &mut Window| {
                    w.areas.profile.apps.confirming = None;
                    w.dispatch(Action::RemoveLinkedAccount {
                        kind: kind.clone(),
                        id: id.clone(),
                    });
                }) as Sure
            }),
        ));
    }
    if account.revoked {
        body = body.child(form::error(
            look,
            tr("Discord no longer trusts this link. Remove it and link the account again."),
        ));
    }
    let toggle = |profile: bool, on: bool| -> Option<Rc<dyn Fn() -> Action>> {
        let (kind, id) = (kind.clone(), id.clone());
        (!busy).then(|| {
            Rc::new(move || Action::SetLinkedAccount {
                kind: kind.clone(),
                id: id.clone(),
                on_profile: profile.then_some(on),
                show_activity: (!profile).then_some(on),
            }) as Rc<dyn Fn() -> Action>
        })
    };
    body = body.child(switch(
        w,
        &format!("apps/profile/{key}"),
        tr("Display on profile"),
        account.on_profile,
        toggle(true, !account.on_profile),
    ));
    if account.has_activity {
        body = body.child(switch(
            w,
            &format!("apps/status/{key}"),
            &i18n::fill(
                tr("Display {} as your status"),
                &[&service_name(&account.kind)],
            ),
            account.show_activity,
            toggle(false, !account.show_activity),
        ));
    }
    body
}

fn app_card(w: &Window, app: &AuthorizedApp) -> El {
    let look = &w.look;
    let ui = &w.areas.profile.apps;
    let expanded = ui.expanded.as_deref() == Some(app.id.as_str());
    let busy = w.client.state().connected_apps.busy.contains(&app.id);
    let confirming = ui.confirming.as_deref() == Some(app.id.as_str());
    let authorized = icebreak_core::clock::day(app.authorized_ms / 1000);
    let id = app.id.clone();
    let head = row()
        .w_full()
        .gap(12.0)
        .items_center()
        .child(avatar(
            w,
            app.icon.as_deref(),
            &app.name,
            40.0,
            None,
            look.raised,
        ))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .gap(2.0)
                .child(
                    text(&app.name)
                        .font(type_::NAME)
                        .color(look.text)
                        .truncate(),
                )
                .child(
                    text(i18n::fill(tr("Authorized on {}"), &[&authorized]))
                        .font(type_::SMALL)
                        .color(look.secondary),
                ),
        )
        .child(small_button(
            look,
            format!("apps/expand/{}", app.id),
            if expanded { tr("Less") } else { tr("More") },
            Kind::Plain,
            move |w| {
                let ui = &mut w.areas.profile.apps;
                ui.expanded = (ui.expanded.as_ref() != Some(&id)).then(|| id.clone());
            },
        ));
    let mut body = col().w_full().gap(12.0).child(head);
    if !expanded {
        return body;
    }
    if !app.description.is_empty() {
        body = body.child(form::heading(look, tr("About"))).child(
            text(&app.description)
                .font(type_::ROW)
                .color(look.text)
                .wrap(),
        );
    }
    let mut links = row().gap(8.0);
    let mut any = false;
    for (index, (label, url)) in [
        (tr("Terms of Service"), app.terms_url.as_ref()),
        (tr("Privacy Policy"), app.privacy_url.as_ref()),
    ]
    .into_iter()
    .enumerate()
    {
        if let Some(url) = url {
            let url = url.clone();
            any = true;
            links = links.child(
                small_button(
                    look,
                    format!("apps/link-{index}/{}", app.id),
                    label,
                    Kind::Plain,
                    |_| {},
                )
                .on_press(move |_: &mut Window, tx: &mut rune::Tx| {
                    let _ = tx.open_url(&url);
                }),
            );
        }
    }
    if any {
        body = body.child(links);
    }
    body = body.child(form::heading(
        look,
        &i18n::trn(
            "Permissions: {n} permission enabled",
            "Permissions: {n} permissions enabled",
            app.permissions.len(),
        ),
    ));
    let mut permissions = col().w_full().gap(6.0);
    for permission in &app.permissions {
        permissions = permissions.child(
            row()
                .gap(8.0)
                .items_center()
                .child(text("✓").font(type_::SMALL).color(look.secondary))
                .child(text(permission).font(type_::ROW).color(look.text).wrap()),
        );
    }
    body = body.child(permissions);
    let ask = app.id.clone();
    body = body.child(row().w_full().justify_end().child(small_button(
        look,
        format!("apps/deauthorize/{}", app.id),
        if busy {
            tr("Deauthorizing...")
        } else {
            tr("Deauthorize")
        },
        Kind::Danger,
        move |w| {
            if !busy && !confirming {
                confirm_apps(w, Some(ask.clone()));
            }
        },
    )));
    if confirming {
        let id = app.id.clone();
        body = body.child(confirm(
            w,
            "apps/deauthorize-sure",
            tr("Deauthorize Application"),
            &i18n::fill(
                tr("This action will remove the link between your Discord account and {}"),
                &[&app.name],
            ),
            tr("Deauthorize"),
            (!busy).then(|| {
                Box::new(move |w: &mut Window| {
                    w.areas.profile.apps.confirming = None;
                    w.dispatch(Action::Deauthorize(id.clone()));
                }) as Sure
            }),
        ));
    }
    body
}

/// The question Discord's client asks before unlinking or deauthorizing,
/// in the card: its title, what it means, Cancel and the red button that
/// does it.
/// What the sure button does, none while it can't.
type Sure = Box<dyn Fn(&mut Window)>;

fn confirm(w: &Window, key: &str, title: &str, words: &str, label: &str, sure: Option<Sure>) -> El {
    let look = &w.look;
    let mut buttons = row().w_full().gap(8.0).justify_end().child(small_button(
        look,
        format!("{key}/cancel"),
        tr("Cancel"),
        Kind::Plain,
        |w| confirm_apps(w, None),
    ));
    if let Some(sure) = sure {
        buttons = buttons.child(small_button(
            look,
            format!("{key}/yes"),
            label,
            Kind::Danger,
            move |w| sure(w),
        ));
    }
    col()
        .w_full()
        .gap(8.0)
        .child(text(title.to_owned()).font(type_::NAME).color(look.text))
        .child(form::note(look, words))
        .child(buttons)
}
