//! What the device says about its network, for what keeps a connection up.
//! A phone's system tells it ([`available`], [`lost`]). Elsewhere nothing
//! does, so it reads as online and never changes, and nothing waits on it.

use std::sync::LazyLock;

use tokio::sync::watch;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Link {
    pub online: bool,
    /// Counts the networks the device moved to or lost.
    pub changes: u64,
}

static LINK: LazyLock<watch::Sender<Link>> = LazyLock::new(|| {
    watch::Sender::new(Link {
        online: true,
        changes: 0,
    })
});

/// The device moved to another network, or got one again.
pub fn available() {
    LINK.send_modify(|link| {
        link.online = true;
        link.changes += 1;
    });
}

/// The device has no network.
pub fn lost() {
    LINK.send_if_modified(|link| {
        let was = link.online;
        link.online = false;
        link.changes += u64::from(was);
        was
    });
}

/// One connection's view of the link: what changed since it last asked.
pub struct Watch(watch::Receiver<Link>);

pub fn watch() -> Watch {
    Watch(LINK.subscribe())
}

impl Watch {
    pub fn online(&self) -> bool {
        self.0.borrow().online
    }

    /// Waits for the next change, and says whether there is a network now.
    /// Cancel-safe, so it can be a branch of a `select!`.
    pub async fn changed(&mut self) -> bool {
        // The sender is a static, so it can't have gone.
        let _ = self.0.changed().await;
        self.0.borrow_and_update().online
    }

    /// Waits until there is a network, at once if there is one. What changed
    /// before it returns counts as seen.
    pub async fn wait_online(&mut self) {
        let _ = self.0.wait_for(|link| link.online).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn losing_and_getting_a_network_are_each_told_once() {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .build()
            .unwrap();
        runtime.block_on(async {
            let mut watch = watch();
            assert!(watch.online());
            lost();
            assert!(!watch.changed().await);
            let lost_at = LINK.borrow().changes;
            lost();
            assert_eq!(LINK.borrow().changes, lost_at);
            available();
            assert!(watch.changed().await);
            watch.wait_online().await;
        });
    }
}
