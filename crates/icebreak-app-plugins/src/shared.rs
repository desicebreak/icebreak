//! What the behaviour modules share.

use super::*;
/// Copies the file the person picked into `hold`, refusing one over
/// `max_bytes` before any of it is copied, and reads its type. Done off the
/// window's thread, by the task that ran the dialog.
pub fn hold_opened(
    picked: &std::path::Path,
    hold: &std::path::Path,
    max_bytes: u64,
) -> Result<OpenedFile, String> {
    use std::io::Read as _;
    let name = picked
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "file".to_owned());
    let size = std::fs::metadata(picked)
        .map_err(|error| format!("{name} couldn't be read: {error}"))?
        .len();
    if size > max_bytes {
        return Err(format!(
            "{name} is {}, and a plugin can open files up to {}",
            size_text(size),
            size_text(max_bytes)
        ));
    }
    if let Some(folder) = hold.parent() {
        std::fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    }
    let mut source =
        std::fs::File::open(picked).map_err(|error| format!("{name} couldn't be read: {error}"))?;
    let mut head = [0u8; 16];
    let read = source.read(&mut head).map_err(|error| error.to_string())?;
    let mut copy = std::fs::File::create(hold).map_err(|error| error.to_string())?;
    std::io::Write::write_all(&mut copy, &head[..read]).map_err(|error| error.to_string())?;
    // Never more than the cap, though the file grew since it was measured.
    let copied = std::io::copy(&mut source.take(max_bytes - read as u64 + 1), &mut copy)
        .map_err(|error| error.to_string())?
        + read as u64;
    if copied > max_bytes {
        let _ = std::fs::remove_file(hold);
        return Err(format!("{name} grew past the size a plugin can open"));
    }
    Ok(OpenedFile {
        kind: icebreak_plugin_api::call::FileOpened::type_of(&name, &head[..read]).to_owned(),
        name,
        bytes: copied,
        path: hold.to_owned(),
    })
}

/// The commands the enabled plugins declare, which a `/` in the composer is
/// matched against.
///
/// The network an event came from, as the plugin API names it.
pub(crate) fn plugin_network(network: Network) -> PluginNetwork {
    match network {
        Network::Discord => PluginNetwork::Discord,
        Network::Matrix => PluginNetwork::Matrix,
    }
}

/// The server a room id belongs to, as the plugin API names one: nothing for a
/// DM or a room no server holds, which is one answer for that person
/// everywhere.
pub(crate) fn plugin_server(room: &str) -> Option<String> {
    icebreak_app_state::discord::parse_room(room)
        .map(|(server, _)| server.to_owned())
        .filter(|server| server != icebreak_app_state::discord::DM_GUILD)
}

/// Draws a profile as a plugin says its person looks.
///
/// A field the plugin left out stays as Icebreak had it, which is why every
/// surface can apply an answer over what it already knows. The name colour is a
/// style of one colour, the way the profile editor writes one.
pub(crate) fn decorate_profile(
    profile: &mut icebreak_app_state::chat::Profile,
    identity: &icebreak_plugin_api::identity::Identity,
) {
    let identity = &identity.at(icebreak_plugin_api::identity::IdentityPlace::Profile);
    if let Some(name) = &identity.display_name {
        profile.name.clone_from(name);
    }
    if let Some(colour) = identity.name_colour {
        profile.style = Some(Arc::new(icebreak_app_state::chat::NameStyle::new(
            0,
            1,
            &[colour],
        )));
    }
    if let Some(avatar) = &identity.avatar {
        profile.avatar = Some(avatar.clone());
    }
    if let Some(banner) = &identity.banner {
        profile.banner = Some(banner.clone());
    }
    if let Some(decoration) = &identity.decoration {
        profile.decoration = Some(Arc::from(decoration.as_str()));
    }
    if let Some(pronouns) = &identity.pronouns {
        profile.pronouns.clone_from(pronouns);
    }
    if let Some(theme) = identity.theme_colours {
        profile.theme = Some(theme);
    }
}

/// The interface redraws the slots plugins draw in, or nothing does.
///
/// A tree that came again unchanged, or a slot emptied twice, draws nothing: the
/// interface is left alone until something it shows has changed.
pub(crate) fn redraw_if(changed: bool) -> Vec<AppEffect> {
    if changed {
        vec![AppEffect::Plugin(Effect::Slots)]
    } else {
        Vec::new()
    }
}

/// The interface redraws the profile card, because how its person looks has
/// changed under it.
pub(crate) fn redraw_identity() -> Vec<AppEffect> {
    vec![AppEffect::Plugin(Effect::Identity)]
}

/// The interface lays a row's text out again, because a code block on screen
/// was coloured, coloured differently, or lost its colours.
pub(crate) fn redraw_code_blocks_if(changed: bool) -> Vec<AppEffect> {
    if changed {
        vec![AppEffect::Plugin(Effect::CodeBlocks)]
    } else {
        Vec::new()
    }
}

/// The command `/name option…` names among those `declared`, with its options
/// as the manifest types them.
///
/// Options are `key=value` pairs separated by spaces, and a value may be
/// quoted to keep its spaces: `/note text="two words"`. An option the
/// declaration doesn't list, one whose value isn't its type, or a required one
/// left out leaves the whole line as text, because a `/` the composer doesn't
/// understand has always gone to the conversation as it was written.
pub fn parse_command(
    text: &str,
    declared: &[(PluginId, CommandDecl)],
) -> Option<(PluginId, CommandInvocation)> {
    let rest = text.trim_start().strip_prefix('/')?;
    let (name, rest) = match rest.find(char::is_whitespace) {
        Some(cut) => (&rest[..cut], &rest[cut..]),
        None => (rest, ""),
    };
    let (plugin, command) = declared.iter().find(|(_, command)| command.name == name)?;
    let mut options = serde_json::Map::new();
    for (key, value) in options_of(rest)? {
        let declared = command.options.iter().find(|option| option.name == key)?;
        if options.contains_key(key) {
            return None;
        }
        options.insert(key.to_owned(), typed(value, declared.kind)?);
    }
    if command
        .options
        .iter()
        .any(|option| option.required && !options.contains_key(&option.name))
    {
        return None;
    }
    Some((
        plugin.clone(),
        CommandInvocation {
            name: command.name.clone(),
            options,
            room: None,
        },
    ))
}

/// The `key=value` pairs written after a command's name, with the quotes taken
/// off a value that has them.
pub fn options_of(mut rest: &str) -> Option<Vec<(&str, &str)>> {
    let mut pairs = Vec::new();
    rest = rest.trim();
    while !rest.is_empty() {
        let (key, after) = rest.split_once('=')?;
        let key = key.trim();
        if key.is_empty() || key.contains(char::is_whitespace) {
            return None;
        }
        let after = after.trim_start();
        if let Some(quoted) = after.strip_prefix('"') {
            let (value, after) = quoted.split_once('"')?;
            pairs.push((key, value));
            rest = after.trim_start();
        } else {
            rest = match after.find(char::is_whitespace) {
                Some(cut) => {
                    pairs.push((key, &after[..cut]));
                    &after[cut..]
                }
                None => {
                    pairs.push((key, after));
                    ""
                }
            }
            .trim_start();
        }
    }
    Some(pairs)
}

/// One option's value, as the type its declaration gives it.
pub(crate) fn typed(value: &str, kind: OptionKind) -> Option<Value> {
    match kind {
        OptionKind::String | OptionKind::Choice | OptionKind::Person | OptionKind::Channel => {
            Some(Value::String(value.to_owned()))
        }
        OptionKind::Bool => match value.to_ascii_lowercase().as_str() {
            "true" | "yes" | "on" => Some(Value::Bool(true)),
            "false" | "no" | "off" => Some(Value::Bool(false)),
            _ => None,
        },
        OptionKind::Integer => value.parse::<i64>().ok().map(Value::from),
        OptionKind::Number => value
            .parse::<f64>()
            .ok()
            .and_then(serde_json::Number::from_f64)
            .map(Value::Number),
    }
}

/// A plugin's picture where the reader that prepares an emoji or a sticker
/// takes one: a file, as a person's own picker hands it over, removed as soon
/// as it's read.
#[cfg(feature = "discord")]
pub(crate) fn with_brought_picture<T>(
    image: &[u8],
    read: impl FnOnce(&Path) -> Result<T, String>,
) -> Result<T, String> {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let path = std::env::temp_dir().join(format!(
        "icebreak-plugin-{}-{}.{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed),
        // The reader makes the picture's name part of what it says when it
        // refuses one, so the name says what the picture is.
        match image {
            [0x89, b'P', b'N', b'G', ..] => "png",
            [b'G', b'I', b'F', ..] => "gif",
            [0xff, 0xd8, ..] => "jpg",
            [
                b'R',
                b'I',
                b'F',
                b'F',
                _,
                _,
                _,
                _,
                b'W',
                b'E',
                b'B',
                b'P',
                ..,
            ] => "webp",
            _ => "img",
        }
    ));
    std::fs::write(&path, image)
        .map_err(|error| format!("could not read that picture: {error}"))?;
    let read = read(&path);
    let _ = std::fs::remove_file(&path);
    read
}

/// A call the application carried out, from what it came to.
pub(crate) fn answered(outcome: Result<Vec<AppEffect>, String>) -> (Vec<AppEffect>, HostReturn) {
    match outcome {
        Ok(effects) => (effects, HostReturn::Ok(serde_json::Value::Bool(true))),
        Err(message) => (Vec::new(), HostReturn::Error { message }),
    }
}

/// The answer to a plugin that named something this account can't see.
pub(crate) fn not_listed(place: &str) -> HostReturn {
    HostReturn::Error {
        message: format!("{place} isn't a conversation or server this account can see"),
    }
}

/// The name a renamed upload goes under: the last part of what the chain
/// answered, so a plugin can't send a file called `../../x`, and the file's own
/// name when what it answered has no usable part.
pub(crate) fn upload_name(answered: &str, fallback: &str) -> String {
    let last = answered
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .trim();
    if last.is_empty() || last == "." || last == ".." || last.chars().any(char::is_control) {
        return fallback.to_owned();
    }
    // A name is bytes on every filesystem Icebreak writes to, and one answer is
    // one frame: a plugin can't hand over a name no file can have.
    let mut end = last.len().min(255);
    while end > 0 && !last.is_char_boundary(end) {
        end -= 1;
    }
    last[..end].to_owned()
}
