use super::*;

impl Store {
    /// A store for the plugins' folder, `<data>/plugins`.
    pub fn new(folder: PathBuf) -> Self {
        Self {
            folder,
            writer: Arc::new(Mutex::new(None)),
        }
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    /// Keeps `values` as `plugin`'s, soon. Until the file holds them, every
    /// reader of it sees them already ([`pending`]): the next edit, the plugin's
    /// `settings.get`, the menus that follow a setting.
    pub fn save(&self, plugin: &str, values: &Values) {
        hold(&path(&self.folder, plugin), values.to_json());
        self.send(Message::Save(plugin.to_owned(), values.clone()));
    }

    /// Writes what's waiting now, and returns once it's written.
    pub fn flush(&self) {
        let (done, wait) = mpsc::channel();
        self.send(Message::Flush(done));
        let _ = wait.recv();
    }

    pub(super) fn send(&self, message: Message) {
        let mut writer = self
            .writer
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let message = match writer.as_ref() {
            Some(sender) => match sender.send(message) {
                Ok(()) => return,
                Err(mpsc::SendError(message)) => message,
            },
            None => message,
        };
        let (sender, receiver) = mpsc::channel();
        let _ = sender.send(message);
        *writer = Some(sender);
        let folder = self.folder.clone();
        let slot = Arc::clone(&self.writer);
        let started = thread::Builder::new()
            .name("plugin-settings".into())
            .spawn(move || write_loop(&folder, &receiver, &slot));
        if let Err(error) = started {
            tracing::warn!(%error, "couldn't start writing plugin settings");
            *writer = None;
        }
    }
}

impl Drop for Store {
    /// Writes what's waiting, as Icebreak quits.
    fn drop(&mut self) {
        let running = self
            .writer
            .lock()
            .map(|writer| writer.is_some())
            .unwrap_or(false);
        if running {
            self.flush();
        }
    }
}

pub(super) fn write_loop(
    folder: &Path,
    receiver: &mpsc::Receiver<Message>,
    slot: &Mutex<Option<mpsc::Sender<Message>>>,
) {
    let mut waiting: BTreeMap<String, Values> = BTreeMap::new();
    let mut since: Option<Instant> = None;
    loop {
        let timeout = match since {
            Some(first) => DEBOUNCE.min(LONGEST_WAIT.saturating_sub(first.elapsed())),
            None => IDLE,
        };
        match receiver.recv_timeout(timeout) {
            Ok(Message::Save(plugin, values)) => {
                waiting.insert(plugin, values);
                since.get_or_insert_with(Instant::now);
            }
            Ok(Message::Flush(done)) => {
                write_all(folder, &mut waiting);
                since = None;
                let _ = done.send(());
            }
            Err(mpsc::RecvTimeoutError::Timeout) if since.is_some() => {
                write_all(folder, &mut waiting);
                since = None;
            }
            Err(_) => {
                // Idle: end, unless a change came as the thread decided to.
                let mut writer = slot
                    .lock()
                    .unwrap_or_else(std::sync::PoisonError::into_inner);
                match receiver.try_recv() {
                    Ok(Message::Save(plugin, values)) => {
                        waiting.insert(plugin, values);
                        since.get_or_insert_with(Instant::now);
                    }
                    Ok(Message::Flush(done)) => {
                        write_all(folder, &mut waiting);
                        let _ = done.send(());
                    }
                    Err(_) => {
                        *writer = None;
                        return;
                    }
                }
            }
        }
    }
}

pub(super) fn write_all(folder: &Path, waiting: &mut BTreeMap<String, Values>) {
    for (plugin, values) in std::mem::take(waiting) {
        if let Err(error) = write(folder, &plugin, &values) {
            tracing::warn!(plugin, %error, "couldn't store a plugin's settings");
        }
    }
}

/// The file at `path` as JSON, with what is saved and not written over it.
pub fn read_with_pending(path: &Path) -> Option<Json> {
    let file = std::fs::read_to_string(path)
        .ok()
        .and_then(|text| toml::from_str::<Json>(&text).ok());
    match (file, pending(path)) {
        (Some(Json::Object(mut file)), Some(Json::Object(held))) => {
            file.extend(held);
            Some(Json::Object(file))
        }
        (file, None) => file,
        (_, held) => held,
    }
}

/// Writes one plugin's values, unless the file holds them already.
pub fn write(folder: &Path, plugin: &str, values: &Values) -> std::io::Result<()> {
    let path = path(folder, plugin);
    let written = write_at(&path, values);
    // On disk now: readers go back to the file, unless a newer save came.
    let json = values.to_json();
    if written.is_ok() {
        pending::written(&path, &json);
    }
    written
}

pub(super) fn write_at(path: &Path, values: &Values) -> std::io::Result<()> {
    // A key the manifest no longer declares stays in the file, so a plugin
    // that renamed a setting still reads the old value with `settings.saved`.
    let mut json = values.to_json();
    if let (Json::Object(written), Ok(text)) = (&mut json, std::fs::read_to_string(path))
        && let Ok(Json::Object(saved)) = toml::from_str::<Json>(&text)
    {
        for (key, value) in saved {
            written.entry(key).or_insert(value);
        }
    }
    let text = toml::to_string_pretty(&json).map_err(std::io::Error::other)?;
    let bytes = text.as_bytes();
    if std::fs::read(path).is_ok_and(|stored| stored == bytes) {
        return Ok(());
    }
    let directory = path.parent().expect("the path has a folder");
    std::fs::create_dir_all(directory)?;
    let mut file = tempfile::NamedTempFile::new_in(directory)?;
    file.write_all(bytes)?;
    file.as_file().sync_all()?;
    file.persist(path).map_err(|error| error.error)?;
    Ok(())
}
