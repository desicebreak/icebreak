use super::*;

impl Returns {
    pub(super) fn wait(
        &self,
        plugin: &str,
        provider: &str,
        state: &str,
    ) -> tokio::sync::oneshot::Receiver<Result<Kept, String>> {
        let (answer, waited) = tokio::sync::oneshot::channel();
        self.waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(
                plugin.to_owned(),
                Waiting {
                    provider: provider.to_owned(),
                    state: state.to_owned(),
                    answer,
                },
            );
        waited
    }

    pub(super) fn take(&self, plugin: &str) -> Option<Waiting> {
        self.waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .remove(plugin)
    }

    /// Whether `plugin` is waiting for a token now.
    pub fn waits(&self, plugin: &str) -> bool {
        self.waiting
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains_key(plugin)
    }

    /// A `icebreak://plugin-oauth/<plugin>?provider=…&state=…&token=…` link's
    /// query. Its `state` must be the sign-in's, so a link someone else made
    /// can't sign the plugin in to their account; one that doesn't match
    /// leaves the sign-in waiting.
    pub fn link(&self, plugin: &str, query: &str) -> Result<()> {
        let pairs = pairs(query);
        let get = |name: &str| pairs.get(name).map(String::as_str);
        let mut waiting = self.waiting.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(wait) = waiting.get(plugin) else {
            bail!("{plugin} isn't signing in to anything now");
        };
        if get("state") != Some(wait.state.as_str()) {
            bail!("the link back carried someone else's state, so it was ignored");
        }
        if get("provider").is_some_and(|provider| provider != wait.provider) {
            bail!("the link back named another service");
        }
        let kept = match get("error") {
            Some(error) => Err(format!("the sign-in was refused: {error}")),
            None => kept_from_pairs(&pairs).map_err(|error| error.to_string()),
        };
        if let Some(wait) = waiting.remove(plugin) {
            let _ = wait.answer.send(kept);
        }
        Ok(())
    }

    /// What the person pasted into the sign-in's dialog: the token, the page's
    /// JSON with a `token` in it, or the address the browser ended on.
    pub fn pasted(&self, plugin: &str, text: &str) -> Result<()> {
        let kept = token_from_paste(text)?;
        let wait = self
            .take(plugin)
            .ok_or_else(|| anyhow!("{plugin} isn't signing in to anything now"))?;
        let _ = wait.answer.send(Ok(kept));
        Ok(())
    }

    /// The person closed the sign-in's dialog.
    pub fn cancel(&self, plugin: &str) {
        if let Some(wait) = self.take(plugin) {
            let _ = wait
                .answer
                .send(Err("the sign-in was closed before it finished".to_owned()));
        }
    }
}

/// A query's pairs, decoded; the first of a name counts.
pub(super) fn pairs(query: &str) -> BTreeMap<String, String> {
    let mut pairs = BTreeMap::new();
    for pair in query.split('&').filter(|pair| !pair.is_empty()) {
        let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
        pairs.entry(decode(name)).or_insert_with(|| decode(value));
    }
    pairs
}

/// A token a service handed back, with `expires_in` seconds when it said.
pub(super) fn kept_from_pairs(pairs: &BTreeMap<String, String>) -> Result<Kept> {
    let token = pairs
        .get("token")
        .or_else(|| pairs.get("access_token"))
        .ok_or_else(|| anyhow!("that has no token in it"))?;
    let expires_in = pairs.get("expires_in").and_then(|text| text.parse().ok());
    kept_token(token, expires_in)
}

pub(super) fn kept_token(token: &str, expires_in: Option<u64>) -> Result<Kept> {
    let token = token.trim();
    if token.is_empty()
        || token.len() > TOKEN_LIMIT
        || !token.bytes().all(|byte| byte.is_ascii_graphic())
    {
        bail!("that isn't a token: one word of up to {TOKEN_LIMIT} plain characters");
    }
    Ok(Kept {
        access_token: token.to_owned(),
        token_type: "Bearer".to_owned(),
        // No end given: kept until `oauth.logout`.
        expires_at_ms: expires_in.map_or(0, |seconds| now_ms() + seconds * 1000),
        refresh_token: None,
        scopes: Vec::new(),
    })
}

/// Reads what the person pasted: the page's JSON (`token` or
/// `access_token`, ReviewDB's and Decor's answers), the address the browser
/// ended on (its query or fragment), or the token by itself.
pub fn token_from_paste(text: &str) -> Result<Kept> {
    let text = text.trim();
    if text.starts_with('{') {
        let json: serde_json::Value =
            serde_json::from_str(text).context("that looks like JSON but isn't")?;
        let token = json["token"]
            .as_str()
            .or(json["access_token"].as_str())
            .ok_or_else(|| anyhow!("the page's answer has no token in it"))?;
        return kept_token(token, json["expires_in"].as_u64());
    }
    if let Some((_, rest)) = text.split_once("://") {
        let query = rest.split_once(['?', '#']).map_or("", |(_, query)| query);
        return kept_from_pairs(&pairs(&query.replace('#', "&")));
    }
    kept_token(text, None)
}

/// Signs in through a service's own server: opens its page with the app's
/// registered `redirect`, then waits for the token to come back by a link or
/// a paste. The server holds the app's secret and trades the code itself.
pub async fn login_by_server(
    service: &OAuthDecl,
    data_dir: &Path,
    plugin: &str,
    returns: &Returns,
    open: impl FnOnce(String),
) -> Result<OAuthToken> {
    let redirect = service
        .redirect
        .as_deref()
        .ok_or_else(|| anyhow!("{} has no `redirect`", service.provider))?;
    let state = uuid::Uuid::new_v4().simple().to_string();
    let waited = returns.wait(plugin, &service.provider, &state);
    open(server_authorize_url(service, redirect, &state));
    let kept = match tokio::time::timeout(LOGIN_TIMEOUT, waited).await {
        Ok(Ok(Ok(kept))) => kept,
        Ok(Ok(Err(why))) => bail!("{why}"),
        Ok(Err(_)) => bail!("another sign-in of this plugin's took this one's place"),
        Err(_) => {
            returns.take(plugin);
            bail!("the sign-in wasn't finished within five minutes")
        }
    };
    let kept = Kept {
        scopes: service.scopes.clone(),
        ..kept
    };
    write_kept(&kept_path(data_dir, &service.provider), &kept)?;
    Ok(kept.token(&service.provider))
}

/// The page a server sign-in opens: the code flow with the app's own
/// redirect and no PKCE, since the server trades the code.
pub fn server_authorize_url(service: &OAuthDecl, redirect: &str, state: &str) -> String {
    let (authorize, _) = service.endpoints();
    let separator = if authorize.contains('?') { '&' } else { '?' };
    let mut url = format!(
        "{authorize}{separator}client_id={}&response_type=code&redirect_uri={}&state={}",
        encode(&service.client_id),
        encode(redirect),
        encode(state),
    );
    if !service.scopes.is_empty() {
        url.push_str("&scope=");
        url.push_str(&encode(&service.scopes.join(" ")));
    }
    url
}

/// The service as this plugin signs in to it: the client id the person put in
/// the setting `client_id_setting` names, when they did, over the manifest's.
pub fn resolve(mut service: OAuthDecl, settings: &serde_json::Value) -> Result<OAuthDecl> {
    if let Some(key) = &service.client_id_setting
        && let Some(own) = settings[key.as_str()]
            .as_str()
            .map(str::trim)
            .filter(|own| !own.is_empty())
    {
        if own.len() > 128
            || !own
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
        {
            bail!("the client id in the plugin's settings isn't one");
        }
        service.client_id = own.to_owned();
    }
    if service.client_id.is_empty() {
        bail!(
            "fill in your own {} app's client id in the plugin's settings first",
            service.provider
        );
    }
    Ok(service)
}

/// The access token, renewed first when it is about to stop working.
pub async fn token(service: &OAuthDecl, data_dir: &Path) -> Result<OAuthToken> {
    let path = kept_path(data_dir, &service.provider);
    let kept = read_kept(&path).ok_or_else(|| {
        anyhow!(
            "not signed in to {} yet: call oauth.login",
            service.provider
        )
    })?;
    // 0 is a token a service's server gave with no end.
    if kept.expires_at_ms == 0 || kept.expires_at_ms > now_ms() + RENEW_BEFORE_MS {
        return Ok(kept.token(&service.provider));
    }
    let refresh = kept.refresh_token.clone().ok_or_else(|| {
        anyhow!(
            "the {} sign-in ran out and can't be renewed: call oauth.login",
            service.provider
        )
    })?;
    let answer = token_request(
        service,
        &[
            ("grant_type", "refresh_token"),
            ("refresh_token", &refresh),
            ("client_id", &service.client_id),
        ],
    )
    .await?;
    let renewed = kept_from(&answer, now_ms(), Some(&kept))?;
    write_kept(&path, &renewed)?;
    Ok(renewed.token(&service.provider))
}

/// Forgets a sign-in. The service keeps its own record of the app, which the
/// person removes on its site.
pub fn logout(data_dir: &Path, provider: &str) -> bool {
    std::fs::remove_file(kept_path(data_dir, provider)).is_ok()
}
