//! The endpoints an instance's discovery document names, checked and joined.

use serde::{Deserialize, Serialize};
use url::Url;

use super::Origin;
use crate::error::Error;

/// An instance's endpoints, as the document gave them and after validation.
///
/// There is no `Default`: an endpoint set is what discovery read, and a
/// placeholder would be a URL nothing published.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Endpoints {
    /// The third-party user-session API Icebreak uses.
    pub api_public: Url,
    /// The official apps' API. Kept, validated, and not used by Icebreak.
    pub api_client: Option<Url>,
    /// The Gateway's WebSocket address, with its query preserved.
    pub gateway: Url,
    /// Where media is fetched from.
    pub media: Url,
    /// The upload relay, when the instance has one.
    pub upload_relay: Option<Url>,
    /// Static assets: badges, unicode emoji, themes.
    pub static_cdn: Url,
    /// The instance's own web pages.
    pub marketing: Url,
    /// The instance's administration API.
    pub admin: Option<Url>,
    /// The instance's invite pages.
    pub invite: Option<Url>,
}

/// The endpoints as the discovery document spells them, and as they are stored.
#[derive(Clone, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
pub struct RawEndpoints {
    /// The third-party user-session API.
    pub api_public: Option<String>,
    /// The official apps' API.
    pub api_client: Option<String>,
    /// The official desktop's transport, which Icebreak ignores.
    pub api_transport: Option<String>,
    /// The Gateway.
    pub gateway: Option<String>,
    /// Media.
    pub media: Option<String>,
    /// The upload relay.
    pub upload_relay: Option<String>,
    /// Static assets.
    pub static_cdn: Option<String>,
    /// The instance's web pages.
    pub marketing: Option<String>,
    /// Administration.
    pub admin: Option<String>,
    /// Invite pages.
    pub invite: Option<String>,
}

impl RawEndpoints {
    /// Validates every endpoint the document gave: absolute, the scheme it has
    /// to be, and no credentials in it.
    ///
    /// `api_transport` is the official desktop's transport and is dropped
    /// without being validated: Icebreak never uses it.
    pub fn validate(&self, origin: &Origin) -> Result<Endpoints, Error> {
        // Only an instance that is itself reached over http, which the address
        // policy had to allow, may publish http and ws endpoints.
        let local = origin.as_url().scheme() == "http";
        Ok(Endpoints {
            api_public: endpoint(
                self.api_public.as_deref(),
                "endpoints.api_public",
                Scheme::Https,
                local,
            )?
            .ok_or_else(|| Error::api("the discovery document names no endpoints.api_public"))?,
            api_client: endpoint(
                self.api_client.as_deref(),
                "endpoints.api_client",
                Scheme::Https,
                local,
            )?,
            gateway: endpoint(
                self.gateway.as_deref(),
                "endpoints.gateway",
                Scheme::Wss,
                local,
            )?
            .ok_or_else(|| Error::api("the discovery document names no endpoints.gateway"))?,
            media: endpoint(
                self.media.as_deref(),
                "endpoints.media",
                Scheme::Https,
                local,
            )?
            .ok_or_else(|| Error::api("the discovery document names no endpoints.media"))?,
            upload_relay: endpoint(
                self.upload_relay.as_deref(),
                "endpoints.upload_relay",
                Scheme::Https,
                local,
            )?,
            static_cdn: endpoint(
                self.static_cdn.as_deref(),
                "endpoints.static_cdn",
                Scheme::Https,
                local,
            )?
            .ok_or_else(|| Error::api("the discovery document names no endpoints.static_cdn"))?,
            marketing: endpoint(
                self.marketing.as_deref(),
                "endpoints.marketing",
                Scheme::Https,
                local,
            )?
            .ok_or_else(|| Error::api("the discovery document names no endpoints.marketing"))?,
            admin: endpoint(
                self.admin.as_deref(),
                "endpoints.admin",
                Scheme::Https,
                local,
            )?,
            invite: endpoint(
                self.invite.as_deref(),
                "endpoints.invite",
                Scheme::Https,
                local,
            )?,
        })
    }
}

/// The scheme an endpoint has to have.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Scheme {
    /// An `https` URL, or `http` for an instance the policy allows locally.
    Https,
    /// A `wss` URL, or `ws` under the same allowance.
    Wss,
}

/// Reads one endpoint, keeping its string exactly as the document gave it,
/// trailing slash and any version prefix included.
fn endpoint(
    text: Option<&str>,
    field: &str,
    scheme: Scheme,
    local: bool,
) -> Result<Option<Url>, Error> {
    let Some(text) = text.map(str::trim).filter(|text| !text.is_empty()) else {
        return Ok(None);
    };
    let url = Url::parse(text).map_err(|_| Error::api(format!("{field} is not a URL")))?;
    let (secure, insecure) = match scheme {
        Scheme::Https => ("https", "http"),
        Scheme::Wss => ("wss", "ws"),
    };
    let allowed = if local {
        url.scheme() == secure || url.scheme() == insecure
    } else {
        url.scheme() == secure
    };
    if !allowed {
        return Err(Error::api(format!("{field} is not {secure}")));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(Error::api(format!("{field} has credentials in it")));
    }
    Ok(Some(url))
}

impl Endpoints {
    /// The absolute URL of a `/v1` API path, appending the version unless the
    /// base already ends with it.
    ///
    /// `path` is a route template with its segments already encoded, so
    /// `channels/123/messages` becomes `<api_public>/v1/channels/123/messages`
    /// whether the instance published `https://x/v1` or `https://x`.
    pub fn api_url(&self, path: &str) -> Result<Url, Error> {
        let base = self.api_public.as_str().trim_end_matches('/');
        let base = base.strip_suffix("/v1").unwrap_or(base);
        let path = path.trim_start_matches('/');
        Url::parse(&format!("{base}/v1/{path}"))
            .map_err(|err| Error::validation(format!("not an API path: {err}")))
    }

    /// The absolute URL of `path` on the media endpoint.
    pub fn media_url(&self, path: &str) -> Result<Url, Error> {
        join(&self.media, path)
    }

    /// The absolute URL of `path` on the static assets endpoint.
    pub fn static_url(&self, path: &str) -> Result<Url, Error> {
        join(&self.static_cdn, path)
    }

    /// The base URL an operation hangs off.
    pub fn base(&self, base: crate::api::Base) -> Result<Url, Error> {
        Ok(match base {
            crate::api::Base::Api => self.api_url("")?,
            crate::api::Base::Media => self.media.clone(),
            crate::api::Base::Static => self.static_cdn.clone(),
            crate::api::Base::Instance => self.marketing.clone(),
            crate::api::Base::Relay => self
                .upload_relay
                .clone()
                .ok_or_else(|| Error::unsupported("this instance publishes no upload relay"))?,
        })
    }
}

fn join(base: &Url, path: &str) -> Result<Url, Error> {
    let base = base.as_str().trim_end_matches('/');
    Url::parse(&format!("{base}/{}", path.trim_start_matches('/')))
        .map_err(|err| Error::validation(format!("not a media path: {err}")))
}
