use super::*;

impl Fixture {
    pub fn new() -> Self {
        let rev = |seed: &str| format!("{seed:0<40}");
        let strings = |items: &[&str]| items.iter().map(|&item| item.to_owned()).collect();
        let installed = vec![
            Installed {
                id: "com.example.word-filter".into(),
                name: "Word Filter".into(),
                description: "Hides words you'd rather not read.".into(),
                authors: strings(&["Ada"]),
                version: "1.4.0".into(),
                enabled: true,
                status: Status::Running,
                update: Some(Update {
                    version: "1.5.0".into(),
                    changes: "Hides whole phrases, and no longer misses words in bold.".into(),
                    adds: Vec::new(),
                }),
                previous: Some("1.3.2".into()),
                origin: Origin::Marketplace,
                source: "https://codeberg.org/ada/word-filter".into(),
                path: String::new(),
                commit: "051b765bb6abe4fe95d5e4f489f03ad7b137edbc".into(),
                license: "MIT".into(),
                capabilities: strings(&["messages.read", "messages.intercept", "storage"]),
                grants: vec![
                    Grant {
                        host: "api.example.com".into(),
                        declared: true,
                        allowed: true,
                        remembered: true,
                    },
                    Grant {
                        host: "cdn.example.net".into(),
                        declared: false,
                        allowed: true,
                        remembered: true,
                    },
                ],
                memory_pages: 128,
                quiet_denials: 0,
                settings: Fixture::word_filter_settings(),
                log: vec![
                    LogLine {
                        at: "14:02:11".into(),
                        text: "Loaded 42 words".into(),
                        error: false,
                    },
                    LogLine {
                        at: "14:07:40".into(),
                        text: "Hid 3 words in #general".into(),
                        error: false,
                    },
                ],
                usage: Usage {
                    recent_cpu: std::time::Duration::from_millis(38),
                    recent_calls: 61,
                    cpu: std::time::Duration::from_millis(4_210),
                    calls: 9_812,
                    memory: Some(3_407_872),
                    peak_memory: Some(4_194_304),
                },
                ..Installed::default()
            },
            Installed {
                id: "org.example.translate".into(),
                name: "Translate".into(),
                description: "Translates messages into your language.".into(),
                authors: strings(&["Bea", "Cy"]),
                version: "0.9.1".into(),
                enabled: true,
                status: Status::Suspended(Suspension::OutOfMemory),
                origin: Origin::Url,
                source: "https://github.com/bea/translate".into(),
                path: "plugins/translate".into(),
                commit: rev("9f2c1d"),
                license: "GPL-3.0-or-later".into(),
                capabilities: strings(&["messages.read"]),
                grants: vec![Grant {
                    host: "translate.example.org".into(),
                    declared: true,
                    allowed: true,
                    remembered: true,
                }],
                memory_pages: DEFAULT_PAGES,
                quiet_denials: 4,
                log: vec![LogLine {
                    at: "13:58:02".into(),
                    text: "Translate ran out of its 16 MiB and was restarted.".into(),
                    error: true,
                }],
                usage: Usage {
                    recent_cpu: std::time::Duration::from_millis(1_640),
                    recent_calls: 212,
                    cpu: std::time::Duration::from_millis(31_900),
                    calls: 18_400,
                    memory: Some(0),
                    peak_memory: Some(16_777_216),
                },
                ..Installed::default()
            },
            Installed {
                id: "net.example.quiet-hours".into(),
                name: "Quiet Hours".into(),
                description: "Mutes servers at night.".into(),
                authors: strings(&["Dee"]),
                version: "2.0.0".into(),
                enabled: false,
                status: Status::Off,
                origin: Origin::Marketplace,
                source: "https://gitlab.com/dee/quiet-hours".into(),
                commit: rev("4be07a"),
                license: "Apache-2.0".into(),
                capabilities: strings(&["notifications.manage", "storage"]),
                memory_pages: 64,
                ..Installed::default()
            },
        ];
        let listing = |id: &str,
                       name: &str,
                       description: &str,
                       author: &str,
                       category: &str,
                       capabilities: &[&str],
                       network: &[&str]| Listing {
            id: id.into(),
            name: name.into(),
            description: description.into(),
            author: author.into(),
            version: "1.0.0".into(),
            category: category.into(),
            tags: Vec::new(),
            icon: None,
            reviewed: true,
            capabilities: strings(capabilities),
            network: strings(network),
            ..Listing::default()
        };
        let mut listings = vec![
            Listing {
                version: "1.4.0".into(),
                ..listing(
                    "com.example.word-filter",
                    "Word Filter",
                    "Hides words you'd rather not read.",
                    "Ada",
                    "Chat",
                    &["messages.read", "messages.intercept", "storage"],
                    &["api.example.com"],
                )
            },
            listing(
                "net.example.quiet-hours",
                "Quiet Hours",
                "Mutes servers at night.",
                "Dee",
                "Notifications",
                &["notifications.manage", "storage"],
                &[],
            ),
            listing(
                "org.example.pronouns",
                "Pronouns",
                "Shows people's pronouns beside their names.",
                "Eli",
                "People",
                &["people.read"],
                &["pronoundb.example.org"],
            ),
            listing(
                "org.example.timestamps",
                "Local Times",
                "Turns times in messages into your time zone.",
                "Fen",
                "Chat",
                &["messages.read"],
                &[],
            ),
            listing(
                "org.example.read-aloud",
                "Read Aloud",
                "Reads new messages in a channel aloud.",
                "Gus",
                "Accessibility",
                &["messages.read", "audio.speak"],
                &[],
            ),
        ];
        // Enough rows to scroll the list, as a real catalog would.
        for index in 1..=40 {
            listings.push(Listing {
                reviewed: index % 3 != 0,
                ..listing(
                    &format!("org.example.sample-{index}"),
                    &format!("Sample {index}"),
                    "A sample plugin, to fill the list.",
                    "Icebreak",
                    ["Chat", "Appearance", "Utilities"][index % 3],
                    &["storage"],
                    &[],
                )
            });
        }
        Self {
            view: View {
                helper: Helper::Running {
                    memory: Some(5_662_310),
                },
                installed,
                ..View::default()
            },
            listings,
        }
    }

    /// Word Filter's settings, which use every type a setting can have.
    pub(super) fn word_filter_settings() -> Form {
        let manifest = super::super::Manifest::parse(include_str!(
            "../../../../testing/plugins/word-filter/icebreak-plugin.toml"
        ))
        .expect("the sample's manifest is valid");
        let schema = Arc::clone(&manifest.settings);
        let mut form = Form::new(Arc::clone(&schema), schema.defaults());
        let tree: super::super::ui::Tree = serde_json::from_str(
            r#"{ "rows": [{ "framed": true, "cells": [
                { "kind": "muted", "text": "Oh h*ck, I forgot the" },
                { "kind": "badge", "text": "d***", "tone": "warning" }
            ] }] }"#,
        )
        .expect("the sample's tree is valid");
        form.widgets.insert("preview".into(), Arc::new(tree));
        // Shows a refusal as a form does once a field takes a bad value.
        form.edit(Edit::Set {
            key: "shortest".into(),
            value: super::super::settings::Input::Text("0".into()),
        });
        form
    }

    pub(super) fn plugin_mut(&mut self, id: &str) -> Option<&mut Installed> {
        self.view
            .installed
            .iter_mut()
            .find(|plugin| plugin.id == id)
    }

    pub(super) fn review_of(listing: &Listing) -> Review {
        Review {
            id: listing.id.clone(),
            name: listing.name.clone(),
            version: listing.version.clone(),
            authors: if listing.author.is_empty() {
                Vec::new()
            } else {
                vec![listing.author.clone()]
            },
            description: listing.description.clone(),
            changes: String::new(),
            icon: listing.icon.clone(),
            source: format!("https://codeberg.org/{}", listing.author.to_lowercase()),
            path: String::new(),
            commit: format!("{:0<40}", "c0ffee"),
            reviewed: listing.reviewed,
            capabilities: listing.capabilities.clone(),
            network: listing.network.clone(),
            memory_pages: DEFAULT_PAGES,
            dependencies: Vec::new(),
            blocks: false,
            replaces: None,
            assets: None,
            powerful: Vec::new(),
        }
    }

    pub(super) fn found(url: &str) -> Result<Review, FetchError> {
        let url = url.trim();
        if url.starts_with("git@") || url.starts_with("ssh://") {
            return Err(FetchError::Ssh);
        }
        let Some(rest) = url.strip_prefix("https://") else {
            return Err(FetchError::NotHttps);
        };
        let tail = rest.trim_end_matches('/');
        if tail.ends_with("/no-manifest") {
            return Err(FetchError::NoManifest);
        }
        if tail.ends_with("/lfs") {
            return Err(FetchError::LfsPointer("plugin.luau".into()));
        }
        if tail.ends_with("/huge") {
            return Err(FetchError::TooLarge);
        }
        if tail.ends_with("/slow") {
            return Err(FetchError::TimedOut);
        }
        let name = tail.rsplit('/').next().unwrap_or(tail);
        let title: String = name
            .split(['-', '_'])
            .filter(|word| !word.is_empty())
            .map(|word| {
                let mut letters = word.chars();
                letters.next().map_or_else(String::new, |first| {
                    first.to_uppercase().chain(letters).collect()
                })
            })
            .collect::<Vec<_>>()
            .join(" ");
        Ok(Review {
            id: format!("com.example.{}", name.to_lowercase()),
            name: if title.is_empty() {
                "Plugin".into()
            } else {
                title
            },
            version: "0.3.0".into(),
            authors: Vec::new(),
            description: String::new(),
            changes: String::new(),
            icon: None,
            source: url.to_owned(),
            path: url
                .split_once("#path=")
                .map_or_else(String::new, |(_, path)| path.to_owned()),
            commit: "7d1e4a90c3b2f5e6a7d8c9b0a1f2e3d4c5b6a7f8".into(),
            reviewed: false,
            capabilities: vec![
                "messages.read".into(),
                "messages.send.background".into(),
                "storage".into(),
            ],
            network: vec!["hooks.example.com".into()],
            memory_pages: 512,
            dependencies: vec![Dependency {
                name: "Word Filter".into(),
                version: "^1.4".into(),
                installed: true,
            }],
            blocks: false,
            replaces: None,
            assets: None,
            powerful: Vec::new(),
        })
    }
}
