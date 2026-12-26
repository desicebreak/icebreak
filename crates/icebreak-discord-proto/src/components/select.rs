use super::*;

/// A select menu, by the options it picks by default or its placeholder.
pub(super) fn select(component: &Value, from_embed: bool) -> Row {
    let options: Vec<SelectOption> = component["options"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|option| {
            Some(SelectOption {
                label: option["label"].as_str()?.to_owned(),
                value: option["value"].as_str()?.to_owned(),
                description: option["description"].as_str().map(str::to_owned),
                default: option["default"].as_bool().unwrap_or(false),
                emoji: emoji(&option["emoji"]),
            })
        })
        .collect();
    // As Discord shows the options picked: each with its emoji.
    let picked: Vec<String> = options
        .iter()
        .filter(|option| option.default)
        .map(|option| match &option.emoji {
            Some(emoji) => format!("{emoji} {}", option.label),
            None => option.label.clone(),
        })
        .collect();
    let text = if picked.is_empty() {
        component["placeholder"]
            .as_str()
            .unwrap_or("Make a selection")
            .to_owned()
    } else {
        picked.join(", ")
    };
    Row::Select {
        text,
        disabled: from_embed || component["disabled"].as_bool().unwrap_or(false),
        kind: component["type"].as_u64().unwrap_or_default(),
        custom_id: component["custom_id"]
            .as_str()
            .unwrap_or_default()
            .to_owned(),
        options,
        defaults: component["default_values"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|value| value["id"].as_str().map(str::to_owned))
            .collect(),
        channel_types: component["channel_types"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_u64)
            .collect(),
        min_values: component["min_values"].as_u64().unwrap_or(1),
        max_values: component["max_values"].as_u64().unwrap_or(1),
    }
}

/// A picture or video of a gallery or thumbnail, from its unfurled media
/// item, fitted into `size`. Discord's proxy must have it. For component
/// embeds, `url` and `video_url` also use Discord's proxy so Icebreak never
/// contacts the linked site.
pub(super) fn media(
    item: &Value,
    slot: usize,
    size: (u64, u64),
    spoiler: bool,
    from_embed: bool,
) -> Option<Attachment> {
    let proxy = item["proxy_url"].as_str()?;
    let url = item["url"].as_str().unwrap_or(proxy);
    let target = if from_embed { proxy } else { url };
    let video = item["content_type"]
        .as_str()
        .is_some_and(|kind| kind.starts_with("video/"));
    let side = |name: &str| u32::try_from(item[name].as_u64()?).ok();
    Some(Attachment {
        name: crate::embed::file_name(url).unwrap_or("image").to_owned(),
        size: None,
        url: target.into(),
        image: !video,
        dimensions: side("width").zip(side("height")),
        // A video's poster is its first frame alone.
        preview_url: preview_url(item, size.0, size.1, !video)
            .or_else(|| (from_embed && !video).then(|| proxy.to_owned())),
        view_url: (!video)
            .then(|| {
                scaled_url(item, VIEW_WIDTH, VIEW_HEIGHT, true)
                    .or_else(|| from_embed.then(|| proxy.to_owned()))
            })
            .flatten(),
        still_url: None,
        video_url: video.then(|| target.to_owned()),
        audio: false,
        link_url: None,
        animated: !video && animated(item),
        shown: Shown::Component(slot),
        from_embed,
        spoiler: spoiler || item["flags"].as_u64().unwrap_or_default() & IS_SPOILER != 0,
        description: None,
    })
}

/// A file component's attachment, which shows as a file card.
pub(super) fn file(
    component: &Value,
    slot: usize,
    spoiler: bool,
    from_embed: bool,
) -> Option<Attachment> {
    let file = &component["file"];
    let url = if from_embed {
        file["proxy_url"].as_str()?
    } else {
        file["url"].as_str()?
    };
    let name = component["name"]
        .as_str()
        .or_else(|| crate::embed::file_name(url))
        .unwrap_or("file");
    Some(Attachment {
        name: name.to_owned(),
        size: component["size"].as_u64(),
        url: url.into(),
        image: false,
        dimensions: None,
        preview_url: None,
        view_url: None,
        still_url: None,
        video_url: None,
        audio: false,
        link_url: None,
        animated: false,
        shown: Shown::Component(slot),
        from_embed,
        spoiler,
        description: None,
    })
}
