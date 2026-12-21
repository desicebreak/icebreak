//! Giving `discord:` and `icebreak:` back without a window, which is what
//! uninstalling does (`icebreak --release-discord-links`, run by the Windows
//! installer): there is no event loop for Rune's `AppHandle` to queue the
//! restore on, so each scheme's restore goes to the backend Rune would have
//! queued it to, and the answer is waited for here.

use std::{
    path::Path,
    sync::{Arc, Mutex},
};

use rune::{UrlSchemeError, UrlSchemeRestore, UrlSchemeRestoreToken};
use rune_el::open_url::scheme::{Slot, poll_slot};
use rune_shell::open_url::scheme::{Reply, Request, dispatch_native};

use icebreak_rune_settings::desktop_scheme::{KEPT, read_kept, schemes};

/// Puts each scheme's previous handler back where Icebreak still has it,
/// and forgets what was kept. A scheme with nothing kept is only taken off.
pub async fn release_discord_links(app_id: &str, root: &Path) -> Result<(), UrlSchemeError> {
    // Rune names the desktop entry and the registry's program by this.
    rune::set_app_id(app_id);
    let kept = read_kept(root);
    let mut failed = None;
    for scheme in schemes() {
        let token = kept
            .iter()
            .find(|(kept, _)| kept == scheme)
            .map(|(_, token)| token.clone());
        match restore(scheme, token).await {
            Ok(UrlSchemeRestore::Restored | UrlSchemeRestore::NotCurrentDefault) => {}
            Err(error) => {
                tracing::warn!(%error, scheme, "could not give a link scheme back");
                failed = Some(error);
            }
        }
    }
    // What failed stays kept, for the next try.
    match failed {
        Some(error) => Err(error),
        None => {
            if let Err(error) = std::fs::remove_file(root.join(KEPT))
                && error.kind() != std::io::ErrorKind::NotFound
            {
                tracing::warn!(%error, "could not forget the previous link handlers");
            }
            Ok(())
        }
    }
}

async fn restore(
    scheme: &str,
    previous: Option<UrlSchemeRestoreToken>,
) -> Result<UrlSchemeRestore, UrlSchemeError> {
    let slot = Arc::new(Mutex::new(Slot::default()));
    dispatch_native(Request::Restore {
        scheme: scheme.to_owned(),
        previous,
        reply: Reply(slot.clone()),
    });
    std::future::poll_fn(|cx| poll_slot(&slot, cx)).await
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use rune::UrlSchemeRestoreToken;

    use super::*;

    /// Claims `discord:` and `icebreak:` in a private home, as Settings does,
    /// and gives them back as the uninstaller does. Sets the process's
    /// environment, so it runs alone: `cargo test -p icebreak-rune release --
    /// --ignored`.
    #[test]
    #[ignore = "sets the process's home and XDG folders"]
    fn the_uninstaller_gives_the_links_back() {
        let home = tempfile::tempdir().unwrap();
        let (config, data) = (home.path().join("config"), home.path().join("data"));
        let applications = data.join("applications");
        std::fs::create_dir_all(&config).unwrap();
        std::fs::create_dir_all(&applications).unwrap();
        let list = config.join("mimeapps.list");
        let before = "[Default Applications]\nx-scheme-handler/discord=vesktop.desktop;\n";
        std::fs::write(&list, before).unwrap();
        std::fs::write(
            applications.join("vesktop.desktop"),
            "[Desktop Entry]\nType=Application\nName=Vesktop\nExec=/bin/true %u\nMimeType=x-scheme-handler/discord;\n",
        )
        .unwrap();
        // SAFETY: the test is ignored by default and run alone.
        unsafe {
            std::env::set_var("HOME", home.path());
            std::env::set_var("XDG_CONFIG_HOME", &config);
            std::env::set_var("XDG_DATA_HOME", &data);
            std::env::remove_var("XDG_DATA_DIRS");
            std::env::remove_var("WAYLAND_DISPLAY");
            std::env::remove_var("DISPLAY");
        }
        let app_id = "io.github.desicebreak.Test";
        rune::set_app_id(app_id);
        let root = home.path().join("root");
        std::fs::create_dir_all(&root).unwrap();
        futures_block(async {
            let mut kept = Vec::new();
            for scheme in schemes() {
                let slot = Arc::new(Mutex::new(Slot::default()));
                dispatch_native(Request::Claim {
                    scheme: scheme.to_owned(),
                    reply: Reply(slot.clone()),
                });
                let token: UrlSchemeRestoreToken = std::future::poll_fn(|cx| poll_slot(&slot, cx))
                    .await
                    .unwrap();
                kept.push(format!("{scheme} {token}\n"));
            }
            std::fs::write(root.join(KEPT), kept.concat()).unwrap();
            let claimed = std::fs::read_to_string(&list).unwrap();
            assert!(
                claimed.contains(&format!("x-scheme-handler/discord={app_id}.desktop")),
                "{claimed}"
            );
            release_discord_links(app_id, &root).await.unwrap();
        });
        let released = std::fs::read_to_string(&list).unwrap();
        assert!(
            released.contains("x-scheme-handler/discord=vesktop.desktop"),
            "{released}"
        );
        assert!(!released.contains(app_id), "{released}");
        assert!(!root.join(KEPT).exists());
    }

    fn futures_block<T>(future: impl std::future::Future<Output = T>) -> T {
        let mut future = std::pin::pin!(future);
        let waker = std::task::Waker::noop();
        let mut cx = std::task::Context::from_waker(waker);
        loop {
            if let std::task::Poll::Ready(value) = future.as_mut().poll(&mut cx) {
                return value;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
}
