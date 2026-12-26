use super::*;

pub const VIEW_HEIGHT: u64 = 1200;

/// Alt text Discord gave a picture or file, when it has any.
pub(crate) fn alt_text(description: &Value) -> Option<String> {
    description
        .as_str()
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map(str::to_owned)
}

/// [`scaled_url`] for a preview shown in at most `max_width` by `max_height`
/// points, in as many pixels as the display draws them with
/// (`icebreak_model::density`). A moving picture keeps to its points: every
/// frame of it is decoded as it plays.
pub(crate) fn preview_url(
    media: &Value,
    max_width: u64,
    max_height: u64,
    animated: bool,
) -> Option<String> {
    let density = icebreak_model::density::get();
    dense_url(media, (max_width, max_height), animated, density)
}

fn dense_url(
    media: &Value,
    (width, height): (u64, u64),
    animated: bool,
    density: f64,
) -> Option<String> {
    let density = if super::animated(media) || is_gif(media) {
        1.0
    } else {
        density
    };
    let dense = |side: u64| (side as f64 * density).round() as u64;
    scaled_url(media, dense(width), dense(height), animated)
}

/// Whether the media proxy has `media` as a GIF.
fn is_gif(media: &Value) -> bool {
    media["content_type"].as_str() == Some("image/gif")
        || media["proxy_url"]
            .as_str()
            .and_then(|url| url.split('?').next())
            .is_some_and(|path| path.ends_with(".gif"))
}

/// Asks Discord's media proxy for the image fitted into `max_width` by
/// `max_height` and never enlarged, as the official client does, so a phone
/// photo doesn't download in full. It comes as WebP, but a GIF stays a GIF,
/// so it moves. With `animated`, as Discord's client asks, an animated
/// picture, such as an AVIF, comes as an animated WebP rather than its first
/// frame; a video's poster asks without, for its first frame alone.
pub(crate) fn scaled_url(
    attachment: &Value,
    max_width: u64,
    max_height: u64,
    animated: bool,
) -> Option<String> {
    let url = attachment["proxy_url"].as_str()?;
    let (width, height) = (
        attachment["width"].as_u64()?,
        attachment["height"].as_u64()?,
    );
    if width == 0 || height == 0 {
        return None;
    }
    let scale = f64::min(
        1.0,
        f64::min(
            max_width as f64 / width as f64,
            max_height as f64 / height as f64,
        ),
    );
    let fit = |side: u64| ((side as f64 * scale).round() as u64).max(1);
    let separator = if url.contains('?') { '&' } else { '?' };
    let format = match (is_gif(attachment), animated) {
        (true, _) => "",
        (false, true) => "animated=true&format=webp&",
        (false, false) => "format=webp&",
    };
    Some(format!(
        "{url}{separator}{format}width={}&height={}",
        fit(width),
        fit(height)
    ))
}

/// A custom emoji a message shows: in its text as `<:name:id>`, or `<a:name:id>`
/// when animated, or as a reaction.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CustomEmoji {
    pub name: String,
    pub id: String,
    pub animated: bool,
}

/// The custom emoji in a message's text, each once, in order.
pub fn custom_emoji(content: &str) -> Vec<CustomEmoji> {
    let mut found: Vec<CustomEmoji> = Vec::new();
    let mut rest = content;
    while let Some(start) = rest.find('<') {
        rest = &rest[start + 1..];
        let Some(end) = rest.find('>') else {
            break;
        };
        let tag = &rest[..end];
        let (animated, emoji) = match tag.strip_prefix("a:") {
            Some(emoji) => (true, emoji),
            None => (false, tag.strip_prefix(':').unwrap_or_default()),
        };
        if let Some((name, id)) = emoji.split_once(':')
            && !name.is_empty()
            && !id.is_empty()
            && id.bytes().all(|byte| byte.is_ascii_digit())
            && !found.iter().any(|known| known.id == id)
        {
            found.push(CustomEmoji {
                name: name.to_owned(),
                id: id.to_owned(),
                animated,
            });
        }
    }
    found
}

/// A reaction's emoji object as Icebreak's key, the API's form, and whether it
/// is animated.
pub fn emoji(emoji: &Value) -> Option<(String, String, bool)> {
    let name = emoji["name"].as_str()?;
    Some(match emoji["id"].as_str() {
        Some(id) => (
            format!(":{name}:"),
            format!("{name}:{id}"),
            emoji["animated"].as_bool().unwrap_or(false),
        ),
        None => (name.to_owned(), name.to_owned(), false),
    })
}

/// The name a message shows for its author: the server nickname it carries,
/// else the display name or username.
pub(super) fn author_name(message: &Value) -> &str {
    message["member"]["nick"]
        .as_str()
        .or_else(|| ready::display_name(&message["author"]))
        .unwrap_or("Discord user")
}

/// Whether a user object is one of Discord's own accounts: the `system` user,
/// or one with the SYSTEM public flag (1 << 12).
pub fn is_official(user: &Value) -> bool {
    user["system"].as_bool() == Some(true)
        || user["public_flags"]
            .as_u64()
            .is_some_and(|flags| flags & (1 << 12) != 0)
}

/// The server tag someone wears beside their name, as Discord's `primary_guild`
/// gives it: up to four characters from a server they chose to represent,
/// with that server's badge.
#[derive(Clone, Debug, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
pub struct Tag {
    pub text: Arc<str>,
    /// The address of the picture of the server's tag badge, when it has one.
    pub badge: Option<Arc<str>>,
    /// The server it's from, by its id, which its card opens; none in a
    /// profile saved before Icebreak kept it.
    #[serde(default)]
    pub guild: Option<NonZeroU64>,
}

impl Tag {
    /// A user object's `primary_guild`; none for a person who doesn't wear
    /// it, who turned it off, whose server has no tag, or who hasn't taken up
    /// their server's changed tag yet, for whom `identity_enabled` is null.
    pub fn parse(primary: &Value) -> Option<Self> {
        if primary["identity_enabled"].as_bool() != Some(true) {
            return None;
        }
        let guild = primary["identity_guild_id"].as_str()?;
        let guild_id = guild.parse::<NonZeroU64>().ok()?;
        let text = primary["tag"]
            .as_str()
            .map(str::trim)
            .filter(|t| !t.is_empty())?;
        Some(Self {
            text: text.into(),
            badge: primary["badge"]
                .as_str()
                .filter(|hash| !hash.is_empty())
                .map(|hash| ready::guild_tag_badge(guild, hash).into()),
            guild: Some(guild_id),
        })
    }
}

/// A person's tag as saved: their user id, its server's id, text and badge
/// address.
pub(super) type SavedTag = (String, Option<String>, Arc<str>, Option<Arc<str>>);

/// [`Names`] as saved to disk, where maps keyed by server and user become
/// lists.
#[derive(Default, serde::Serialize, serde::Deserialize)]
pub struct SavedNames {
    pub(super) users: Vec<(String, String)>,
    pub(super) nicknames: Vec<(String, String, String)>,
    pub(super) members: Vec<(String, String)>,
    pub(super) avatars: Vec<(String, String)>,
    pub(super) member_avatars: Vec<(String, String, String)>,
    pub(super) roles: Vec<(String, String, Vec<String>)>,
    #[serde(default)]
    pub(super) usernames: Vec<(String, String)>,
    #[serde(default)]
    pub(super) bots: Vec<String>,
    /// Each person's tag, as saved before its server was kept: user id, text
    /// and badge address. Only read, for tags that show until their server
    /// comes with the next user objects.
    #[serde(default, skip_serializing)]
    pub(super) tags: Vec<(String, Arc<str>, Option<Arc<str>>)>,
    /// Each person's tag.
    #[serde(default)]
    pub(super) server_tags: Vec<SavedTag>,
    /// Avatar decorations' SKUs by user id.
    #[serde(default)]
    pub(super) decorations: Vec<(String, String)>,
    /// Nameplates by user id: their SKU and palette.
    #[serde(default)]
    pub(super) nameplates: Vec<(String, String, String)>,
    /// The same as members of a server, by server and user id.
    #[serde(default)]
    pub(super) member_decorations: Vec<(String, String, String)>,
    #[serde(default)]
    pub(super) member_nameplates: Vec<(String, String, String, String)>,
    /// Display name styles, by user id and by server and user id.
    #[serde(default)]
    pub(super) styles: Vec<(String, Style)>,
    #[serde(default)]
    pub(super) member_styles: Vec<(String, String, Style)>,
}

/// [`Names`] serialized as [`SavedNames`]; see [`Names::saving`].
pub struct SavingNames<'a>(pub(super) &'a Names);

impl serde::Serialize for SavingNames<'_> {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        use serde::ser::SerializeStruct;
        /// A list serialized from the iterator its function makes.
        struct List<F>(F);
        impl<F: Fn() -> I, I: Iterator<Item: serde::Serialize>> serde::Serialize for List<F> {
            fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
                serializer.collect_seq((self.0)())
            }
        }
        let names = self.0;
        let mut saved = serializer.serialize_struct("SavedNames", 15)?;
        saved.serialize_field(
            "users",
            &List(|| names.users.iter().map(|(user, name)| (Text(*user), name))),
        )?;
        saved.serialize_field(
            "nicknames",
            &List(|| {
                names
                    .nicknames
                    .iter()
                    .map(|((guild, user), nick)| (Text(*guild), Text(*user), nick))
            }),
        )?;
        saved.serialize_field(
            "members",
            &List(|| {
                names
                    .members
                    .iter()
                    .map(|(guild, user)| (Text(*guild), Text(*user)))
            }),
        )?;
        saved.serialize_field(
            "avatars",
            &List(|| names.avatars.iter().map(|(user, hash)| (Text(*user), hash))),
        )?;
        saved.serialize_field(
            "member_avatars",
            &List(|| {
                names
                    .member_avatars
                    .iter()
                    .map(|((guild, user), avatar)| (Text(*guild), Text(*user), avatar))
            }),
        )?;
        saved.serialize_field(
            "roles",
            &List(|| {
                names
                    .roles
                    .iter()
                    .map(|((guild, user), roles)| (Text(*guild), Text(*user), roles))
            }),
        )?;
        saved.serialize_field(
            "usernames",
            &List(|| {
                names
                    .usernames
                    .iter()
                    .map(|(user, name)| (Text(*user), name))
            }),
        )?;
        saved.serialize_field("bots", &List(|| names.bots.iter().copied().map(Text)))?;
        saved.serialize_field(
            "server_tags",
            &List(|| {
                names.tags.iter().map(|(user, tag)| {
                    let guild = tag.guild.map(|guild| Text(guild.get()));
                    (Text(*user), guild, &tag.text, &tag.badge)
                })
            }),
        )?;
        saved.serialize_field(
            "decorations",
            &List(|| {
                names
                    .decorations
                    .iter()
                    .map(|(user, sku)| (Text(*user), Text(*sku)))
            }),
        )?;
        saved.serialize_field(
            "nameplates",
            &List(|| {
                names
                    .nameplates
                    .iter()
                    .map(|(user, plate)| (Text(*user), Text(plate.sku), plate.palette_name()))
            }),
        )?;
        saved.serialize_field(
            "member_decorations",
            &List(|| {
                names
                    .member_decorations
                    .iter()
                    .map(|((guild, user), sku)| (Text(*guild), Text(*user), Text(*sku)))
            }),
        )?;
        saved.serialize_field(
            "member_nameplates",
            &List(|| {
                names
                    .member_nameplates
                    .iter()
                    .map(|((guild, user), plate)| {
                        (
                            Text(*guild),
                            Text(*user),
                            Text(plate.sku),
                            plate.palette_name(),
                        )
                    })
            }),
        )?;
        saved.serialize_field(
            "styles",
            &List(|| {
                names
                    .styles
                    .iter()
                    .map(|(user, style)| (Text(*user), style))
            }),
        )?;
        saved.serialize_field(
            "member_styles",
            &List(|| {
                names
                    .member_styles
                    .iter()
                    .map(|((guild, user), style)| (Text(*guild), Text(*user), style))
            }),
        )?;
        saved.end()
    }
}

/// A Discord id, a snowflake, as [`Names`] keeps people and servers by:
/// eight bytes, where its text takes 24 and an allocation of its own.
pub(super) type Id = u64;

pub(super) fn id(text: &str) -> Option<Id> {
    text.parse().ok()
}

/// A server's and a member's ids.
pub(super) fn member_key(guild: &str, user: &str) -> Option<(Id, Id)> {
    Some((id(guild)?, id(user)?))
}

/// An id saved as the text Discord sends it as, as the file always had it.
pub(super) struct Text(pub(super) Id);

impl serde::Serialize for Text {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(&self.0)
    }
}

/// Where a person is signed in: their status on each of Discord's clients,
/// as a presence's `client_status` gives it, none where they aren't.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Platforms {
    pub desktop: Option<&'static str>,
    pub mobile: Option<&'static str>,
    pub web: Option<&'static str>,
    /// A console or another app Discord runs inside.
    pub embedded: Option<&'static str>,
    /// A VR headset's.
    pub vr: Option<&'static str>,
}

impl Platforms {
    /// The clients, as `client_status` names them.
    pub const NAMES: [&'static str; 5] = ["desktop", "mobile", "web", "embedded", "vr"];

    pub fn parse(client_status: &Value) -> Self {
        let status = |name: &str| match client_status[name].as_str() {
            Some("online") => Some("online"),
            Some("idle") => Some("idle"),
            Some("dnd") => Some("dnd"),
            _ => None,
        };
        Self {
            desktop: status("desktop"),
            mobile: status("mobile"),
            web: status("web"),
            embedded: status("embedded"),
            vr: status("vr"),
        }
    }

    /// Each client they are on with their status there, in [`Self::NAMES`]'
    /// order.
    pub fn each(self) -> impl Iterator<Item = (&'static str, &'static str)> {
        Self::NAMES
            .into_iter()
            .zip([self.desktop, self.mobile, self.web, self.embedded, self.vr])
            .filter_map(|(name, status)| Some((name, status?)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dense_display_gets_a_sharper_preview_unless_it_moves() {
        let mut media = serde_json::json!({
            "proxy_url": "https://media/a.png", "width": 1600, "height": 800,
        });
        let asked = |media: &Value, density| dense_url(media, (550, 400), true, density).unwrap();
        assert!(asked(&media, 1.0).ends_with("width=550&height=275"));
        assert!(asked(&media, 2.0).ends_with("width=1100&height=550"));
        // No more than the picture has.
        media["width"] = 700.into();
        media["height"] = 350.into();
        assert!(asked(&media, 2.0).ends_with("width=700&height=350"));
        media["proxy_url"] = "https://media/a.gif?ex=1".into();
        assert!(asked(&media, 2.0).ends_with("width=550&height=275"));
    }
}
