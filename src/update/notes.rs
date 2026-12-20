//! A release's description as the lines About shows: what changed, without
//! the install instructions, the commit list, links and the footer GitHub's
//! generated page adds.

/// The longest notes kept, in characters; the release's page has the rest.
const NOTES_LIMIT: usize = 4000;

/// A release's description as plain lines for About: without the install
/// instructions, the commit list's folded part, links and the footer, and
/// with a changelog line's `feat(scope): ` before and ` by @name in <sha>`
/// after it taken off. Headings of the release's own sections stay as lines.
pub(super) fn notes_of(body: &str) -> String {
    let mut lines: Vec<String> = Vec::new();
    let mut install = false;
    let mut folded = false;
    // The last line pushed was a heading, which its list follows closely.
    let mut heading = false;
    for line in body.lines().map(str::trim) {
        if line.starts_with("All changes:") {
            break;
        }
        if line.starts_with("<details") {
            folded = true;
            continue;
        }
        if line.starts_with("</details") {
            folded = false;
            continue;
        }
        if folded {
            continue;
        }
        if line.starts_with('#') {
            let level = line.chars().take_while(|c| *c == '#').count();
            let title = line.trim_start_matches('#').trim();
            if level <= 2 {
                // The page names its own sections: "What's new" is its title.
                install = title.eq_ignore_ascii_case("install");
                continue;
            }
            if !install && !title.is_empty() {
                if lines.last().is_some_and(|last| !last.is_empty()) {
                    lines.push(String::new());
                }
                lines.push(title.to_owned());
                heading = true;
            }
            continue;
        }
        if install || line.starts_with("A nightly build of ") {
            continue;
        }
        let line = line.replace("**", "").replace('`', "");
        let line = match line.strip_prefix("- ").or_else(|| line.strip_prefix("* ")) {
            Some(item) => format!("\u{2022} {}", entry(item)),
            None => line,
        };
        if line.is_empty() && (heading || lines.last().is_none_or(String::is_empty)) {
            continue;
        }
        heading = false;
        lines.push(line);
    }
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    while lines.first().is_some_and(String::is_empty) {
        lines.remove(0);
    }
    let mut notes = lines.join("\n");
    if notes.chars().count() > NOTES_LIMIT {
        let end = notes
            .char_indices()
            .nth(NOTES_LIMIT)
            .map_or(notes.len(), |(at, _)| at);
        // Cut at a line's end, not in the middle of a sentence.
        notes.truncate(notes[..end].rfind('\n').unwrap_or(end));
    }
    notes
}

/// Whether `kind` is a Conventional Commits prefix such as `fix` or `feat(ui)!`.
fn is_commit_kind(kind: &str) -> bool {
    const TYPES: [&str; 11] = [
        "feat", "fix", "perf", "refactor", "docs", "test", "build", "ci", "chore", "style",
        "revert",
    ];
    let kind = kind.strip_suffix('!').unwrap_or(kind);
    let word = match kind.split_once('(') {
        Some((word, scope)) if scope.ends_with(')') && !scope.contains(' ') => word,
        Some(_) => return false,
        None => kind,
    };
    TYPES.contains(&word)
}

/// A changelog entry as the release's page writes it, such as
/// `fix(ui): keep a link underlined by @name in 0a1b2c3`, without the type,
/// the scope and the credit.
fn entry(item: &str) -> String {
    let mut text = item;
    if let Some((kind, rest)) = text.split_once(": ")
        && is_commit_kind(kind)
    {
        text = rest;
    }
    if let Some((before, credit)) = text.rsplit_once(" by ") {
        let mut words = credit.split(' ');
        let who = words.next().unwrap_or_default();
        let commit_ok = match (words.next(), words.next(), words.next()) {
            (None, ..) => true,
            (Some("in"), Some(sha), None) => {
                (7..=40).contains(&sha.len()) && sha.chars().all(|c| c.is_ascii_hexdigit())
            }
            _ => false,
        };
        if commit_ok && !who.is_empty() {
            text = before;
        }
    }
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn notes_keep_what_changed_and_drop_the_rest() {
        let body = "A nightly build of main at abc, for testing.\n\n\
            ## Changes since v0.4.0-nightly.1\n\n### Features\n\n\
            - feat(ui): fold long messages with Show more by @6gah in f86b16852652dd9cad668958d3e66b4dceb50c0c\n\
            - feat: add Developer Mode by mistycalpi in ae6749c58741d437eb35003c42510dd6bc8163ad\n\n\
            ### Fixes\n\n- fix(voice)!: keep the call: all of it by @a in 1234567\n\
            - Add navigation, calls and extras by @Fayberr in 1eb921958c4e5b3b2e87d9f2d4330dbaedc9fb0b\n\n\
            <details><summary>Other changes (1)</summary>\n\n- docs: hidden by @a in 1234567\n\n</details>\n\n\
            All changes: https://github.com/desicebreak/icebreak/compare/a...b\n\nOn Arch Linux, install it.";
        assert_eq!(
            notes_of(body),
            "Features\n\u{2022} Fold long messages with Show more\n\u{2022} Add Developer Mode\n\n\
             Fixes\n\u{2022} Keep the call: all of it\n\u{2022} Add navigation, calls and extras"
        );
    }

    #[test]
    fn a_stable_releases_notes_skip_the_install_instructions() {
        let body = "Go Live on your **graphics card**.\n\n## Install\n\nRun `setup.exe`.\n\n\
            ### Linux\n\nDownload it.\n\n## What's new\n\nGo Live\n- Streams go out on `NVENC`.\n\
            - the soundboard: hear it\n";
        assert_eq!(
            notes_of(body),
            "Go Live on your graphics card.\n\nGo Live\n\u{2022} Streams go out on NVENC.\n\u{2022} The soundboard: hear it"
        );
        assert_eq!(notes_of(""), "");
        let long = format!("- {}\n", "word ".repeat(50)).repeat(40);
        assert!(notes_of(&long).chars().count() <= NOTES_LIMIT);
        assert!(!notes_of(&long).ends_with(' '));
    }
}
