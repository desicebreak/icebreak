//! Cookies Discord's servers set, sent back on later requests as any HTTP
//! client that keeps cookies would. Discord sets device cookies on its first
//! answer, and Cloudflare, in front of it, sets its own for rate limiting and
//! bot management. Dropping them makes every request look like a new device.
//!
//! One jar serves every Discord request in the process, as a browser's does.
//! Persistent cookies are stored in the embedded `fjall` database (`discord.db`,
//! `meta` keyspace) and load on the next start; session cookies end with the
//! process. With a test server the jar stays in memory.

use std::sync::{Arc, LazyLock, Mutex};

use cookie_store::{Cookie, CookieStore, RawCookie};
use reqwest::header::HeaderValue;
use url::Url;

use crate::db::{DiscordDb, META_COOKIES};
use icebreak_discord_proto::client;

/// The cookies, and the `fjall` database they're persisted in.
#[derive(Default)]
pub struct Jar {
    store: Mutex<CookieStore>,
    db: Mutex<Option<Arc<DiscordDb>>>,
}

static JAR: LazyLock<Arc<Jar>> = LazyLock::new(Arc::default);

/// The process's jar, for an HTTP client.
pub(crate) fn jar() -> Arc<Jar> {
    JAR.clone()
}

/// Loads cookies saved in the Discord `fjall` database, and saves them there
/// from now on. Call after [`crate::cache::keep_in`].
pub fn keep_in_cache() {
    if client::test_server().is_some() {
        return;
    }
    let Some(db) = crate::cache::db() else {
        return;
    };
    JAR.attach(db);
}

impl Jar {
    fn attach(&self, db: Arc<DiscordDb>) {
        if let Some(bytes) = db.get(&db.meta, META_COOKIES) {
            match decode_store(&bytes) {
                Ok(store) => *self.store.lock().unwrap() = store,
                Err(error) => tracing::warn!(%error, "could not read the saved Discord cookies"),
            }
        }
        *self.db.lock().unwrap() = Some(db);
    }

    fn save(&self, store: &CookieStore) {
        let Some(db) = self.db.lock().unwrap().clone() else {
            return;
        };
        if let Err(error) = write_store(&db, store) {
            tracing::warn!(%error, "could not save the Discord cookies");
        }
    }
}

fn write_store(db: &DiscordDb, store: &CookieStore) -> anyhow::Result<()> {
    let persistent: Vec<&Cookie<'static>> = store
        .iter_any()
        .filter(|cookie| cookie.is_persistent())
        .collect();
    let bytes = rmp_serde::to_vec_named(&persistent)?;
    db.put(&db.meta, META_COOKIES, &bytes)
}

fn decode_store(bytes: &[u8]) -> anyhow::Result<CookieStore> {
    let cookies: Vec<Cookie<'static>> = rmp_serde::from_slice(bytes)?;
    CookieStore::from_cookies(
        cookies.into_iter().map(Ok::<_, std::convert::Infallible>),
        false,
    )
    .map_err(|error| anyhow::anyhow!("{error}"))
}

impl reqwest::cookie::CookieStore for Jar {
    fn set_cookies(&self, headers: &mut dyn Iterator<Item = &HeaderValue>, url: &Url) {
        let cookies: Vec<RawCookie<'static>> = headers
            .filter_map(|header| header.to_str().ok())
            .filter_map(|header| RawCookie::parse(header.to_owned()).ok())
            .collect();
        if cookies.is_empty() {
            return;
        }
        let mut store = self.store.lock().unwrap();
        store.store_response_cookies(cookies.into_iter(), url);
        self.save(&store);
    }

    fn cookies(&self, url: &Url) -> Option<HeaderValue> {
        let store = self.store.lock().unwrap();
        let cookies = store
            .get_request_values(url)
            .map(|(name, value)| format!("{name}={value}"))
            .collect::<Vec<_>>()
            .join("; ");
        if cookies.is_empty() {
            return None;
        }
        HeaderValue::from_str(&cookies).ok()
    }
}

#[cfg(test)]
mod tests {
    use reqwest::cookie::CookieStore as _;

    use super::*;

    #[test]
    fn sends_back_what_the_server_set_where_it_applies() {
        let jar = Jar::default();
        let api = Url::parse("https://discord.com/api/v9/users/@me").unwrap();
        jar.set_cookies(
            &mut [
                HeaderValue::from_static(
                    "__dcfduid=device; Max-Age=31536000; Path=/; Secure; HttpOnly",
                ),
                HeaderValue::from_static("__cf_bm=bot; Path=/; Domain=discord.com; Secure"),
            ]
            .iter(),
            &api,
        );
        let sent = jar.cookies(&api).unwrap();
        let sent = sent.to_str().unwrap();
        assert!(sent.contains("__dcfduid=device"), "{sent}");
        assert!(sent.contains("__cf_bm=bot"), "{sent}");
        assert!(
            jar.cookies(&Url::parse("https://example.com/").unwrap())
                .is_none()
        );
        assert!(
            jar.cookies(&Url::parse("http://discord.com/api/v9").unwrap())
                .is_none()
        );
    }

    #[test]
    fn saves_persistent_cookies_and_loads_them_again() {
        let dir = tempfile::tempdir().unwrap();
        let db = Arc::new(DiscordDb::open(dir.path()).unwrap());
        let jar = Jar::default();
        jar.attach(db.clone());
        let api = Url::parse("https://discord.com/api/v9/users/@me").unwrap();
        jar.set_cookies(
            &mut [
                HeaderValue::from_static("__dcfduid=device; Max-Age=31536000; Path=/; Secure"),
                HeaderValue::from_static("session=gone; Path=/; Secure"),
            ]
            .iter(),
            &api,
        );
        let reloaded = Jar::default();
        reloaded.attach(db);
        let sent = reloaded.cookies(&api).unwrap();
        assert_eq!(sent.to_str().unwrap(), "__dcfduid=device");
    }
}
