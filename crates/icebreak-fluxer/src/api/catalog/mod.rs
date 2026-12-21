//! Every operation Fluxer documents, typed.
//!
//! This is the inventory in `PLAN.md`'s appendix, made executable: the method,
//! the base it hangs off, the route template, what it does, the credential class
//! it needs, and how far Icebreak exposes it. 576 operations across 74 documents.
//!
//! Nothing here is invented and nothing is left out: `tests/coverage.rs` reads
//! the appendix and asserts the two sets are equal in both directions, and that
//! no other route is ever built — `Operation::request` is the only way this
//! crate makes a path, and it refuses an operation Icebreak does not expose.

use crate::auth::Credential;
use crate::error::Error;
use crate::http::{Method, Request, RequestBuilder};
use crate::instance::Endpoints;

use super::Pagination;

/// Which of an instance's discovered endpoints an operation hangs off.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Base {
    /// The API: `endpoints.api_public`, with `/v1`.
    Api,
    /// Media: `endpoints.media`.
    Media,
    /// Static assets: `endpoints.static_cdn`.
    Static,
    /// The instance's own pages: `endpoints.marketing`.
    Instance,
    /// The upload relay: `endpoints.upload_relay`.
    Relay,
}

/// How far Icebreak exposes an operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exposure {
    /// A signed-in person can reach it: the window's routes.
    Window,
    /// Another credential class's, or a server's own: typed, and refused with a
    /// reason rather than offered. Administration, bots, applications, webhooks,
    /// OAuth2 clients, federation, and the relay's write side.
    ServerOnly,
    /// Documented, and deliberately not surfaced: commerce, experiments, data
    /// export, push registration, themes, memes, unfurls, reports. Reachable
    /// only if the product decides to, which needs its own review.
    Excluded,
}

impl Exposure {
    /// Why an operation is not the window's, for the refusal to say.
    #[must_use]
    pub const fn why(self) -> Option<&'static str> {
        match self {
            Self::Window => None,
            Self::ServerOnly => Some(
                "this is an instance, bot or application operation, and Icebreak signs in as a person",
            ),
            Self::Excluded => Some(
                "Icebreak does not surface this: it is commerce, experiments, export or reporting",
            ),
        }
    }
}

/// One documented operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Operation {
    /// What it does.
    pub method: Method,
    /// Which endpoint it hangs off.
    pub base: Base,
    /// Its path on that endpoint, with `{}` where a segment carries an id.
    pub template: &'static str,
    /// What the documentation says it does.
    pub description: &'static str,
    /// The credential class it needs.
    pub credential: Credential,
    /// How far Icebreak exposes it.
    pub exposure: Exposure,
    /// How its results page, when they do.
    pub pagination: Pagination,
}

impl Operation {
    /// The operation as `METHOD base path`, which is how the appendix and the
    /// tests name it.
    #[must_use]
    pub fn key(&self) -> String {
        match self.base {
            Base::Api => format!(
                "{} {}/{}",
                self.method.as_str(),
                self.base.prefix(),
                self.template
            ),
            Base::Media | Base::Static | Base::Instance | Base::Relay => {
                format!("{} /{}", self.method.as_str(), self.template)
            }
        }
    }

    /// Whether a signed-in person can reach it.
    #[must_use]
    pub const fn is_window(&self) -> bool {
        matches!(self.exposure, Exposure::Window)
    }

    /// Whether repeating it after an ambiguous failure is safe.
    #[must_use]
    pub const fn is_idempotent(&self) -> bool {
        self.method.is_idempotent()
    }

    /// The path below the base, with `segments` filled in where the template
    /// has `{}`.
    pub fn path(&self, segments: &[&str]) -> Result<String, Error> {
        let mut filled = String::with_capacity(self.template.len() + 16);
        let mut segments = segments.iter();
        for part in self.template.split('/') {
            if !filled.is_empty() {
                filled.push('/');
            }
            if part.starts_with('{') && part.ends_with('}') {
                let segment = segments.next().ok_or_else(|| {
                    Error::validation(format!("{} needs more path segments", self.template))
                })?;
                filled.push_str(&crate::http::encode_segment(segment));
            } else {
                filled.push_str(part);
            }
        }
        if segments.next().is_some() {
            return Err(Error::validation(format!(
                "{} needs fewer path segments",
                self.template
            )));
        }
        Ok(filled)
    }

    /// The request, built against an instance's discovered endpoints.
    ///
    /// An operation Icebreak does not expose for a person is refused here rather
    /// than called, so the refusal is the only thing a caller can do with it.
    pub fn request(&self, endpoints: &Endpoints, segments: &[&str]) -> Result<Request, Error> {
        self.exposure
            .why()
            .map_or(Ok(()), |why| Err(Error::capability(why.to_owned())))?;
        self.credential.require_user()?;
        // The builder encodes each part, so a value goes in as it is: encoded
        // here as well, an emoji's escapes would be escaped again.
        let mut values = segments.iter();
        let mut parts = Vec::with_capacity(self.template.split('/').count());
        for part in self.template.split('/') {
            if part.starts_with('{') && part.ends_with('}') {
                parts.push(*values.next().ok_or_else(|| {
                    Error::validation(format!("{} needs more path segments", self.template))
                })?);
            } else {
                parts.push(part);
            }
        }
        if values.next().is_some() {
            return Err(Error::validation(format!(
                "{} needs fewer path segments",
                self.template
            )));
        }
        let builder = match self.base {
            Base::Api => RequestBuilder::new(endpoints, self.method, &parts),
            other => RequestBuilder::on(endpoints.base(other)?, self.method, &parts),
        };
        builder.build()
    }
}

impl Base {
    /// The prefix the appendix uses to name it.
    #[must_use]
    pub const fn prefix(self) -> &'static str {
        match self {
            Self::Api => "/v1",
            Self::Media | Self::Static | Self::Instance | Self::Relay => "",
        }
    }
}

/// The operation a key names, such as
/// `"POST /v1/channels/{channel_id}/messages"`.
///
/// Every enum in this module asks through here, so a path is spelled in the
/// catalog and nowhere else: a change to a route is a change to one line, and
/// `tests/coverage.rs` proves the catalog still matches the documentation.
#[must_use]
pub fn find(key: &str) -> Option<&'static Operation> {
    all().find(|operation| operation.key() == key)
}

/// One documented operation, as the appendix lists it.
pub(super) const fn op(
    method: Method,
    base: Base,
    template: &'static str,
    description: &'static str,
    credential: Credential,
    exposure: Exposure,
    pagination: Pagination,
) -> Operation {
    Operation {
        method,
        base,
        template,
        description,
        credential,
        exposure,
        pagination,
    }
}

mod admin_1;
mod admin_2;
mod admin_3;
mod assets;
mod auth;
mod channels_1;
mod channels_2;
mod guilds;
mod integrations;
mod services;
mod users_1;
mod users_2;
mod users_3;

/// The inventory in parts, each a file of its own by area.
const PARTS: &[&[Operation]] = &[
    admin_1::OPERATIONS,
    admin_2::OPERATIONS,
    admin_3::OPERATIONS,
    services::OPERATIONS,
    users_1::OPERATIONS,
    users_2::OPERATIONS,
    users_3::OPERATIONS,
    integrations::OPERATIONS,
    auth::OPERATIONS,
    channels_1::OPERATIONS,
    channels_2::OPERATIONS,
    assets::OPERATIONS,
    guilds::OPERATIONS,
];

/// Every operation the documentation has, in the documentation's order within
/// each area.
pub fn all() -> impl Iterator<Item = &'static Operation> + Clone {
    PARTS.iter().flat_map(|part| part.iter())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_inventory_is_whole_and_every_operation_says_what_it_is() {
        assert_eq!(all().count(), 576, "the appendix's operations");
        for operation in all() {
            assert!(
                !operation.description.is_empty(),
                "{} has no description",
                operation.key()
            );
            assert!(
                !operation.template.is_empty(),
                "{} has no template",
                operation.key()
            );
            assert!(
                !operation.template.starts_with('/'),
                "{} has a leading slash",
                operation.key()
            );
            // A person's route is a person's credential: an operation exposed to
            // the window never needs a bot, an application or an administrator.
            if operation.is_window() {
                assert_eq!(
                    operation.credential,
                    Credential::User,
                    "{}",
                    operation.key()
                );
            }
        }
    }

    #[test]
    fn every_operation_is_unique() {
        let mut keys: Vec<String> = all().map(Operation::key).collect();
        let before = keys.len();
        keys.sort();
        keys.dedup();
        assert_eq!(before, keys.len(), "an operation is listed twice");
    }

    #[test]
    fn the_bases_are_the_ones_the_appendix_names() {
        let count = |base: Base| all().filter(|operation| operation.base == base).count();
        // The API is the bulk; media, static assets and the relay are the rest;
        // the instance's own pages hold discovery.
        assert!(
            count(Base::Api) > 500,
            "{} API operations",
            count(Base::Api)
        );
        assert_eq!(count(Base::Relay), 1);
        assert!(count(Base::Media) >= 2);
        assert!(count(Base::Instance) >= 1);
        assert_eq!(
            count(Base::Api)
                + count(Base::Media)
                + count(Base::Static)
                + count(Base::Instance)
                + count(Base::Relay),
            576
        );
    }

    #[test]
    fn an_operation_outside_the_window_is_refused_rather_than_built() {
        let admin = all()
            .find(|operation| operation.credential == Credential::Admin)
            .expect("an administrator operation");
        assert_eq!(admin.exposure, Exposure::ServerOnly);
        let excluded = all()
            .find(|operation| operation.exposure == Exposure::Excluded)
            .expect("an excluded operation");
        assert!(excluded.exposure.why().is_some());
        // The refusal happens before any path is built, so no caller can hold a
        // request for one.
        let endpoints = crate::instance::Endpoints {
            api_public: url::Url::parse("https://fluxer.com").expect("a URL"),
            api_client: None,
            gateway: url::Url::parse("wss://fluxer.com/gateway").expect("a URL"),
            media: url::Url::parse("https://fluxer.com/media").expect("a URL"),
            upload_relay: None,
            static_cdn: url::Url::parse("https://fluxer.com/static").expect("a URL"),
            marketing: url::Url::parse("https://fluxer.com").expect("a URL"),
            admin: None,
            invite: None,
        };
        assert!(admin.request(&endpoints, &["x"]).is_err());
        assert!(excluded.request(&endpoints, &[]).is_err());
    }

    #[test]
    fn a_path_is_filled_with_encoded_segments() {
        let send = all()
            .find(|operation| operation.key() == "POST /v1/channels/{channel_id}/messages")
            .expect("sending a message");
        assert_eq!(send.path(&["2"]).unwrap(), "channels/2/messages");
        assert_eq!(send.path(&["a b"]).unwrap(), "channels/a%20b/messages");
        assert!(send.path(&[]).is_err());
        assert!(send.path(&["2", "3"]).is_err());
        assert!(send.is_idempotent().eq(&false));
    }
}
