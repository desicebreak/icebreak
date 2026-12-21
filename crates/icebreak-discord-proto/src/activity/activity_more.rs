use super::*;

pub(super) fn activity(activity: &Value) -> Option<Activity> {
    let kind = match activity["type"].as_u64()? {
        0 => Kind::Playing,
        1 => Kind::Streaming,
        2 => Kind::Listening,
        3 => Kind::Watching,
        5 => Kind::Competing,
        6 => Kind::Hang,
        _ => return None,
    };
    let text = |field: &str| {
        activity[field]
            .as_str()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(Box::from)
    };
    let application_id = text("application_id");
    let timestamps = &activity["timestamps"];
    let assets = &activity["assets"];
    let image = |field: &str| {
        assets[field]
            .as_str()
            .and_then(|key| image(application_id.as_deref(), key))
    };
    let (name, details, emoji) = if kind == Kind::Hang {
        let emoji = custom_emoji(&activity["emoji"]);
        match activity["state"].as_str() {
            Some("custom") => (text("details")?, None, emoji),
            Some(state) => (hang_words(state).into(), None, emoji),
            None => return None,
        }
    } else {
        (text("name")?, text("details"), None)
    };
    let party = activity["party"]["size"]
        .as_array()
        .and_then(|size| Some((size.first()?.as_u64()?, size.get(1)?.as_u64()?)));
    Some(Activity {
        kind,
        name,
        details,
        state: if kind == Kind::Hang {
            None
        } else {
            text("state")
        },
        party,
        party_id: activity["party"]["id"]
            .as_str()
            .filter(|id| !id.is_empty())
            .map(Into::into),
        start: time(&timestamps["start"]),
        end: time(&timestamps["end"]),
        // A game Discord detected has no pictures, but its icon.
        large_image: image("large_image").or_else(|| {
            application_id
                .as_deref()
                .filter(|id| id.bytes().all(|byte| byte.is_ascii_digit()))
                .map(|id| format!("{ICON}{id}").into())
        }),
        large_text: assets["large_text"]
            .as_str()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(Box::from),
        small_image: image("small_image"),
        small_text: assets["small_text"]
            .as_str()
            .map(str::trim)
            .filter(|text| !text.is_empty())
            .map(Box::from),
        url: text("url").filter(|url| url.starts_with("https://")),
        link: spotify_link(activity),
        emoji,
        created: time(&activity["created_at"]),
        display: match activity["status_display_type"].as_u64() {
            Some(0) => Some(Display::Name),
            Some(1) => Some(Display::State),
            Some(2) => Some(Display::Details),
            _ => None,
        },
        console: match activity["platform"].as_str() {
            Some("xbox") => Some(Console::Xbox),
            Some("ps4" | "ps5") => Some(Console::PlayStation),
            _ => None,
        },
        buttons: buttons(activity).map(|list| {
            Box::new(RichButtons {
                list,
                metadata: has_metadata(activity),
                session_id: text("session_id"),
            })
        }),
        application_id,
    })
}

/// An activity's Rich Presence buttons, the first two; none without any.
/// Presences, others' and this account's own, carry the labels as strings,
/// and the addresses only sometimes, in `metadata.button_urls` in the same
/// order. Only web addresses are kept, and a button without one still
/// shows. Each keeps its place, which the addresses Discord gives later
/// follow.
pub(super) fn buttons(activity: &Value) -> Option<Box<[ActivityButton]>> {
    let urls = &activity["metadata"]["button_urls"];
    let list: Box<[ActivityButton]> = activity["buttons"]
        .as_array()?
        .iter()
        .take(BUTTONS)
        .enumerate()
        .filter_map(|(index, label)| {
            Some(ActivityButton {
                label: label.as_str()?.trim().into(),
                url: web_address(urls[index].as_str()),
            })
        })
        .collect();
    (!list.is_empty()).then_some(list)
}

/// Whether the presence carried any metadata, as Discord's client asks
/// before it reads the buttons' addresses from there.
pub(super) fn has_metadata(activity: &Value) -> bool {
    activity["metadata"]
        .as_object()
        .is_some_and(|metadata| !metadata.is_empty())
}

/// The addresses Discord gives for an activity's buttons, in their order,
/// from its metadata (`GET /users/{id}/sessions/{session}/activities/{id}/metadata`):
/// none for a button whose address is missing or isn't a web address.
pub fn button_urls(metadata: &Value) -> Box<[Option<Box<str>>]> {
    metadata["button_urls"]
        .as_array()
        .into_iter()
        .flatten()
        .take(BUTTONS)
        .map(|url| web_address(url.as_str()))
        .collect()
}

/// `url` when it's a web address, the only kind a button opens.
pub(super) fn web_address(url: Option<&str>) -> Option<Box<str>> {
    url.map(str::trim)
        .filter(|url| url.starts_with("https://") || url.starts_with("http://"))
        .map(Box::from)
}

/// A Spotify song's or episode's page, from the activity's `sync_id`, as
/// Discord's client opens it from the title.
pub(super) fn spotify_link(activity: &Value) -> Option<Box<str>> {
    if activity["type"] != 2 || activity["name"] != "Spotify" {
        return None;
    }
    let id = activity["sync_id"]
        .as_str()
        .filter(|id| !id.is_empty() && id.bytes().all(|byte| byte.is_ascii_alphanumeric()))?;
    let kind = match activity["metadata"]["type"].as_str() {
        Some("episode") => "episode",
        _ => "track",
    };
    Some(format!("https://open.spotify.com/{kind}/{id}").into())
}

/// A timestamp, which Discord sends as a number or a string of one.
pub(super) fn time(value: &Value) -> Option<u64> {
    value
        .as_u64()
        .or_else(|| value.as_str()?.parse().ok())
        .filter(|&time| time > 0)
}

/// A Hang status's words for one of Discord's preset states.
pub(super) fn hang_words(state: &str) -> &'static str {
    match state.split(':').next().unwrap_or_default() {
        "chilling" => "Chilling",
        "gaming" => "Gaming",
        "focusing" => "Focusing",
        "brb" => "Be right back",
        "eating" => "Eating",
        "watching" => "Watching stuff",
        _ => "Hanging out",
    }
}

/// An emoji object as a status writes it: Unicode, or `<:name:id>`.
pub(super) fn custom_emoji(emoji: &Value) -> Option<Box<str>> {
    match (emoji["name"].as_str(), emoji["id"].as_str()) {
        (name, Some(id)) => Some(
            format!(
                "<{}:{}:{id}>",
                if emoji["animated"] == true { "a" } else { "" },
                name.unwrap_or("emoji"),
            )
            .into(),
        ),
        (Some(name), None) if !name.is_empty() => Some(name.into()),
        _ => None,
    }
}

/// The address of an activity's picture from its key: an application's
/// asset, an image through Discord's media proxy, or Spotify's, YouTube's or
/// Twitch's. Anyone may set these keys, so only plain ones resolve.
pub(super) fn image(application: Option<&str>, key: &str) -> Option<Box<str>> {
    asset(application, key)
}

/// The address of a picture from its key; see [`image`].
pub(crate) fn asset(application: Option<&str>, key: &str) -> Option<Box<str>> {
    let plain = |text: &str, extra: &[u8]| {
        !text.is_empty()
            && !text.contains("..")
            && text.bytes().all(|byte| {
                byte.is_ascii_alphanumeric() || b"-_".contains(&byte) || extra.contains(&byte)
            })
    };
    let url = if let Some(path) = key.strip_prefix("mp:") {
        if !plain(path, b"./%=&?:+~") {
            return None;
        }
        format!("{}/{path}", ready::media())
    } else if let Some((service, id)) = key.split_once(':') {
        if !plain(id, b"") {
            return None;
        }
        let test = client::test_server();
        match (service, test) {
            ("spotify", None) => format!("https://i.scdn.co/image/{id}"),
            ("youtube", None) => format!("https://i.ytimg.com/vi/{id}/hqdefault.jpg"),
            ("twitch", None) => {
                format!("https://static-cdn.jtvnw.net/previews-ttv/live_user_{id}-320x180.jpg")
            }
            ("spotify" | "youtube" | "twitch", Some(server)) => format!("{server}/{service}/{id}"),
            _ => return None,
        }
    } else {
        let application = application.filter(|id| id.bytes().all(|byte| byte.is_ascii_digit()))?;
        if !plain(key, b"") {
            return None;
        }
        format!(
            "{}/app-assets/{application}/{key}.png?size=160",
            ready::cdn()
        )
    };
    Some(url.into())
}

/// An address standing for an application's icon, once it's named by id.
pub(crate) fn application_icon(id: &str) -> Option<Box<str>> {
    id.bytes()
        .all(|byte| byte.is_ascii_digit())
        .then(|| format!("{ICON}{id}").into())
}

/// The application whose icon an address of [`ICON`] stands for.
pub fn icon_application(url: &str) -> Option<&str> {
    url.strip_prefix(ICON)
}

/// The address of an application's icon, from its public object.
pub fn icon_url(application: &Value) -> Option<String> {
    let (id, icon) = (application["id"].as_str()?, application["icon"].as_str()?);
    let plain =
        |text: &str| !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_alphanumeric());
    (plain(id) && plain(icon))
        .then(|| format!("{}/app-icons/{id}/{icon}.png?size=160", ready::cdn()))
}

/// The address of a smaller copy of an activity's picture, for where it shows
/// small: decoded, Spotify's 640px cover takes 1.6 MiB and its 64px one 16 KiB.
/// YouTube's thumbnail goes from 480px wide to 120px, and the media proxy's
/// picture to 96px. An address of Discord's own CDN is 160px already.
pub fn small_picture(url: &str) -> Cow<'_, str> {
    const SPOTIFY: &str = "https://i.scdn.co/image/ab67616d0000b273";
    if let Some(cover) = url.strip_prefix(SPOTIFY) {
        return format!("https://i.scdn.co/image/ab67616d00004851{cover}").into();
    }
    if let Some(video) = url
        .strip_prefix("https://i.ytimg.com/vi/")
        .and_then(|rest| rest.strip_suffix("/hqdefault.jpg"))
    {
        return format!("https://i.ytimg.com/vi/{video}/default.jpg").into();
    }
    if url.starts_with(ready::media()) && !url.contains('?') {
        return format!("{url}?width=96&height=96").into();
    }
    url.into()
}

/// Whether `url` is a picture an activity may show from outside Discord:
/// Spotify's covers, YouTube's thumbnails or Twitch's previews.
pub fn outside_picture(url: &str) -> bool {
    [
        "https://i.scdn.co/image/",
        "https://i.ytimg.com/vi/",
        "https://static-cdn.jtvnw.net/previews-ttv/",
    ]
    .iter()
    .any(|prefix| url.starts_with(prefix))
}
