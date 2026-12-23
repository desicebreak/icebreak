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

/// A device's network: the one of this process ([`watch`]), or a test's own.
pub struct Signal(watch::Sender<Link>);

impl Default for Signal {
    fn default() -> Self {
        Self(watch::Sender::new(Link {
            online: true,
            changes: 0,
        }))
    }
}

impl Signal {
    /// The device moved to another network, or got one again.
    pub fn available(&self) {
        self.0.send_modify(|link| {
            link.online = true;
            link.changes += 1;
        });
    }

    /// The device has no network.
    pub fn lost(&self) {
        self.0.send_if_modified(|link| {
            let was = link.online;
            link.online = false;
            link.changes += u64::from(was);
            was
        });
    }

    pub fn watch(&self) -> Watch {
        Watch(self.0.subscribe())
    }
}

static DEVICE: LazyLock<Signal> = LazyLock::new(Signal::default);

/// As [`Signal::available`], for the device.
pub fn available() {
    DEVICE.available();
}

/// As [`Signal::lost`], for the device.
pub fn lost() {
    DEVICE.lost();
}

/// One connection's view of the link: what changed since it last asked.
pub struct Watch(watch::Receiver<Link>);

pub fn watch() -> Watch {
    DEVICE.watch()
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
            let network = Signal::default();
            let mut watch = network.watch();
            assert!(watch.online());
            network.lost();
            assert!(!watch.changed().await);
            let lost_at = network.0.borrow().changes;
            network.lost();
            assert_eq!(network.0.borrow().changes, lost_at);
            network.available();
            assert!(watch.changed().await);
            watch.wait_online().await;
        });
    }
}
