//! Native file dialogs for plugins (`files.save`, `files.open`, and
//! installing a local `.js` file), shown through Rune's `Tx` as the other
//! dialogs are (`dialogs.rs`).

use icebreak_app_plugins::{OpenAsk, SaveAsk, hold_opened};
use icebreak_text::i18n::tr;
use rune::{FileHandleResult, Tx};

use crate::{dialogs::options, pump::Inbound, window::Window};

/// A save dialog for `ask`: the bytes are written where chosen, and
/// `Inbound::PluginSaved` reports back. Only the file's name ever returns to
/// core.
pub fn show_save(ask: SaveAsk, tx: &mut Tx) {
    let mut options = options(&icebreak_text::i18n::fill(
        tr("Save file from {}"),
        &[&ask.plugin_name],
    ));
    options.file_name = Some(ask.name.clone());
    tx.pick_save_file(options, move |w: &mut Window, result, _| {
        w.plugin_saved_where(ask, result);
    });
}

/// A file picker for `ask`: the picked file is copied into `ask.hold`
/// within `ask.max_bytes`, and `Inbound::PluginOpened` reports back.
pub fn show_open(ask: OpenAsk, tx: &mut Tx) {
    let mut options = options(&ask.dialog_title());
    if !ask.extensions.is_empty() {
        let extensions: Vec<&str> = ask.extensions.iter().map(String::as_str).collect();
        options = options.filter(tr("Allowed files"), &extensions);
    }
    tx.pick_file(options, move |w: &mut Window, result, _| {
        w.plugin_opened_what(ask, result);
    });
}

/// A file picker for a local `.js` plugin file.
pub fn show_file(tx: &mut Tx) {
    let options = options(tr("Install plugin (.js)")).filter("plugin", &["js"]);
    tx.pick_file(options, |w: &mut Window, result, _| {
        w.picked_one(result, Inbound::PluginFile);
    });
}

impl Window {
    fn plugin_saved_where(&mut self, ask: SaveAsk, result: FileHandleResult) {
        self.answered();
        let Some(send) = self.pump.sender() else {
            return;
        };
        let SaveAsk {
            plugin,
            call,
            bytes,
            ..
        } = ask;
        let report = move |saved| {
            send(Inbound::PluginSaved {
                plugin,
                call,
                saved,
            });
        };
        match result {
            Ok(None) => report(Ok(None)),
            Err(error) => report(Err(error.to_string())),
            Ok(Some(handle)) => {
                self.client.runtime().handle().spawn_blocking(move || {
                    report(
                        handle
                            .write_bytes(&bytes)
                            .map(|()| Some(handle.name().to_owned()))
                            .map_err(|error| error.to_string()),
                    );
                });
            }
        }
    }

    fn plugin_opened_what(&mut self, ask: OpenAsk, result: FileHandleResult) {
        self.answered();
        let Some(send) = self.pump.sender() else {
            return;
        };
        let OpenAsk {
            plugin,
            call,
            hold,
            max_bytes,
            ..
        } = ask;
        let report = move |opened| {
            send(Inbound::PluginOpened {
                plugin,
                call,
                opened,
            });
        };
        match result {
            Ok(None) => report(Ok(None)),
            Err(error) => report(Err(error.to_string())),
            Ok(Some(handle)) => {
                let staging = self.dialogs.staging.clone();
                self.client.runtime().handle().spawn_blocking(move || {
                    let opened = staging
                        .path_of(&handle)
                        .map_err(|error| format!("{} couldn't be read: {error}", handle.name()))
                        .and_then(|path| hold_opened(&path, &hold, max_bytes))
                        .map(Some);
                    report(opened);
                });
            }
        }
    }
}
