//! What a plugin's address means, and the index a repository may hold.
//!
//! A person installs a plugin by pasting the address they would give someone
//! else: the browser address of the plugin's repository, or of the folder inside
//! a repository that holds several plugins ([`Spec`]). This module turns that
//! text into the three things a fetch needs — repository, ref, folder — and
//! reads a repository's optional `icebreak-plugins.json`, which lists the folders
//! it holds ([`Index`]). Nothing here touches the disk or the network: the fetch
//! itself is the helper's, so what it needs to know is decided where it can be
//! tested without one.
//!
//! Normalizing is also what makes a plugin's identity. The lock file records
//! [`Spec::source`] and, for a repository that holds several plugins, the
//! folder, so two spellings of one repository have to land on one string: hence
//! `.git`, a trailing slash and a browser's `/tree/<ref>/` all come off, and
//! [`Spec::url`] writes back the address that names the same thing.
//!
//! Refused, each with a sentence saying what to paste instead: SSH, which needs
//! a key Icebreak doesn't hold; `http`, `git://` and `ext::`, which either can't
//! be trusted or run a program the URL names; and a folder that isn't one inside
//! the repository, since the install copies exactly that folder.

use serde_json::Value;

use super::API;

mod decode;

use decode::*;

/// The one scheme a network address may use.
const HTTPS: &str = "https://";

/// The scheme that reads a repository from this disk, for development and for
/// the helper's tests.
const FILE: &str = "file://";

/// Where one plugin lives: the repository, which ref, and the folder in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spec {
    /// The repository's https URL, without `.git`, without a trailing slash and
    /// without the fragment: this is what the lock file records.
    pub source: String,
    /// The branch or tag named after `@` or in a tree URL; `None` for the
    /// default branch.
    pub reference: Option<String>,
    /// The folder inside the repository that holds `icebreak-plugin.toml`, empty
    /// when it is at the root.
    pub path: String,
}

impl Spec {
    /// The address that names this plugin again, as the page shows it.
    pub fn url(&self) -> String {
        let mut url = String::with_capacity(self.source.len() + self.path.len() + 16);
        url.push_str(&self.source);
        if let Some(reference) = &self.reference {
            url.push('@');
            url.push_str(reference);
        }
        if !self.path.is_empty() {
            url.push_str("#path=");
            url.push_str(&self.path);
        }
        url
    }
}

/// Why an address gave no plugin, each said plainly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Error {
    /// Nothing was typed, or only spaces.
    Empty,
    /// No `://`, so there is no address in it.
    NotUrl(String),
    /// A scheme other than `https` or `file`, as it is written: `http://`,
    /// `git://`, `ext::`.
    Scheme(String),
    /// An `ssh://` address, or git's `user@host:owner/repo` form.
    Ssh,
    /// A host, or a local directory, with no repository in it.
    NoRepository,
    /// A fragment that names no folder, holding what was written after `#`.
    Fragment(String),
    /// A folder that isn't one inside the repository, holding it as written.
    Path(String),
    /// A tree address and a `#path=` naming two different folders.
    PathConflict { tree: String, named: String },
    /// An `@` and a tree address naming two different refs.
    RefConflict { tree: String, named: String },
    /// An `@` with nothing after it.
    EmptyRef,
    /// An `@` that isn't at the end of the address, so it can't be a ref and
    /// can't be part of a repository's address either.
    StrayRef,
    /// An index asked for by an address that names a folder, though an index is
    /// at the repository's root.
    IndexSource,
    /// An index that isn't TOML, or not the TOML this reads, and why.
    IndexNotToml(String),
    /// An index for another API version; `None` when it names none.
    IndexApi(Option<u64>),
    /// An index that lists no plugin.
    IndexEmpty,
    /// An index that lists one folder twice.
    IndexDuplicate(String),
}

impl Error {
    /// What the page says, in plain words, as `page::FetchError::text` does.
    pub fn text(&self) -> String {
        match self {
            Error::Empty => "A plugin's address is the https:// address of its repository.".into(),
            Error::NotUrl(written) => format!(
                "`{written}` isn't a web address. Paste the https:// address of the plugin's \
                 repository."
            ),
            Error::Scheme(scheme) => {
                format!("`{scheme}` can't be installed. Use the repository's https:// address.")
            }
            Error::Ssh => {
                "SSH addresses can't be installed. Use the repository's https:// address.".into()
            }
            Error::NoRepository => {
                "That address names no repository. Paste the repository's own address.".into()
            }
            Error::Fragment(written) if written.starts_with("path=") => {
                "`#path=` names no folder. Write `#path=plugins/<name>`.".into()
            }
            Error::Fragment(written) => format!(
                "`#{written}` isn't part of a plugin's address. A folder is named with \
                 `#path=plugins/<name>`."
            ),
            Error::Path(written) if written.is_empty() => {
                "A folder inside a repository can't be empty.".into()
            }
            Error::Path(written) => format!(
                "`{written}` isn't a folder inside the repository. It can't be absolute and \
                 can't climb out with `..`."
            ),
            Error::PathConflict { tree, named } => format!(
                "That address names two folders, `{tree}` in its tree address and `{named}` \
                 after `#path=`."
            ),
            Error::RefConflict { tree, named } => format!(
                "That address names two refs, `{named}` after `@` and `{tree}` in its tree \
                 address."
            ),
            Error::EmptyRef => "`@` needs a branch, tag or commit after it.".into(),
            Error::StrayRef => "A ref is named after `@` at the end of the address, as in \
                 https://github.com/owner/repo@v1.4."
                .into(),
            Error::IndexSource => {
                "That address names a folder, but a repository's index is at its root.".into()
            }
            Error::IndexNotToml(why) => {
                format!("That repository's icebreak-plugins.toml can't be read: {why}.")
            }
            Error::IndexApi(Some(api)) => format!(
                "That repository's icebreak-plugins.toml is for plugin API {api}; this Icebreak \
                 reads API {API}."
            ),
            Error::IndexApi(None) => {
                "That repository's icebreak-plugins.toml doesn't name its plugin API.".into()
            }
            Error::IndexEmpty => "That repository's icebreak-plugins.toml lists no plugins.".into(),
            Error::IndexDuplicate(path) => {
                format!("That repository's icebreak-plugins.toml lists `{path}` twice.")
            }
        }
    }
}

/// Reads what a person typed.
pub fn parse(url: &str) -> Result<Spec, Error> {
    let text = url.trim();
    if text.is_empty() {
        return Err(Error::Empty);
    }
    // `ext::` hands git a program to run, and has no `://` to read a scheme
    // from, so it's refused by name.
    if text.starts_with("ext::") {
        return Err(Error::Scheme("ext::".to_owned()));
    }
    let Some((scheme, after)) = text.split_once("://") else {
        // `git@host:owner/repo`, which git reads as SSH and Icebreak can't.
        return match (text.find('@'), text.find(':')) {
            (Some(at), Some(colon)) if at > 0 && at < colon => Err(Error::Ssh),
            _ => Err(Error::NotUrl(text.to_owned())),
        };
    };
    match scheme.to_ascii_lowercase().as_str() {
        "https" => https(after),
        "file" => local(after),
        "ssh" | "ssh+git" | "git+ssh" => Err(Error::Ssh),
        other => Err(Error::Scheme(format!("{other}://"))),
    }
}

/// A repository's `icebreak-plugins.toml`: the folders that hold a plugin, in the
/// order the file lists them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Index {
    /// One [`Spec`] per folder, already naming its repository and ref, so the
    /// page can offer one and the helper can install it without joining
    /// strings again.
    pub plugins: Vec<Spec>,
}

/// Reads a repository's index; paths are checked like a `#path=`.
pub fn parse_index(source: &str, text: &str) -> Result<Index, Error> {
    let repository = parse(source)?;
    if !repository.path.is_empty() {
        return Err(Error::IndexSource);
    }
    let value: Value = toml::from_str(text).map_err(|why| Error::IndexNotToml(why.to_string()))?;
    let Value::Object(listed) = &value else {
        return Err(Error::IndexNotToml("it isn't a TOML table".to_owned()));
    };
    // The API version first: a file written for another Icebreak may mean
    // something else by everything below it.
    match listed.get("api").and_then(Value::as_u64) {
        Some(api) if api == u64::from(API) => {}
        other => return Err(Error::IndexApi(other)),
    }
    let entries = listed
        .get("plugins")
        .and_then(Value::as_array)
        .filter(|entries| !entries.is_empty())
        .ok_or(Error::IndexEmpty)?;
    let mut plugins: Vec<Spec> = Vec::with_capacity(entries.len());
    for entry in entries {
        let Some(written) = entry.as_str() else {
            return Err(Error::IndexNotToml(
                "a plugin it lists isn't a folder name".to_owned(),
            ));
        };
        let path = folder(written)?;
        // A folder listed twice is one plugin offered twice; an index holds
        // tens of folders, so a scan costs less than a set.
        if plugins.iter().any(|spec| spec.path == path) {
            return Err(Error::IndexDuplicate(path));
        }
        plugins.push(Spec {
            source: repository.source.clone(),
            reference: repository.reference.clone(),
            path,
        });
    }
    Ok(Index { plugins })
}

/// Reads `https://host/owner/repo`, with an optional `@ref`, a forge's tree
/// address, or a `#path=`. `after` is what follows `https://`.
fn https(after: &str) -> Result<Spec, Error> {
    let (body, named) = split_fragment(after)?;
    // A ref may hold `/`, so the `@` that counts is the one after the last `/`:
    // the end of the address, before the fragment.
    let (body, at_ref) = match body.rsplit_once('@') {
        Some((head, reference)) if !reference.contains('/') => (head, Some(reference)),
        _ => (body, None),
    };
    let Some((host, inside)) = body.split_once('/') else {
        return Err(Error::NoRepository);
    };
    if host.is_empty() || host.contains('@') {
        return Err(Error::NoRepository);
    }
    let mut segments: Vec<&str> = inside.split('/').filter(|part| !part.is_empty()).collect();

    // A browser address names a folder inside a repository: `/tree/<ref>/<path>`
    // on GitHub, `/-/tree/<ref>/<path>` on GitLab. They are what a person has on
    // screen when they copy the address, so they are what a person pastes.
    let mut reference = None;
    let mut path = String::new();
    if let Some((end, marker)) = tree_marker(&segments) {
        let forged = *segments.get(marker).ok_or(Error::EmptyRef)?;
        path = match segments.get(marker + 1..) {
            Some(inner) if !inner.is_empty() => folder(&inner.join("/"))?,
            _ => String::new(),
        };
        segments.truncate(end);
        if let Some(asked) = at_ref
            && asked != forged
        {
            return Err(Error::RefConflict {
                tree: forged.to_owned(),
                named: asked.to_owned(),
            });
        }
        reference = Some(forged.to_owned());
    } else if let Some(asked) = at_ref {
        if asked.is_empty() {
            return Err(Error::EmptyRef);
        }
        reference = Some(asked.to_owned());
    }
    // An `@` that isn't a ref stays in the repository's own path, where it
    // would name nothing git can fetch; say what an `@` is for instead.
    if segments.iter().any(|segment| segment.contains('@')) {
        return Err(Error::StrayRef);
    }
    if segments.len() < 2 {
        return Err(Error::NoRepository);
    }
    // A browser address ends in `.git` as often as not; git takes both, and the
    // lock file should hold one.
    let last = segments.len() - 1;
    let name = segments[last].trim_end_matches(".git");
    if name.is_empty() {
        return Err(Error::NoRepository);
    }
    segments[last] = name;

    if let Some(asked) = named {
        if path.is_empty() {
            path = asked;
        } else if path != asked {
            // The two ways of naming the folder must agree, or it isn't clear
            // which plugin is meant.
            return Err(Error::PathConflict {
                tree: path,
                named: asked,
            });
        }
    }

    let mut source = String::with_capacity(HTTPS.len() + host.len() + inside.len());
    source.push_str(HTTPS);
    source.push_str(host);
    for segment in &segments {
        source.push('/');
        source.push_str(segment);
    }
    Ok(Spec {
        source,
        reference,
        path,
    })
}

/// Reads `file:///a/repository`, for local development and for the tests.
fn local(after: &str) -> Result<Spec, Error> {
    let (body, path) = split_fragment(after)?;
    let source = body.trim_end_matches('/');
    if !source.starts_with('/') || source.trim_matches('/').is_empty() {
        return Err(Error::NoRepository);
    }
    // No `@ref` here: a directory's own name may hold an `@`, and a local
    // checkout is being tried as it is on this disk.
    Ok(Spec {
        source: format!("{FILE}{source}"),
        reference: None,
        path: path.unwrap_or_default(),
    })
}

/// The address without its `#path=` fragment, and the folder it names.
fn split_fragment(after: &str) -> Result<(&str, Option<String>), Error> {
    let Some((body, fragment)) = after.split_once('#') else {
        return Ok((after, None));
    };
    let Some(written) = fragment.strip_prefix("path=") else {
        // Only a folder may follow `#`; a second suffix would be ignored, so
        // it's said instead.
        return Err(Error::Fragment(fragment.to_owned()));
    };
    if written.is_empty() || fragment.contains('&') || fragment.contains('#') {
        return Err(Error::Fragment(fragment.to_owned()));
    }
    Ok((body, Some(folder(written)?)))
}

/// Where a tree address puts the repository's end, and the ref after the
/// `tree`.
fn tree_marker(segments: &[&str]) -> Option<(usize, usize)> {
    for (index, segment) in segments.iter().enumerate() {
        // A repository may be called `tree`; the marker is below the owner (and
        // any group, on GitLab).
        if index < 2 {
            continue;
        }
        if *segment == "tree" {
            return Some((index, index + 1));
        }
        if *segment == "-" && segments.get(index + 1) == Some(&"tree") {
            return Some((index, index + 2));
        }
    }
    None
}

/// Reads a folder inside a repository: relative, made of `/`-separated parts,
/// and never climbing out, with `%XX` escapes decoded first so one that spells
/// `..` is refused.
fn folder(written: &str) -> Result<String, Error> {
    if written.is_empty() {
        return Err(Error::Path(String::new()));
    }
    let mut folder = String::with_capacity(written.len());
    let decoded = decode(written).ok_or_else(|| Error::Path(written.to_owned()))?;
    // A backslash isn't a separator here, and on Windows it would be one: a
    // folder is written with `/`.
    if decoded.contains('\\') {
        return Err(Error::Path(written.to_owned()));
    }
    for segment in decoded.split('/') {
        if segment.is_empty() || segment == ".." {
            return Err(Error::Path(written.to_owned()));
        }
        // `.` names the folder it is in, so dropping it keeps two spellings of
        // one folder from disagreeing.
        if segment == "." {
            continue;
        }
        if !folder.is_empty() {
            folder.push('/');
        }
        folder.push_str(segment);
    }
    if folder.is_empty() {
        return Err(Error::Path(written.to_owned()));
    }
    Ok(folder)
}

#[cfg(test)]
mod tests;
