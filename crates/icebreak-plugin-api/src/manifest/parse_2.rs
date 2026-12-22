use super::*;

impl PluginManifest {
    /// Reads a manifest from its TOML text, refusing one newer than this build.
    pub fn parse(text: &str) -> Result<Self, ManifestError> {
        let manifest: PluginManifest = toml::from_str(text).map_err(ManifestError::Toml)?;
        manifest.problems()?;
        Ok(manifest)
    }

    /// Whether the plugin runs at startup, or must, because it intercepts
    /// outgoing messages before anything else may see them.
    pub fn activates_at_startup(&self) -> bool {
        self.activation.as_ref().is_some_and(Activation::at_startup)
            || self.permissions.allows(Capability::MessagesIntercept)
    }

    /// The capabilities, in the order the review dialog lists them.
    ///
    /// The dialog's lines come from what the manifest declares, so reading one
    /// drops the capabilities this build doesn't check
    /// ([`Capability::is_implemented`]): a line saying a plugin listens to the
    /// microphone, with nothing behind it, is a promise the review can't keep.
    pub fn capabilities(&self) -> Vec<Capability> {
        Capability::ALL
            .into_iter()
            .filter(|capability| {
                capability.is_implemented() && self.permissions.allows(*capability)
            })
            .collect()
    }

    /// Whether the plugin works on the network with this id: it does where
    /// the manifest names no networks, and where it lists this one.
    pub fn works_on(&self, network: &str) -> bool {
        self.networks
            .as_ref()
            .is_none_or(|listed| listed.iter().any(|id| id == network))
    }

    /// The `networks` list, when it says something a person can read: not
    /// empty, each id lowercase letters, digits and hyphens, none twice.
    fn check_networks(&self) -> Result<(), ManifestError> {
        let Some(listed) = &self.networks else {
            return Ok(());
        };
        let text = |why: String| ManifestError::Text {
            field: "networks",
            why,
        };
        if listed.is_empty() {
            return Err(text(
                "name at least one network, or leave the list out to work on any".into(),
            ));
        }
        for (at, id) in listed.iter().enumerate() {
            let fine = !id.is_empty()
                && id
                    .bytes()
                    .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-');
            if !fine {
                return Err(text(format!(
                    "`{id}` is not a network id: use a-z, 0-9 and hyphen, as `discord` is"
                )));
            }
            if listed[..at].contains(id) {
                return Err(text(format!("`{id}` is listed twice")));
            }
        }
        Ok(())
    }

    /// Everything wrong with the manifest, as a message names it.
    pub fn problems(&self) -> Result<(), ManifestError> {
        self.check_networks()?;
        if self.api != API_VERSION {
            return Err(ManifestError::UnsupportedApi {
                asked: self.api,
                ours: API_VERSION,
            });
        }
        check_relative_path(self.entry.as_deref(), "entry")?;
        if self
            .entry
            .as_ref()
            .is_some_and(|entry| entry.extension().is_none_or(|extension| extension != "js"))
        {
            return Err(ManifestError::EntryNotJavaScript);
        }
        check_relative_path(self.icon.as_deref(), "icon")?;
        if self.assets.len() > crate::assets::MAX_ASSETS {
            return Err(ManifestError::TooMany { field: "assets" });
        }
        for (name, path) in &self.assets {
            if !crate::assets::name_ok(name) {
                return Err(ManifestError::Name {
                    field: "an asset's name",
                });
            }
            check_relative_path(Some(path), "assets")?;
        }
        self.check_words()?;
        if self.entry.is_none()
            && self.commands.is_empty()
            && self.menus.is_empty()
            && self.rail_items.is_empty()
            && self.header_buttons.is_empty()
            && self.ui.as_ref().is_none_or(UiDecl::is_empty)
            && self.tweaks.is_empty()
            && self.settings.is_empty()
            && self.sounds.is_empty()
        {
            return Err(ManifestError::DoesNothing);
        }
        if !(limits::MIN_MEMORY_PAGES..=limits::MAX_MEMORY_PAGES)
            .contains(&self.limits.memory_pages)
        {
            return Err(ManifestError::MemoryPages {
                asked: self.limits.memory_pages,
            });
        }
        if self.limits.http_response_bytes > limits::MAX_HTTP_RESPONSE_CONSENTED_BYTES
            || self.limits.storage_bytes > limits::MAX_STORAGE_BYTES
        {
            return Err(ManifestError::Quota);
        }
        if self.permissions.local_port.is_some()
            && !self.permissions.allows(Capability::NetworkLocal)
        {
            return Err(ManifestError::PortWithoutCapability);
        }
        self.check_powerful()?;
        self.check_account()?;
        // Stopping a send by failing is a use of the capability that stops one
        // on purpose: a manifest may not claim it with nothing to ask the
        // person for.
        if self.on_failure.blocks() && !self.permissions.allows(Capability::MessagesIntercept) {
            return Err(ManifestError::BlockWithoutCapability);
        }
        if self
            .commands
            .iter()
            .any(|command| command.name.is_empty() || command.description.as_deref() == Some(""))
        {
            return Err(ManifestError::Command);
        }
        self.drawn()?;
        let mut keys: Vec<&str> = self.settings.iter().map(|setting| &*setting.key).collect();
        let count = keys.len();
        keys.sort_unstable();
        keys.dedup();
        if keys.len() != count {
            return Err(ManifestError::DuplicateSetting);
        }
        if self.dependencies.contains_key(&self.id) {
            return Err(ManifestError::DependsOnItself);
        }
        Ok(())
    }

    /// The keybind actions and the sounds a manifest names: each needs its
    /// capability, an action is a plain name with a label the Keybinds page
    /// can show, and a sound replaces one of Icebreak's events with one of the
    /// package's own sound assets.
    pub(super) fn check_account(&self) -> Result<(), ManifestError> {
        let unpaired = |field: &'static str, capability: &'static str| ManifestError::Unpaired {
            field,
            capability,
        };
        if !self.keybinds.is_empty() && !self.permissions.allows(Capability::Keybinds) {
            return Err(unpaired("keybinds", "keybinds"));
        }
        if !self.row_clicks.is_empty() && !self.permissions.allows(Capability::ChannelsDecorate) {
            return Err(unpaired("row_clicks", "channels.decorate"));
        }
        if !self.row_drags.is_empty() && !self.permissions.allows(Capability::ChannelsDecorate) {
            return Err(unpaired("row_drags", "channels.decorate"));
        }
        for (at, zone) in self.row_drags.iter().enumerate() {
            if !ROW_DRAGS.contains(&zone.as_str()) || self.row_drags[..at].contains(zone) {
                return Err(ManifestError::Name {
                    field: "a row drag's zone, beside,",
                });
            }
        }
        for (at, click) in self.row_clicks.iter().enumerate() {
            if !ROW_CLICKS.contains(&click.as_str()) || self.row_clicks[..at].contains(click) {
                return Err(ManifestError::Name {
                    field: "a row click, one of ctrl, shift, alt, ctrl+shift or middle,",
                });
            }
        }
        let mut actions: Vec<&str> = Vec::new();
        for keybind in &self.keybinds {
            if !plain_id(&keybind.action) || actions.contains(&keybind.action.as_str()) {
                return Err(ManifestError::Name {
                    field: "a keybind's action",
                });
            }
            actions.push(&keybind.action);
            let label = keybind.label.trim();
            if label.is_empty() || crate::text::check(label).is_err() {
                return Err(ManifestError::Label {
                    field: "a keybind's label",
                });
            }
            if keybind
                .default
                .as_deref()
                .is_some_and(|keys| crate::keys::parse(keys).is_none())
            {
                return Err(ManifestError::Text {
                    field: "keybinds[].default",
                    why: "names keys as Ctrl+Shift+X does: Ctrl, Shift, Alt or Super, then \
                          one key, and a key that types needs Ctrl, Alt or Super"
                        .to_owned(),
                });
            }
            if keybind
                .scope
                .as_deref()
                .is_some_and(|scope| !crate::account::KEYBIND_SCOPES.contains(&scope))
            {
                return Err(ManifestError::Name {
                    field: "keybinds[].scope, global or window,",
                });
            }
            if let Some(when) = &keybind.when {
                if !keybind.in_window() {
                    return Err(ManifestError::Text {
                        field: "keybinds[].when",
                        why: "says when a window keybind works, so it needs \"scope\": \"window\""
                            .to_owned(),
                    });
                }
                if when
                    .beside
                    .as_deref()
                    .is_some_and(|beside| !crate::account::KEYBIND_BESIDE.contains(&beside))
                {
                    return Err(ManifestError::Name {
                        field: "keybinds[].when.beside, split,",
                    });
                }
            }
        }
        if !self.oauth.is_empty() && !self.permissions.allows(Capability::OAuthLogin) {
            return Err(unpaired("oauth", "oauth.login"));
        }
        let mut providers: Vec<&str> = Vec::new();
        for service in &self.oauth {
            service.problems().map_err(|why| ManifestError::Text {
                field: "oauth",
                why,
            })?;
            if providers.contains(&service.provider.as_str()) {
                return Err(ManifestError::Text {
                    field: "oauth",
                    why: format!("`{}` is named twice", service.provider),
                });
            }
            if let Some(key) = &service.client_id_setting
                && !self
                    .settings
                    .iter()
                    .any(|setting| &setting.key == key && setting.kind == SettingKind::String)
            {
                return Err(ManifestError::Text {
                    field: "oauth",
                    why: format!(
                        "{}'s `client_id_setting` names `{key}`, which isn't a string setting",
                        service.provider
                    ),
                });
            }
            providers.push(&service.provider);
        }
        if !self.sounds.is_empty() && !self.permissions.allows(Capability::SoundsReplace) {
            return Err(unpaired("sounds", "sounds.replace"));
        }
        for (event, asset) in &self.sounds {
            if !crate::account::SOUND_EVENTS.contains(&event.as_str()) {
                return Err(ManifestError::Text {
                    field: "sounds",
                    why: format!(
                        "`{event}` isn't a sound Icebreak plays; it plays {}",
                        crate::account::SOUND_EVENTS.join(", ")
                    ),
                });
            }
            if !self.assets.contains_key(asset) {
                return Err(ManifestError::Text {
                    field: "sounds",
                    why: format!("`{asset}` isn't one of the manifest's `assets`"),
                });
            }
        }
        Ok(())
    }

    /// The words a plugin is introduced by: its name, which the install
    /// review, the site question and everything it draws show, its description
    /// and its authors. One line each, no character that hides or turns text
    /// around ([`crate::text`]), a name of at most [`crate::text::NAME_CHARS`]
    /// characters, and none that reads as Icebreak's own.
    pub(super) fn check_words(&self) -> Result<(), ManifestError> {
        let name = self.name.trim();
        if name.is_empty() || name.chars().count() > crate::text::NAME_CHARS {
            return Err(ManifestError::Text {
                field: "name",
                why: format!("must be 1 to {} characters", crate::text::NAME_CHARS),
            });
        }
        crate::text::check(name).map_err(|why| ManifestError::Text {
            field: "name",
            why: why.to_owned(),
        })?;
        if crate::text::reserved(name) {
            return Err(ManifestError::ReservedName);
        }
        if let Some(description) = &self.description {
            if description.chars().count() > DESCRIPTION_CHARS {
                return Err(ManifestError::Text {
                    field: "description",
                    why: format!("must be at most {DESCRIPTION_CHARS} characters"),
                });
            }
            crate::text::check(description).map_err(|why| ManifestError::Text {
                field: "description",
                why: why.to_owned(),
            })?;
        }
        for author in &self.authors {
            if author.chars().count() > AUTHOR_CHARS {
                return Err(ManifestError::Text {
                    field: "authors",
                    why: format!("must each be at most {AUTHOR_CHARS} characters"),
                });
            }
            crate::text::check(author).map_err(|why| ManifestError::Text {
                field: "authors",
                why: why.to_owned(),
            })?;
        }
        Ok(())
    }

    /// Everything wrong with the sections the interface draws from the file
    /// alone: the rows it adds to menus, its rail items and header buttons, and
    /// its `ui` section.
    ///
    /// What is checked here is what would be drawn wrong — a label that won't
    /// show, an id the interface can't look a row up by, more of them than it
    /// draws — because the interface also reads these sections when a folder is
    /// loaded without an install, and a person writing a plugin should hear
    /// about it once, not watch it be silently left out. Which rows, parts,
    /// colours and sizes exist is checked where they are applied, since only the
    /// interface knows what this build has.
    pub(super) fn drawn(&self) -> Result<(), ManifestError> {
        if self.menus.len() > CHANGES {
            return Err(ManifestError::TooMany { field: "menu rows" });
        }
        for row in &self.menus {
            if !plain_label(&row.label) {
                return Err(ManifestError::Label {
                    field: "a menu row's label",
                });
            }
            if !plain_id(&row.action) {
                return Err(ManifestError::Name {
                    field: "a menu row's action",
                });
            }
            if row
                .when
                .as_ref()
                .and_then(|when| when.permission.as_deref())
                .is_some_and(|permission| !PERMISSIONS.contains(&permission))
            {
                return Err(ManifestError::Name {
                    field: "a menu row's when.permission, a Discord permission such as kick_members,",
                });
            }
        }
        for (field, items) in [
            ("rail items", &self.rail_items),
            ("header buttons", &self.header_buttons),
        ] {
            if items.len() > CHANGES {
                return Err(ManifestError::TooMany { field });
            }
            for item in items {
                if !plain_label(&item.label) {
                    return Err(ManifestError::Label {
                        field: "a button's label",
                    });
                }
                if !plain_id(&item.action) {
                    return Err(ManifestError::Name {
                        field: "a button's action",
                    });
                }
            }
        }
        check_parts(&self.parts)?;
        let Some(ui) = &self.ui else {
            return Ok(());
        };
        if ui.changes() > CHANGES {
            return Err(ManifestError::TooMany {
                field: "changes to the interface",
            });
        }
        for row in &ui.menu {
            if !plain_id(&row.row) {
                return Err(ManifestError::Name {
                    field: "a `ui` row's `row`",
                });
            }
            if let Some(label) = &row.label
                && !plain_label(label)
            {
                return Err(ManifestError::Label {
                    field: "a `ui` row's label",
                });
            }
            for anchor in row.before.iter().chain(row.after.iter()) {
                if !plain_id(anchor) {
                    return Err(ManifestError::Name {
                        field: "a `ui` row's `before` or `after`",
                    });
                }
            }
        }
        for id in ui.parts.hide.iter().chain(ui.parts.replace.iter()) {
            if !plain_id(id) {
                return Err(ManifestError::Name {
                    field: "a part's name",
                });
            }
        }
        for name in ui.colors.keys().chain(ui.sizes.keys()) {
            if !plain_id(name) {
                return Err(ManifestError::Name {
                    field: "a colour's or size's name",
                });
            }
        }
        Ok(())
    }
}
