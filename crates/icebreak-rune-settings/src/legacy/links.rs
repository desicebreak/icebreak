//! keep-yapfast-file
//!
//! Yapfast's claim on `discord:` links, carried over to Icebreak's (Windows).
//! The old window took the links by writing its own command under
//! `Software\Classes\discord`, and kept who had them before in the registry
//! (`registry::Backup`). Icebreak's Settings claims the links through Rune,
//! which keeps its own note of the previous handlers in the data folder
//! (`desktop_scheme::KEPT`, `url-scheme-previous`), so at the start:
//!
//! - a claim that still runs `yapfast.exe` (the installer has deleted it) is
//!   taken over: Rune claims the scheme again, and the old note becomes Rune's,
//!   so turning the switch off, or uninstalling, gives the links back to whoever
//!   had them before Yapfast;
//! - a claim the iced build made under the new name has no handler to take
//!   over, but its note becomes Rune's the same way;
//! - a note whose claim someone has since changed is stale and just goes.
//!
//! What Rune gives back is the command and the `URL Protocol` value, the two
//! things the old window kept and changed: the scheme's name and icon, which
//! Rune writes over, come back as they are for a scheme with none.

use std::path::Path;

use rune::{AppHandle, UrlSchemeHandler, UrlSchemeRestoreToken};

use super::registry::{self, Backup, Backups};
use icebreak_rune_kit::window::Window;

/// The scheme the old window claimed for Settings.
const SCHEME: &str = "discord";

/// Where the old window kept its note: Yapfast's, and the iced build's after
/// the rename.
const KEYS: [&str; 2] = [
    r"Software\Yapfast\DiscordProtocol",
    r"Software\Icebreak\DiscordProtocol",
];

const REG_SZ: u32 = 1;

/// Who has the scheme now, as far as the plan needs.
#[derive(Debug, PartialEq, Eq)]
struct Holder {
    /// The program its command runs.
    program: Option<String>,
    /// Whether it is this Icebreak.
    ours: bool,
}

impl Holder {
    fn of(handler: &UrlSchemeHandler) -> Self {
        Self {
            program: handler
                .path
                .as_deref()
                .map(|path| path.to_string_lossy().into_owned()),
            ours: handler.is_current_app,
        }
    }

    /// Whether the command runs Yapfast's program, as the old window set it.
    fn is_yapfast(&self) -> bool {
        let Some(program) = &self.program else {
            return false;
        };
        let name = program.rsplit(['\\', '/']).next().unwrap_or_default();
        name.eq_ignore_ascii_case("yapfast.exe") || name.eq_ignore_ascii_case("yapfast")
    }
}

/// What to do about the old notes found.
#[derive(Debug, Default, PartialEq, Eq)]
struct Plan {
    /// The note to give Rune for `discord:`.
    note: Option<UrlSchemeRestoreToken>,
    /// Whether the claim is the old program's, to claim again as this one.
    claim: bool,
    /// The keys whose notes are used up, or stale.
    forget: Vec<&'static str>,
}

fn plan(found: &[(&'static str, Backup)], holder: Option<&Holder>) -> Plan {
    if found.is_empty() {
        return Plan::default();
    }
    let old = holder.is_some_and(|holder| !holder.ours && holder.is_yapfast());
    let ours = holder.is_some_and(|holder| holder.ours);
    Plan {
        note: (old || ours)
            .then(|| found.iter().find_map(|(_, backup)| note(backup)))
            .flatten(),
        claim: old,
        forget: found.iter().map(|(key, _)| *key).collect(),
    }
}

/// The note as Rune keeps one for a Windows scheme: the registry values it
/// puts back (`token.rs`, `WindowsHkcuSnapshot`), each with its type and its
/// UTF-16 text in hex.
fn note(backup: &Backup) -> Option<UrlSchemeRestoreToken> {
    let mut slots = Vec::new();
    if backup.had_url_protocol {
        slots.push(format!("proto={REG_SZ}:{}", hex(&utf16(""))));
    }
    if backup.had_command {
        let (kind, command) = backup.command.as_ref()?;
        slots.push(format!("cmd={kind}:{}", hex(&utf16(command))));
    }
    let snapshot = if slots.is_empty() {
        "absent".to_owned()
    } else {
        format!("hkcu:{}", slots.join(";"))
    };
    format!("rune-url-scheme-restore:v1:windows:{SCHEME}:{snapshot}")
        .parse()
        .ok()
}

/// A registry string: UTF-16, little endian, with its end.
fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16()
        .chain([0])
        .flat_map(u16::to_le_bytes)
        .collect()
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut text, byte| {
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// Carries the old window's claim on `discord:` links over, as the module says.
/// Free where there is nothing of the old install: a registry read.
pub async fn carry_links(handle: &AppHandle<Window>, root: &Path) {
    let registry = registry::system();
    let found: Vec<_> = KEYS
        .into_iter()
        .filter_map(|key| Some((key, registry.backup(key)?)))
        .collect();
    if found.is_empty() {
        return;
    }
    let status = match handle.url_scheme_status(SCHEME).await {
        Ok(status) => status,
        Err(error) => {
            tracing::debug!(%error, "could not read Discord's link handler to carry the old one over");
            return;
        }
    };
    let plan = plan(&found, status.handler.as_ref().map(Holder::of).as_ref());
    // Rune's note first, then the claim, then the old notes go: a failure
    // leaves them for the next start.
    if let Some(note) = &plan.note
        && let Err(error) = crate::desktop_scheme::keep(root, SCHEME, note)
    {
        tracing::warn!(%error, "could not keep who had Discord's links before");
        return;
    }
    if plan.claim
        && let Err(error) = handle.claim_url_scheme(SCHEME).await
    {
        tracing::warn!(%error, "could not take over Discord's links from the old program");
        return;
    }
    for key in plan.forget {
        registry.forget(key);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn backup(had_command: bool, command: Option<&str>, had_url_protocol: bool) -> Backup {
        Backup {
            had_command,
            command: command.map(|command| (REG_SZ, command.to_owned())),
            had_url_protocol,
        }
    }

    fn holder(program: &str, ours: bool) -> Holder {
        Holder {
            program: Some(program.to_owned()),
            ours,
        }
    }

    const DISCORD: &str = r#""C:\Discord\Discord.exe" --url -- "%1""#;

    #[test]
    fn the_old_note_is_a_note_rune_reads_and_restores_from() {
        let token = note(&backup(true, Some(DISCORD), true)).expect("a note");
        // As Rune writes one, a type and the string in hex, which Rune's own
        // parser accepts.
        let text = token.to_string();
        assert!(
            text.starts_with("rune-url-scheme-restore:v1:windows:discord:hkcu:proto=1:0000;cmd=1:")
        );
        assert!(text.ends_with(&hex(&utf16(DISCORD))));
    }

    #[test]
    fn a_scheme_with_nothing_before_is_given_back_as_absent() {
        assert_eq!(
            note(&backup(false, None, false)).unwrap().to_string(),
            "rune-url-scheme-restore:v1:windows:discord:absent"
        );
        // A command that had no URL Protocol value: only the command.
        let text = note(&backup(true, Some("x"), false)).unwrap().to_string();
        assert!(!text.contains("proto"), "{text}");
        // Not a note: it had a command and didn't keep it.
        assert_eq!(note(&backup(true, None, true)), None);
    }

    #[test]
    fn a_claim_that_still_runs_the_old_program_is_taken_over_with_its_note() {
        let found = [(KEYS[0], backup(true, Some(DISCORD), true))];
        let old = holder(
            r"C:\Users\p\AppData\Local\Programs\Yapfast\yapfast.exe",
            false,
        );
        let plan = plan(&found, Some(&old));
        assert!(plan.claim, "claimed again as Icebreak");
        assert_eq!(plan.note, note(&found[0].1));
        assert_eq!(plan.forget, [KEYS[0]]);
    }

    #[test]
    fn the_iced_build_after_the_rename_keeps_its_claim_and_its_note_moves() {
        let found = [(KEYS[1], backup(false, None, false))];
        let ours = holder(r"C:\Icebreak\icebreak.exe", true);
        let plan = plan(&found, Some(&ours));
        assert!(!plan.claim, "it is Icebreak's already");
        assert!(plan.note.is_some());
        assert_eq!(plan.forget, [KEYS[1]]);
    }

    #[test]
    fn a_note_whose_claim_changed_since_just_goes() {
        let found = [(KEYS[0], backup(true, Some(DISCORD), true))];
        for holder in [Some(holder(DISCORD, false)), None] {
            let plan = plan(&found, holder.as_ref());
            assert_eq!((plan.note, plan.claim), (None, false));
            assert_eq!(plan.forget, [KEYS[0]], "stale");
        }
    }

    #[test]
    fn no_old_note_is_nothing_to_do() {
        assert_eq!(
            plan(&[], Some(&holder("yapfast.exe", false))),
            Plan::default()
        );
    }

    #[test]
    fn the_old_program_is_known_by_its_name_wherever_it_is() {
        assert!(holder(r"C:\a b\Yapfast\YAPFAST.EXE", false).is_yapfast());
        assert!(holder("/opt/yapfast", false).is_yapfast());
        assert!(!holder(r"C:\Yapfast\icebreak.exe", false).is_yapfast());
        assert!(!holder(r"C:\Discord\Discord.exe", false).is_yapfast());
    }
}
