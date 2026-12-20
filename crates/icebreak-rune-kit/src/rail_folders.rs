//! A folder on the server rail opening or closing, which the rail's own
//! screen and a folder's menu both do.

use std::collections::BTreeSet;

use icebreak_core::application::Action;

use crate::window::Window;

pub trait WindowAreaRail {
    /// Opens a folder or closes it, and keeps which are open for the next
    /// start, as the iced window does in `layout.toml`.
    fn toggle_folder(&mut self, id: &str);
    fn keep_folders(&mut self, open: BTreeSet<String>);
}

impl WindowAreaRail for Window {
    fn toggle_folder(&mut self, id: &str) {
        let mut open = self.client.state().open_folders.clone();
        if !open.remove(id) {
            open.insert(id.to_owned());
        }
        self.keep_folders(open);
    }

    fn keep_folders(&mut self, open: BTreeSet<String>) {
        self.prefs.set_value("open_folders", &open);
        self.dispatch(Action::OpenFolders(open.into_iter().collect()));
    }
}
