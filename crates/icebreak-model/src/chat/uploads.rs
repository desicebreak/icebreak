use super::*;

/// A file waiting in the composer to go with the next message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Staged {
    pub path: PathBuf,
    pub name: String,
    pub size: u64,
    /// A picture the composer can preview.
    pub image: bool,
    /// Covered until clicked, where the room's network has spoilers.
    pub spoiler: bool,
    /// Its alt text, where the network keeps one; empty for none.
    pub description: String,
}

/// The most characters a file's alt text may have, as Discord limits it.
pub const MAX_DESCRIPTION: usize = 1024;

/// The name a file has on disk.
fn file_name(path: &std::path::Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}

impl Staged {
    /// The file at `path`, if it's one a message here may carry: at most
    /// `limit` bytes.
    pub fn read(path: PathBuf, limit: u64) -> Result<Self, String> {
        let name = file_name(&path);
        let metadata = std::fs::metadata(&path)
            .ok()
            .filter(std::fs::Metadata::is_file)
            .ok_or_else(|| format!("Icebreak could not read {name}."))?;
        if metadata.len() > limit {
            return Err(format!(
                "{name} is {}; files here can be up to {}.",
                file_size(metadata.len()),
                file_size(limit)
            ));
        }
        let image = path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                ["png", "jpg", "jpeg", "gif", "webp"].contains(&extension.to_lowercase().as_str())
            });
        Ok(Self {
            path,
            name,
            size: metadata.len(),
            image,
            spoiler: false,
            description: String::new(),
        })
    }
}

/// Why files dropped on the window can't go with the next message, in the
/// words of Discord's client, which refuses such a drop whole.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Something other than files, such as a folder.
    Invalid,
    /// With the files already waiting, more than [`MAX_FILES`].
    TooMany,
    /// One is larger than the conversation's limit, in bytes.
    TooLarge(u64),
}

impl Refusal {
    /// Why files dropped with `staged` waiting and a limit of `limit` bytes
    /// each can't go, if they can't.
    pub fn of(paths: &[PathBuf], staged: usize, limit: u64) -> Option<Self> {
        if paths.is_empty() || !paths.iter().all(|path| path.is_file()) {
            return Some(Self::Invalid);
        }
        if staged + paths.len() > MAX_FILES {
            return Some(Self::TooMany);
        }
        paths
            .iter()
            .any(|path| std::fs::metadata(path).is_ok_and(|metadata| metadata.len() > limit))
            .then_some(Self::TooLarge(limit))
    }

    pub fn title(&self) -> &'static str {
        match self {
            Self::Invalid => "Invalid file type",
            Self::TooMany => "Too many uploads!",
            Self::TooLarge(_) => "Your files are too powerful",
        }
    }

    pub fn help(&self) -> String {
        match self {
            Self::Invalid => "That file type is not supported.".into(),
            Self::TooMany => format!("You can only upload {MAX_FILES} files at a time!"),
            // As Discord's client writes sizes here, to two places.
            Self::TooLarge(limit) => format!(
                "Max file size is {:.2} MB please.",
                *limit as f64 / 1_048_576.
            ),
        }
    }
}

/// A file going with a message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OutgoingFile {
    pub path: PathBuf,
    /// The public name, which can differ from the local scratch filename.
    pub name: String,
    /// Marked as a spoiler, which only Discord keeps.
    pub spoiler: bool,
    /// Its alt text, which only Discord keeps.
    pub description: Option<String>,
}

impl From<&Staged> for OutgoingFile {
    fn from(file: &Staged) -> Self {
        Self {
            path: file.path.clone(),
            // A name rubbed out is the file's own again.
            name: match file.name.trim() {
                "" => file_name(&file.path),
                name => name.to_owned(),
            },
            spoiler: file.spoiler,
            description: Some(file.description.trim())
                .filter(|words| !words.is_empty())
                .map(str::to_owned),
        }
    }
}

impl From<PathBuf> for OutgoingFile {
    fn from(path: PathBuf) -> Self {
        Self {
            name: file_name(&path),
            path,
            spoiler: false,
            description: None,
        }
    }
}

/// A file size as people read it: bytes, KB, then MB.
pub fn file_size(bytes: u64) -> String {
    match bytes {
        0..1_024 => format!("{bytes} B"),
        1_024..1_048_576 => format!("{:.0} KB", bytes as f64 / 1_024.),
        _ => {
            let megabytes = bytes as f64 / 1_048_576.;
            if megabytes.fract() == 0.0 {
                format!("{megabytes:.0} MB")
            } else {
                format!("{megabytes:.1} MB")
            }
        }
    }
}

/// Makes `list` share `items`, keeping what it held at each place where the
/// item there is the same one, or equal to it. Returns whether it changed.
pub fn sync_list<'a, T: PartialEq + 'a>(
    list: &mut Vec<Arc<T>>,
    items: impl IntoIterator<Item = &'a Arc<T>>,
) -> bool {
    sync_with(
        list,
        items,
        |held, item| Arc::ptr_eq(held, item) || **held == ***item,
        Arc::clone,
    )
}

/// [`sync_list`] for items made afresh: the list keeps what it held where
/// that's equal to the new item, so whoever shares it goes on sharing it.
pub fn share_list<T: PartialEq>(
    list: &mut Vec<Arc<T>>,
    items: impl IntoIterator<Item = T>,
) -> bool {
    sync_with(list, items, |held, item| **held == *item, Arc::new)
}

/// [`share_list`] for a list kept as a slice, as an account's view keeps
/// its rooms: `before` itself when nothing changed, so whoever holds it can
/// tell by its address, else a new slice sharing every item that stayed.
pub fn share_slice<T: PartialEq>(
    before: &Arc<[Arc<T>]>,
    items: impl IntoIterator<Item = T>,
) -> Arc<[Arc<T>]> {
    let mut items = items.into_iter();
    let mut matched = 0;
    let first_diff = loop {
        match (before.get(matched), items.next()) {
            (Some(held), Some(item)) if **held == item => matched += 1,
            (_, Some(item)) => break Some(Some(item)),
            (Some(_), None) => break Some(None),
            (None, None) => break None,
        }
    };
    let Some(first_diff) = first_diff else {
        return before.clone();
    };
    let Some(first_item) = first_diff else {
        return before[..matched].iter().map(Arc::clone).collect();
    };
    let mut list = Vec::with_capacity(matched + 1 + items.size_hint().0);
    list.extend(before[..matched].iter().map(Arc::clone));
    list.push(Arc::new(first_item));
    for item in items {
        match before.get(list.len()) {
            Some(held) if **held == item => list.push(Arc::clone(held)),
            _ => list.push(Arc::new(item)),
        }
    }
    list.into()
}

pub(super) fn sync_with<T, I>(
    list: &mut Vec<Arc<T>>,
    items: impl IntoIterator<Item = I>,
    same: impl Fn(&Arc<T>, &I) -> bool,
    share: impl Fn(I) -> Arc<T>,
) -> bool {
    let mut changed = false;
    let mut count = 0;
    for item in items {
        match list.get_mut(count) {
            Some(held) if same(held, &item) => {}
            Some(held) => {
                *held = share(item);
                changed = true;
            }
            None => {
                list.push(share(item));
                changed = true;
            }
        }
        count += 1;
    }
    changed |= list.len() > count;
    list.truncate(count);
    // Growing a room at a time can leave room for twice as many; keep slack
    // and ignore small lists so transient drops don't thrash.
    if list.capacity() >= 64 && list.capacity() > count.saturating_mul(2) {
        list.shrink_to(count + count / 4);
    }
    changed
}
