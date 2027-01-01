//! The certificates a fetch trusts on Android: the phone's own.
//!
//! The verifier `reqwest` would use asks Java, and this process has none.
//! Android keeps the authorities it trusts as PEM files as well, the updatable
//! ones in place of those of its image. One the person turned off or added in
//! the phone's settings isn't told apart here.

use std::sync::{Arc, Mutex};

use anyhow::Context;
use gix::protocol::transport::client::blocking_io::http;

/// Android 14's, then every version's.
const STORES: [&str; 2] = [
    "/apex/com.android.conscrypt/cacerts",
    "/system/etc/security/cacerts",
];

/// What a clone's connection is made with.
pub(super) fn options() -> anyhow::Result<http::Options> {
    let trusted = STORES
        .iter()
        .find_map(|store| read(store).filter(|certificates| !certificates.is_empty()))
        .context("this phone's certificates couldn't be read, so no source can be checked")?;
    let backend = http::reqwest::Options {
        configure_client: Some(Box::new(move |client| {
            Ok(client.tls_certs_only(trusted.iter().cloned()))
        })),
        configure_request: None,
    };
    Ok(http::Options {
        backend: Some(Arc::new(Mutex::new(backend))),
        ..Default::default()
    })
}

fn read(store: &str) -> Option<Vec<reqwest::Certificate>> {
    let certificates = std::fs::read_dir(store)
        .ok()?
        .flatten()
        .filter_map(|entry| std::fs::read(entry.path()).ok())
        // One it can't parse is one it doesn't trust.
        .filter_map(|pem| reqwest::Certificate::from_pem(&pem).ok())
        .collect();
    Some(certificates)
}
