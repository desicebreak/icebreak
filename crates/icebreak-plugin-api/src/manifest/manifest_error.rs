use super::*;

impl PluginManifest {
    /// The powerful tier's fields each go with their capability, and say
    /// something a person can agree to.
    pub(super) fn check_powerful(&self) -> Result<(), ManifestError> {
        let permissions = &self.permissions;
        let unpaired = |field: &'static str, capability: &'static str| ManifestError::Unpaired {
            field,
            capability,
        };
        if permissions.files.is_some()
            && !permissions.allows(Capability::FsFolder)
            && !permissions.allows(Capability::FsFull)
        {
            return Err(unpaired("permissions.files", "fs.folder` or `fs.full"));
        }
        if let Some(port) = permissions.listen_port {
            if !permissions.allows(Capability::NetListen) {
                return Err(unpaired("permissions.listen-port", "net.listen"));
            }
            if port < 1024 {
                return Err(ManifestError::Text {
                    field: "permissions.listen-port",
                    why: "a port below 1024 needs root; name one from 1024 up, or none".into(),
                });
            }
        }
        if let Some(rate) = permissions.agent_per_minute {
            if !permissions.allows(Capability::MessagesSendAgent) {
                return Err(unpaired(
                    "permissions.agent-per-minute",
                    "messages.send.agent",
                ));
            }
            if !(1..=crate::capability::Permissions::MAX_AGENT_PER_MINUTE).contains(&rate) {
                return Err(ManifestError::Text {
                    field: "permissions.agent-per-minute",
                    why: format!(
                        "it is 1 to {}",
                        crate::capability::Permissions::MAX_AGENT_PER_MINUTE
                    ),
                });
            }
        }
        // Attaching is part of sending: the files go with a message the
        // plugin sends, under the same gesture and the same five in ten
        // seconds, so a plugin that may not send may not attach.
        if permissions.allows(Capability::MessagesAttach)
            && !permissions.allows(Capability::MessagesSend)
        {
            return Err(unpaired("messages.attach", "messages.send"));
        }
        if permissions.socket_local && !permissions.allows(Capability::NetSocket) {
            return Err(unpaired("permissions.socket-local", "net.socket"));
        }
        // An offer opens an app through a scheme, and is asked only about the
        // hosts the review listed: either half missing says nothing a person
        // could agree to.
        if !permissions.link_hosts.is_empty() && !permissions.allows(Capability::LinksOffer) {
            return Err(unpaired("permissions.link-hosts", "links.offer"));
        }
        if permissions.allows(Capability::LinksOffer)
            && (permissions.link_hosts.is_empty() || permissions.schemes.is_empty())
        {
            return Err(ManifestError::Text {
                field: "permissions.link-hosts",
                why: "`links.offer` needs the link hosts it is asked about and the `schemes` \
                      it opens them in"
                    .into(),
            });
        }
        // A picture from the web comes from the hosts the manifest lists, and
        // from nowhere else.
        if permissions.allows(Capability::ImagesWeb) && permissions.network.is_empty() {
            return Err(ManifestError::Text {
                field: "permissions.network",
                why: "`images.web` shows pictures from the hosts in `network`, and it lists none"
                    .into(),
            });
        }
        Ok(())
    }

    /// The file the manifest names, inside the plugin's directory.
    ///
    /// A path that climbs out of it, or is absolute, is a broken manifest or a
    /// hostile one, and either way it's refused before anything is read.
    pub fn resolve(&self, path: &Path) -> Option<PathBuf> {
        let mut out = PathBuf::new();
        for component in path.components() {
            match component {
                Component::Normal(part) => out.push(part),
                // `./plugin.js` reads the same file; anything else is refused.
                Component::CurDir => {}
                Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                    return None;
                }
            }
        }
        (!out.as_os_str().is_empty()).then_some(out)
    }
}

/// A label as it can show: plain text on one line, 1 to [`LABEL_CHARS`]
/// characters.
///
/// The interface trims the label it draws (`plugins::ui::label` in icebreak-core);
/// this only refuses one that couldn't be drawn at all.
pub(super) fn plain_label(text: &str) -> bool {
    let text = text.trim();
    !text.is_empty() && text.chars().count() <= LABEL_CHARS && crate::text::check(text).is_ok()
}

/// An action's or a row's id: letters, digits, `-`, `_` and `.`.
///
/// The interface carries a row's action inside `plugin/<index>/<action>`, and
/// looks a built-in row up by its id, so neither can hold anything else.
pub(super) fn plain_id(id: &str) -> bool {
    (1..=LABEL_CHARS).contains(&id.len())
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

/// Refuses a path that isn't relative and doesn't stay inside the plugin.
pub(super) fn check_relative_path(
    path: Option<&Path>,
    field: &'static str,
) -> Result<(), ManifestError> {
    let Some(path) = path else {
        return Ok(());
    };
    if path.is_absolute()
        || path.components().any(|component| {
            matches!(
                component,
                Component::ParentDir | Component::RootDir | Component::Prefix(_)
            )
        })
    {
        return Err(ManifestError::Path { field });
    }
    if path.as_os_str().is_empty() {
        return Err(ManifestError::Path { field });
    }
    Ok(())
}

/// Why a manifest was refused.
#[derive(Debug)]
pub enum ManifestError {
    /// Not TOML, or not this shape.
    Toml(toml::de::Error),
    /// Built for another version of the plugin API.
    UnsupportedApi {
        asked: u32,
        ours: u32,
    },
    /// A path a plugin names that leaves its own directory.
    Path {
        field: &'static str,
    },
    /// `entry` names something other than a `.js` file.
    EntryNotJavaScript,
    /// No module and nothing it can do without one.
    DoesNothing,
    /// A memory limit outside the range a manifest may ask for.
    MemoryPages {
        asked: u32,
    },
    /// An HTTP or storage request above what consent may raise the cap to.
    Quota,
    PortWithoutCapability,
    /// A powerful field without the capability it belongs to.
    Unpaired {
        field: &'static str,
        capability: &'static str,
    },
    /// `on_failure = "block"` without the capability that may stop a message.
    BlockWithoutCapability,
    /// A command with no name or an empty description.
    Command,
    /// A label the interface can't draw: empty, over [`LABEL_CHARS`] characters,
    /// or with a line break in it.
    Label {
        field: &'static str,
    },
    /// An action or a row's id that isn't a plain name.
    Name {
        field: &'static str,
    },
    /// More rows, buttons or interface changes than one plugin may add.
    TooMany {
        field: &'static str,
    },
    /// A part's name a theme couldn't address.
    PartName,
    /// Two parts with one name.
    DuplicatePart,
    /// Two settings with one key.
    DuplicateSetting,
    DependsOnItself,
    /// A name, description or author the interface won't show: too long, on
    /// more than one line, or with a character that hides or turns text.
    Text {
        field: &'static str,
        why: String,
    },
    /// A name that reads as Icebreak's own, such as `Icebreak Security`.
    ReservedName,
}

/// The longest a manifest's description may be, in characters.
pub const DESCRIPTION_CHARS: usize = 2000;

/// The longest one author's name may be, in characters.
pub const AUTHOR_CHARS: usize = 64;

impl fmt::Display for ManifestError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ManifestError::Toml(error) => write!(f, "the manifest isn't valid TOML: {error}"),
            ManifestError::UnsupportedApi { asked, ours } => write!(
                f,
                "this plugin is for plugin API {asked}; this Icebreak speaks {ours}"
            ),
            ManifestError::Path { field } => {
                write!(f, "`{field}` must be a path inside the plugin's directory")
            }
            ManifestError::EntryNotJavaScript => f.write_str(
                "`entry` must name a `.js` file: plugins are written in TypeScript or JavaScript, \
                 and this one needs a version built for that",
            ),
            ManifestError::DoesNothing => f.write_str(
                "this plugin has no `entry` and adds no command, menu row, button, setting, tweak \
                 or change to the interface",
            ),
            ManifestError::MemoryPages { asked } => write!(
                f,
                "`memory_pages` is {asked}; it must be between {} and {}",
                limits::MIN_MEMORY_PAGES,
                limits::MAX_MEMORY_PAGES
            ),
            ManifestError::Quota => f.write_str("a limit asks for more than consent may allow"),
            ManifestError::Unpaired { field, capability } => {
                write!(f, "`{field}` goes with `{capability}`, which isn't declared")
            }
            ManifestError::PortWithoutCapability => {
                f.write_str("`local-port` needs the `network.local` capability")
            }
            ManifestError::BlockWithoutCapability => {
                f.write_str("`on_failure = \"block\"` needs the `messages.intercept` capability")
            }
            ManifestError::Command => f.write_str("a command needs a name and a description"),
            ManifestError::Label { field } => {
                write!(
                    f,
                    "{field} must be 1 to {LABEL_CHARS} characters on one line"
                )
            }
            ManifestError::Name { field } => write!(
                f,
                "{field} must be a plain name of letters, digits, `-`, `_` and `.`"
            ),
            ManifestError::TooMany { field } => {
                write!(f, "a plugin adds at most {CHANGES} {field}")
            }
            ManifestError::PartName => write!(
                f,
                "a part's name must be 1 to {PART_NAME_CHARS} lowercase letters, digits and `-`, \
                 starting with a letter"
            ),
            ManifestError::DuplicatePart => f.write_str("two parts share a name"),
            ManifestError::DuplicateSetting => f.write_str("two settings share a key"),
            ManifestError::DependsOnItself => f.write_str("a plugin can't depend on itself"),
            ManifestError::Text { field, why } => write!(f, "`{field}` {why}"),
            ManifestError::ReservedName => f.write_str(
                "a plugin's name can't say Icebreak, so nothing a plugin shows reads as Icebreak's own",
            ),
        }
    }
}

impl std::error::Error for ManifestError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ManifestError::Toml(error) => Some(error),
            _ => None,
        }
    }
}
