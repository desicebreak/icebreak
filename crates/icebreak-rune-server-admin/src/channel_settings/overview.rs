//! Overview: the name, a voice channel's region override, and a text
//! channel's topic, slowmode and age restriction.

use icebreak_app_state::{Action, ChannelInput, ChannelSettingsScreen, PlaceAction, SLOWMODES};
use icebreak_model::chat::ChannelKind;
use icebreak_rune_kit::icons;
use icebreak_text::i18n::{later, tr};
use rune::{El, col, row, text};

use icebreak_rune_kit::{form, look::type_, ui::server_settings::Drop, window::Window};

/// Slowmode's choices as Overview names them, as [`SLOWMODES`] lists them.
const SLOWMODE_NAMES: [&str; 14] = [
    later("Off"),
    "5s",
    "10s",
    "15s",
    "30s",
    "1m",
    "2m",
    "5m",
    "10m",
    "15m",
    "30m",
    "1h",
    "2h",
    "6h",
];

pub(super) fn overview(w: &Window, core: &ChannelSettingsScreen) -> El {
    let look = &w.look;
    let Some((_, draft)) = &core.overview else {
        return col()
            .w_full()
            .gap(12.0)
            .child(form::note(look, tr("Loading...")));
    };
    let ready = !core.saving;
    let category = core.kind == ChannelKind::Category;
    let heading = if category {
        tr("Category name")
    } else {
        tr("Channel name")
    };
    let mut body = col().w_full().gap(20.0).child(form::group([
        form::heading(look, heading),
        form::field(
            look,
            &w.channel_settings_ui.name,
            "channel-settings/name",
            heading,
            "",
            |w| &mut w.channel_settings_ui.name,
        ),
    ]));

    if core.region_override {
        body = body.child(region(w, core, draft, ready));
    }

    if core.kind == ChannelKind::Text {
        let at = SLOWMODES
            .iter()
            .position(|&s| s == draft.slowmode)
            .unwrap_or(0);
        let slowmode = form::dropdown(
            w,
            Drop::Slowmode,
            SLOWMODE_NAMES
                .iter()
                .map(|name| tr(name).to_owned())
                .collect(),
            at,
            SLOWMODES
                .iter()
                .map(|&seconds| {
                    form::act(ChannelInput::Slowmode(seconds), |value| {
                        Action::Place(PlaceAction::ChannelSettings(value))
                    })
                })
                .collect(),
            ready,
        );
        body = body
            .child(form::group([
                form::heading(look, tr("Channel topic")),
                form::field(
                    look,
                    &w.channel_settings_ui.topic,
                    "channel-settings/topic",
                    tr("Channel topic"),
                    tr("Let everyone know how to use this channel!"),
                    |w| &mut w.channel_settings_ui.topic,
                ),
            ]))
            .child(form::group([
                form::heading(look, tr("Slowmode")),
                slowmode,
                form::note(
                    look,
                    tr("Members will be restricted to sending one message and creating one thread per this interval, unless they have Bypass Slowmode, Manage Channel or Manage Messages permissions."),
                ),
            ]))
            .child(form::switch(
                look,
                "channel-settings/nsfw",
                tr("Age-Restricted Channel"),
                Some(tr(
                    "Users will need to confirm they are of over legal age to view the content in this channel. Age-restricted channels are exempt from the explicit content filter.",
                )),
                draft.nsfw,
                ready.then(|| form::act(ChannelInput::Nsfw(!draft.nsfw), |value| Action::Place(PlaceAction::ChannelSettings(value)))),
            ));
    }
    body
}

/// Region Override: the chosen region, opening the list under it.
fn region(
    w: &Window,
    core: &ChannelSettingsScreen,
    draft: &icebreak_model::chat::ChannelSettings,
    ready: bool,
) -> El {
    let look = &w.look;
    let mut names = vec![tr("Automatic").to_owned()];
    names.extend(draft.voice_regions.iter().map(|region| region.name.clone()));
    let selected = match draft.rtc_region.as_deref() {
        None => 0,
        Some(id) => draft
            .voice_regions
            .iter()
            .position(|region| region.id == id)
            .map_or_else(
                || {
                    names.push(id.to_owned());
                    names.len() - 1
                },
                |index| index + 1,
            ),
    };
    let open = ready && core.region_picker;
    let shown = names[selected].clone();
    let mut picker = col().w_full().gap(4.0).child(
        row()
            .key("channel-settings/region-toggle")
            .role("button")
            .label(shown.as_str())
            .focusable(ready)
            .w_full()
            .h(40.0)
            .px(12.0)
            .items_center()
            .radius(6.0)
            .fill(look.field)
            .hover(look.hover)
            .on_press(|w: &mut Window| {
                w.dispatch(Action::Place(PlaceAction::ChannelSettings(
                    ChannelInput::ToggleRegionPicker,
                )));
            })
            .child(
                text(shown)
                    .font(type_::ROW)
                    .color(if ready { look.text } else { look.muted })
                    .grow(1.0)
                    .truncate(),
            )
            .child(
                rune::icon(
                    if open {
                        &icons::CHEVRON_UP
                    } else {
                        &icons::CHEVRON_DOWN
                    },
                    16.0,
                )
                .color(look.muted),
            ),
    );
    if open {
        let mut list = col()
            .w_full()
            .padding(4.0)
            .gap(2.0)
            .radius(6.0)
            .fill(look.raised);
        for (index, name) in names.iter().enumerate() {
            let region = index
                .checked_sub(1)
                .and_then(|i| draft.voice_regions.get(i))
                .map(|region| region.id.clone())
                .or_else(|| {
                    (index == names.len() - 1 && index > draft.voice_regions.len())
                        .then(|| draft.rtc_region.clone())
                        .flatten()
                });
            let key = match &region {
                Some(id) => format!("channel-settings/region/{id}"),
                None => "channel-settings/region/auto".to_owned(),
            };
            list = list.child(
                row()
                    .key(key)
                    .role("option")
                    .label(name.as_str())
                    .focusable(true)
                    .w_full()
                    .h(32.0)
                    .px(10.0)
                    .items_center()
                    .radius(4.0)
                    .fill(if index == selected {
                        look.active
                    } else {
                        look.raised
                    })
                    .hover(look.hover)
                    .on_press(move |w: &mut Window| {
                        w.dispatch(Action::Place(PlaceAction::ChannelSettings(
                            ChannelInput::Region(region.clone()),
                        )));
                    })
                    .child(
                        text(name.clone())
                            .font(type_::ROW)
                            .color(look.text)
                            .truncate(),
                    ),
            );
        }
        picker = picker.child(list);
    }
    let mut group = vec![
        form::heading(look, tr("Region override")),
        picker,
        form::note(
            look,
            tr(
                "Anyone in this channel will attempt to connect to the region you set, regardless of where they live. Regions affect voice and video quality. Leave it on Automatic and Discord will figure out what works best.",
            ),
        ),
    ];
    if draft.voice_regions_unavailable {
        group.push(form::note(
            look,
            tr("Couldn’t load available voice regions."),
        ));
    }
    form::group(group)
}
