//! Speculative downloads follow the active network. Disk space follows the
//! device, so moving to cellular never throws away files we can reuse.
use std::sync::LazyLock;
use tokio::sync::watch;

pub const PHONE: bool = cfg!(any(target_os = "android", target_os = "ios"));

pub const PICTURE_WORKERS: usize = Budget::for_device(PHONE, false).pictures;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Budget {
    pub pictures: usize,
    pub gifs: usize,
    pub nearby: usize,
}

impl Budget {
    const fn for_device(phone: bool, restricted: bool) -> Self {
        match (phone, restricted) {
            (_, true) => Self {
                pictures: 0,
                gifs: 0,
                nearby: 0,
            },
            (true, false) => Self {
                pictures: 3,
                gifs: 2,
                nearby: 4,
            },
            (false, false) => Self {
                pictures: 12,
                gifs: 8,
                nearby: 20,
            },
        }
    }
}

/// Why speculative transfers wait.
#[derive(Clone, Copy, Debug)]
struct Cost {
    /// The network is metered.
    metered: bool,
    /// Nobody can see what would be fetched: a phone with Icebreak hidden.
    hidden: bool,
}

impl Cost {
    fn limited(self) -> bool {
        self.metered || self.hidden
    }
}

// Until the first cost report, only user-visible work may start.
static COST: LazyLock<watch::Sender<Cost>> = LazyLock::new(|| {
    watch::Sender::new(Cost {
        metered: true,
        hidden: false,
    })
});

fn set(change: impl FnOnce(&mut Cost)) {
    COST.send_if_modified(|cost| {
        let was = (cost.limited(), cost.hidden);
        change(cost);
        was != (cost.limited(), cost.hidden)
    });
}

pub fn set_restricted(restricted: bool) {
    set(|cost| cost.metered = restricted);
}

pub fn set_hidden(hidden: bool) {
    set(|cost| cost.hidden = hidden);
}

pub fn current() -> Budget {
    Budget::for_device(PHONE, COST.borrow().limited())
}

/// Wait without occupying a network slot. Foreground requests never wait here.
pub async fn unmetered() -> Budget {
    if !COST.borrow().limited() {
        return Budget::for_device(PHONE, false);
    }
    let mut changes = COST.subscribe();
    let _ = changes.wait_for(|cost| !cost.limited()).await;
    Budget::for_device(PHONE, false)
}

/// Whether nobody can see what would load ahead; see [`set_hidden`].
pub fn hidden() -> bool {
    COST.borrow().hidden
}

/// Waits until Icebreak shows, whatever the network costs.
pub async fn shown() {
    let _ = COST.subscribe().wait_for(|cost| !cost.hidden).await;
}

pub(crate) fn monitor() {
    static START: std::sync::Once = std::sync::Once::new();
    START.call_once(|| {
        #[cfg(target_os = "linux")]
        tokio::spawn(linux());
        #[cfg(windows)]
        tokio::spawn(windows_cost());
        #[cfg(target_vendor = "apple")]
        {
            unsafe extern "C" {
                fn icebreak_monitor_network();
            }
            // SAFETY: installs the process-wide Network.framework callback once.
            unsafe { icebreak_monitor_network() };
        }
    });
}

#[cfg(target_vendor = "apple")]
#[unsafe(no_mangle)]
extern "C" fn icebreak_network_cost(restricted: bool) {
    set_restricted(restricted);
}

#[cfg(target_os = "linux")]
async fn linux() {
    use futures_util::StreamExt;
    use std::time::Duration;
    let mut reported = false;
    loop {
        let proxy = tokio::time::timeout(Duration::from_secs(3), async {
            let bus = zbus::Connection::system().await?;
            let proxy = zbus::Proxy::new_owned(
                bus,
                "org.freedesktop.NetworkManager",
                "/org/freedesktop/NetworkManager",
                "org.freedesktop.NetworkManager",
            )
            .await?;
            let cost = proxy.get_property::<u32>("Metered").await?;
            set_restricted(matches!(cost, 1 | 3));
            Ok::<_, zbus::Error>(proxy)
        })
        .await;
        if let Ok(Ok(proxy)) = proxy {
            reported = true;
            let mut changes = proxy.receive_property_changed::<u32>("Metered").await;
            while let Some(change) = changes.next().await {
                let Ok(cost) = change.get().await else { break };
                // NM_METERED_YES and NM_METERED_GUESS_YES.
                set_restricted(matches!(cost, 1 | 3));
            }
        }
        // Desktops without NetworkManager still have ordinary networking.
        if !reported {
            set_restricted(false);
        }
        tokio::time::sleep(Duration::from_secs(60)).await;
    }
}

#[cfg(windows)]
async fn windows_cost() {
    use windows::Networking::Connectivity::{NetworkCostType, NetworkInformation};
    loop {
        let cost = NetworkInformation::GetInternetConnectionProfile()
            .and_then(|profile| profile.GetConnectionCost());
        set_restricted(cost.map_or(true, |cost| {
            cost.NetworkCostType().ok() != Some(NetworkCostType::Unrestricted)
                || cost.Roaming().unwrap_or(true)
                || cost.OverDataLimit().unwrap_or(true)
        }));
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[tokio::test]
    async fn a_waiting_worker_resumes_on_unmetered_networks() {
        set_restricted(true);
        let mut ready = std::pin::pin!(unmetered());
        assert!(futures_util::poll!(&mut ready).is_pending());
        set_restricted(false);
        assert_eq!(ready.await.pictures, PICTURE_WORKERS);
        set_restricted(true);
    }

    #[test]
    fn metering_stops_speculative_transfers_on_both_device_classes() {
        for phone in [false, true] {
            let budget = Budget::for_device(phone, true);
            assert_eq!((budget.pictures, budget.gifs, budget.nearby), (0, 0, 0));
        }
        let phone = Budget::for_device(true, false);
        let desktop = Budget::for_device(false, false);
        assert!(phone.pictures > 0 && phone.pictures < desktop.pictures);
        assert!(phone.gifs > 0 && phone.gifs < desktop.gifs);
        assert!(phone.nearby > 0 && phone.nearby < desktop.nearby);
    }
}
