//! The Server Widget: its switch and its invite's channel, and, once Discord
//! has it on, its image in each of Discord's styles and what a website needs
//! to show it.

use icebreak_app_admin::prelude::*;
use icebreak_app_state::{
    EngagementPage, ServerSettings, SettingsChoice, SettingsToggle, network_id,
};
use icebreak_protocol::chat::ServerWidget;
use icebreak_rune_kit::{form, icons, look::type_, pictures::image_fit, window::Window};
use icebreak_text::i18n::{later, tr};
use rune::{El, SurfaceFit, row, text};

use super::{Drop, channel_dropdown, choice, titled, toggle};

/// What each of Discord's image styles is called.
const STYLES: [&str; icebreak_app_state::WIDGET_STYLES.len()] = [
    later("Shield"),
    later("Banner 1"),
    later("Banner 2"),
    later("Banner 3"),
    later("Banner 4"),
];

/// The room the image has at least, so choosing another style moves little.
const PREVIEW: f32 = 120.0;

/// The widget's switch, the channel its invite leads to, and, once Discord
/// has it on, what a website needs to show it.
pub(super) fn server_widget(
    w: &Window,
    core: &ServerSettings,
    page: &EngagementPage,
    widget: &ServerWidget,
) -> El {
    let look = &w.look;
    let ready = !core.saving;
    let channels = w.client.app.settings_channels(&core.server, false);
    let mut parts = vec![
        form::switch(
            look,
            "server-settings/widget",
            tr("Enable Server Widget"),
            None,
            widget.enabled,
            ready.then(|| toggle(SettingsToggle::Widget)),
        ),
        form::note(
            look,
            tr(
                "By enabling the widget, your server profile will be visible to others outside your server members. You can control Profile privacy in Server Settings > Profile.",
            ),
        ),
        form::heading(look, tr("Invite channel")),
        channel_dropdown(
            w,
            Drop::WidgetChannel,
            tr("No Invite"),
            &channels,
            widget.channel.as_deref(),
            SettingsChoice::WidgetChannel,
            ready,
        ),
    ];
    if let Some(image) = &page.widget_image {
        parts.extend(on_a_website(w, core, page, image));
    }
    titled(
        w,
        tr("Server Widget"),
        tr(
            "Embed an HTML widget on your website to display your online members, voice channels and invite link.",
        ),
        parts,
    )
}

/// A text to copy, under its name.
fn copied(w: &Window, key: &'static str, name: &str, words: String) -> El {
    let look = &w.look;
    let done = w.server_settings_ui.copied.as_ref() == Some(&words);
    let (icon, label) = if done {
        (&icons::CHECK, tr("Copied"))
    } else {
        (&icons::COPY, tr("Copy"))
    };
    let shown = text(words.clone())
        .font(type_::MENU)
        .color(look.text)
        .selectable(true)
        .grow(1.0)
        .min_w(0.0)
        .truncate();
    let copy = row()
        .key(format!("server-settings/{key}/copy"))
        .role("button")
        .label(format!("{label}: {name}"))
        .help(label)
        .focusable(true)
        .size(32.0, 32.0)
        .center()
        .radius(6.0)
        .hover(look.hover)
        .child(icons::draw(icon, 16.0, look.secondary))
        .on_press(move |w: &mut Window, tx: &mut rune::Tx| {
            tx.copy(words.clone());
            w.server_settings_ui.copied = Some(words.clone());
        });
    form::group([
        form::heading(look, name),
        row()
            .w_full()
            .h(40.0)
            .pl(12.0)
            .pr(4.0)
            .gap(8.0)
            .items_center()
            .radius(6.0)
            .fill(look.field)
            .child(shown)
            .child(copy),
    ])
}

/// The image's style, the image itself, and the addresses and code to copy.
fn on_a_website(w: &Window, core: &ServerSettings, page: &EngagementPage, image: &str) -> Vec<El> {
    let look = &w.look;
    let picture = w.client.state().pictures.get(image).and_then(|picture| {
        let (width, height) = (picture.width as f32, picture.height as f32);
        let shown = image_fit(picture, SurfaceFit::Fit)?;
        Some(
            shown
                .key("server-settings/widget-preview")
                .role("image")
                .label(tr("Widget image"))
                .w(width)
                .max_w_full()
                .aspect_ratio(width / height.max(1.0)),
        )
    });
    let preview = row()
        .w_full()
        .min_h(PREVIEW)
        .padding(16.0)
        .center()
        .radius(8.0)
        .fill(look.field)
        .child(
            picture.unwrap_or_else(|| text(tr("Loading...")).font(type_::SMALL).color(look.muted)),
        );
    let styles = form::segments(
        w,
        "server-settings/widget-style",
        &STYLES.map(tr),
        page.widget_style,
        (0..STYLES.len())
            .map(|style| choice(SettingsChoice::WidgetStyle(style)))
            .collect(),
    );
    let mut parts = vec![
        form::heading(look, tr("Widget image")),
        styles,
        preview,
        copied(w, "widget-image", tr("Image address"), image.to_owned()),
    ];
    match &page.invite {
        Some(code) => {
            let link = format!("https://discord.gg/{code}");
            parts.extend([
                copied(
                    w,
                    "widget-markdown",
                    tr("Markdown"),
                    format!("[![Discord]({image})]({link})"),
                ),
                copied(
                    w,
                    "widget-html",
                    tr("HTML"),
                    format!("<a href=\"{link}\"><img src=\"{image}\" alt=\"Discord\"></a>"),
                ),
            ]);
        }
        None => parts.push(form::note(
            look,
            tr("Create an invite that never expires to get the image as a link to your server."),
        )),
    }
    parts.extend([
        copied(
            w,
            "widget-id",
            tr("Server ID"),
            network_id(&core.server).to_owned(),
        ),
        copied(
            w,
            "widget-json",
            tr("JSON API"),
            format!("{}.json", page.original.widget_address),
        ),
    ]);
    parts
}
