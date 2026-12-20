use super::*;

impl NetworkGate {
    /// A gate with the system's resolver.
    ///
    /// `scratch` is a directory Icebreak owns, under its own data directory:
    /// bodies that don't fit in one answer are written there rather than held
    /// in memory, and the answer says which file it is.
    pub fn new(grants: Arc<Grants>, transport: Arc<dyn Transport>, scratch: PathBuf) -> Self {
        sweep_scratch(&scratch);
        NetworkGate {
            grants,
            transport,
            resolver: Arc::new(SystemResolver),
            scratch,
            declared: RwLock::new(BTreeMap::new()),
            slots: Arc::new(Slots::default()),
        }
    }

    /// Replaces the resolver, for a test that decides what a name resolves to.
    pub fn with_resolver(mut self, resolver: Arc<dyn Resolver>) -> Self {
        self.resolver = resolver;
        self
    }

    /// Records what a plugin's manifest declares, which is what every request
    /// from it is checked against.
    pub fn declare(&self, plugin: &PluginId, permissions: Permissions) {
        let mut declared = self
            .declared
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        declared.insert(plugin.clone(), permissions);
    }

    /// Forgets a plugin's declaration and its session grants, for when it is
    /// turned off.
    pub fn forget(&self, plugin: &PluginId) {
        let mut declared = self
            .declared
            .write()
            .unwrap_or_else(PoisonError::into_inner);
        declared.remove(plugin);
        drop(declared);
        self.grants.forget(plugin);
    }

    /// Forgets a plugin that was uninstalled, its stored grants with it.
    pub fn uninstalled(&self, plugin: &PluginId) {
        self.forget(plugin);
        if let Err(error) = self.grants.remove(plugin) {
            tracing::warn!(%error, %plugin, "could not forget an uninstalled plugin's grants");
        }
    }

    /// Performs one request for `plugin`, or refuses it.
    ///
    /// `response_cap` is the manifest's `http_response_bytes`, clamped to what
    /// consent may raise it to. Every hop is decided again, and the place in
    /// the concurrency limits is taken only once a hop is allowed to be sent, so
    /// a request waiting on a dialog holds nothing.
    pub async fn fetch(
        &self,
        plugin: &PluginId,
        request: HttpRequest,
        response_cap: u64,
    ) -> Result<Outcome> {
        self.fetch_reaching(plugin, request, response_cap, false)
            .await
    }

    /// A picture an image cell shows from the web: the caller has checked
    /// `images.web` and that the host is one the manifest lists, so the
    /// plugin needs no `network` of its own (a player showing album art
    /// makes no request of its own). Everything else stands, as for
    /// [`Self::fetch`]: a listed host only, HTTPS, no address that isn't
    /// public, the caps.
    pub async fn fetch_picture(
        &self,
        plugin: &PluginId,
        request: HttpRequest,
        response_cap: u64,
    ) -> Result<Outcome> {
        self.fetch_as(plugin, request, response_cap, Reach::Picture, None)
            .await
    }

    /// [`Self::fetch`], where `any_host` says the plugin holds `net.any` and
    /// the person allowed it: any public host is reachable without being
    /// listed or asked about. Everything else stands — HTTPS only, Discord's
    /// hosts refused, no address that isn't public, the caps.
    pub async fn fetch_reaching(
        &self,
        plugin: &PluginId,
        request: HttpRequest,
        response_cap: u64,
        any_host: bool,
    ) -> Result<Outcome> {
        self.fetch_with(plugin, request, response_cap, any_host, None)
            .await
    }

    /// [`Self::fetch_reaching`], with a body streamed from a file: a held
    /// upload, which the caller has already checked is this plugin's.
    pub async fn fetch_with(
        &self,
        plugin: &PluginId,
        request: HttpRequest,
        response_cap: u64,
        any_host: bool,
        file: Option<Arc<FileBody>>,
    ) -> Result<Outcome> {
        let reach = if any_host {
            Reach::AnyHost
        } else {
            Reach::Listed
        };
        self.fetch_as(plugin, request, response_cap, reach, file)
            .await
    }

    pub(super) async fn fetch_as(
        &self,
        plugin: &PluginId,
        request: HttpRequest,
        response_cap: u64,
        reach: Reach,
        file: Option<Arc<FileBody>>,
    ) -> Result<Outcome> {
        let permissions = self.declared(plugin)?;
        let cap = read_cap(response_cap);
        let mut method = checked_method(&request.method)?;
        if file.is_some() && request.body_base64.is_some() {
            return Err(
                Denial::new("a request has `body_base64` or `body_upload`, not both").into(),
            );
        }
        let mut file = file;
        let mut body = request_body(&request)?;
        let mut headers = sanitized_headers(&request.headers)?;
        let mut target = Target::parse(&request.url)?;
        let mut hops = 0;
        loop {
            // A soundboard sound is asked for as the soundboard asks: a
            // bare GET, which says nothing but which sound.
            if is_soundboard_sound(&target) {
                if body.is_some() || file.is_some() {
                    return Err(Denial::new("a soundboard sound is fetched with no body").into());
                }
                headers.retain(|(name, _)| name.eq_ignore_ascii_case("accept"));
            }
            let addresses = match self
                .check_target(plugin, &permissions, &target, reach, &method)
                .await?
            {
                Checked::Go(addresses) => addresses,
                Checked::Awaiting(host, asking) => {
                    return Ok(Outcome::AwaitingConsent { host, asking });
                }
            };
            let plan = ConnectPlan {
                method: method.clone(),
                host: target.host().to_owned(),
                port: target.port(),
                path: target.path().to_owned(),
                addresses,
                headers: request_headers(&target, &headers),
                body: body.clone(),
                file: file.clone(),
            };
            let slot = self.slots.acquire(plugin)?;
            let served = self.transport.send(plan).await?;
            if !is_redirect(served.status) {
                // A host the person allowed from a dialog can be taken back
                // while its answer is still arriving, and that stops it there.
                // One the manifest declares was agreed to at install and is
                // taken back by turning the plugin off.
                let host = target.host();
                let revocable = (!is_loopback_host(host)
                    && !permissions
                        .network
                        .iter()
                        .any(|pattern| pattern.matches(host)))
                .then(|| HostPattern::parse(host).ok())
                .flatten();
                let answer = self
                    .read_answer(&target, served, cap, plugin, revocable.as_ref())
                    .await?;
                drop(slot);
                return Ok(Outcome::Done(answer));
            }
            hops += 1;
            if hops > MAX_REDIRECTS {
                bail!("this request redirected more than {MAX_REDIRECTS} times");
            }
            let location = served
                .headers
                .iter()
                .find(|(name, _)| name.eq_ignore_ascii_case("location"))
                .map(|(_, value)| value.clone())
                .ok_or_else(|| {
                    anyhow::anyhow!("this server answered a redirect with no location")
                })?;
            // A 301, 302 or 303 on something with a body becomes a plain GET,
            // as every browser does; 307 and 308 keep the method and the body,
            // which is the whole reason they exist.
            if matches!(served.status, 301..=303) && method != "GET" && method != "HEAD" {
                "GET".clone_into(&mut method);
                body = None;
                file = None;
            }
            let next = target.resolve_location(&location)?;
            if next.host() != target.host() || next.port() != target.port() {
                // A credential is for the server the plugin named, and not for
                // whatever that server points at next: forwarding one on a
                // cross-host redirect would hand it to a stranger. Which header
                // is a credential is the plugin's business — `x-api-key` is as
                // good as `authorization` — so everything beyond describing the
                // response the plugin wants goes.
                headers.retain(|(name, _)| {
                    matches!(
                        name.to_ascii_lowercase().as_str(),
                        "accept"
                            | "accept-encoding"
                            | "accept-language"
                            | "content-type"
                            | "user-agent"
                    )
                });
            }
            target = next;
            drop(served);
            drop(slot);
        }
    }

    /// What plugin `plugin`'s manifest declared, if it is enabled.
    pub(super) fn declared(&self, plugin: &PluginId) -> Result<Permissions, Denial> {
        let declared = self.declared.read().unwrap_or_else(PoisonError::into_inner);
        declared
            .get(plugin)
            .cloned()
            .ok_or_else(|| Denial::new("this plugin isn't enabled, so it can't make requests"))
    }

    /// Whether `target` may be reached, and by which addresses.
    pub(super) async fn check_target(
        &self,
        plugin: &PluginId,
        permissions: &Permissions,
        target: &Target,
        reach: Reach,
        method: &str,
    ) -> Result<Checked, Denial> {
        let any_host = reach == Reach::AnyHost;
        let host = target.host();
        if is_soundboard_sound(target)
            && reach != Reach::Picture
            && method == "GET"
            && permissions.allows(Capability::VoiceSoundboard)
        {
            let addresses = self.resolve(host, target.port()).await?;
            if let Some((address, problem)) = addresses
                .iter()
                .find_map(|address| address_problem(*address).map(|problem| (address, problem)))
            {
                return Err(Denial::new(format!(
                    "`{host}` resolves to {address}, which {problem}, so this request was refused"
                )));
            }
            return Ok(Checked::Go(addresses));
        }
        if is_discord_host(host) {
            return Err(Denial::new(format!(
                "`{host}` is Discord's own host; a plugin reaches Discord through Icebreak's \
                 actions and `media.get`, never directly"
            )));
        }
        if is_loopback_host(host) {
            return self.check_local(permissions, target).await;
        }
        if reach == Reach::Listed {
            check(permissions, Capability::Network)?;
        }
        let declared = any_host
            || permissions
                .network
                .iter()
                .any(|pattern| pattern.matches(host));
        if !declared {
            let pattern = HostPattern::parse(host).map_err(|_| {
                Denial::new(format!("`{host}` isn't a host Icebreak can ask you about"))
            })?;
            match self.grants.ask(plugin, &pattern) {
                Ask::Allowed => {}
                Ask::Denied { reason } => return Err(Denial::new(reason)),
                // Nothing is sent while the person reads a dialog: the request
                // is answered as pending and made again afterwards.
                Ask::Asked => return Ok(Checked::Awaiting(host.to_owned(), Asking::Opened)),
                Ask::Joined => return Ok(Checked::Awaiting(host.to_owned(), Asking::Joined)),
                Ask::Busy => return Ok(Checked::Awaiting(host.to_owned(), Asking::Busy)),
            }
        }
        let addresses = self.resolve(host, target.port()).await?;
        for address in &addresses {
            if let Some(problem) = address_problem(*address) {
                return Err(Denial::new(format!(
                    "`{host}` resolves to {address}, which {problem}, so this request was refused"
                )));
            }
        }
        Ok(Checked::Go(addresses))
    }

    /// Loopback, which `network.local` reaches on one port and no other.
    pub(super) async fn check_local(
        &self,
        permissions: &Permissions,
        target: &Target,
    ) -> Result<Checked, Denial> {
        check(permissions, Capability::NetworkLocal)?;
        let Some(port) = permissions.local_port else {
            return Err(Denial::new(
                "this plugin declared `network.local` without naming a port, so there is \
                 nothing on this computer it may reach",
            ));
        };
        if target.port() != port {
            return Err(Denial::new(format!(
                "this plugin may reach the app on this computer at port {port}, and not port {}",
                target.port()
            )));
        }
        let addresses = self.resolve(target.host(), target.port()).await?;
        let mut loopback = Vec::with_capacity(addresses.len());
        for address in addresses {
            if address.is_loopback() {
                loopback.push(address);
            } else {
                return Err(Denial::new(format!(
                    "`{}` resolves to {address}, which isn't this computer",
                    target.host()
                )));
            }
        }
        Ok(Checked::Go(loopback))
    }

    /// The addresses `host` has, refusing a name that resolves to nothing.
    pub(super) async fn resolve(&self, host: &str, port: u16) -> Result<Vec<IpAddr>, Denial> {
        // An address written in the URL needs no lookup, and a lookup of it
        // would be a second chance for something to answer differently.
        if let Ok(address) = host.parse::<IpAddr>() {
            return Ok(vec![address]);
        }
        let addresses = self
            .resolver
            .resolve(host.to_owned(), port)
            .await
            .map_err(|error| Denial::new(format!("`{host}` couldn't be looked up: {error}")))?;
        if addresses.is_empty() {
            return Err(Denial::new(format!(
                "`{host}` doesn't resolve to any address"
            )));
        }
        Ok(addresses)
    }

    /// Reads a body as it arrives, inside `cap`, keeping only what an answer can
    /// carry and streaming the rest to a file.
    pub(super) async fn read_answer(
        &self,
        target: &Target,
        served: Served,
        cap: u64,
        plugin: &PluginId,
        revocable: Option<&HostPattern>,
    ) -> Result<Answer> {
        let status = served.status;
        let headers = served.headers;
        let mut body = served.body;
        let mut total: u64 = 0;
        let mut inline: Vec<u8> = Vec::new();
        let mut spilled: Option<tempfile::NamedTempFile> = None;
        while let Some(chunk) = body.next().await {
            let chunk = chunk?;
            if let Some(host) = revocable
                && self.grants.refused(plugin, host)
            {
                drop(body);
                bail!("you took {host} back from this plugin while its answer was arriving");
            }
            total = total.saturating_add(chunk.len() as u64);
            if total > cap {
                // The stream is dropped here rather than read to the end: the
                // point of the cap is to stop spending on the answer. A file the
                // body had already started into goes with it, since no answer
                // will name it.
                drop(body);
                bail!("this answer is larger than the {cap} bytes this plugin may receive");
            }
            if spilled.is_none() && total > MAX_INLINE_BODY_BYTES {
                std::fs::create_dir_all(&self.scratch)?;
                // Dropping the future on cancellation or any error cleans up
                // the partial body. Only completed responses keep their file.
                let mut file = tempfile::Builder::new()
                    .suffix(".body")
                    .tempfile_in(&self.scratch)?;
                write_chunk(file.as_file_mut(), &inline)?;
                write_chunk(file.as_file_mut(), &chunk)?;
                inline = Vec::new();
                spilled = Some(file);
            } else if let Some(file) = spilled.as_mut() {
                write_chunk(file.as_file_mut(), &chunk)?;
            } else {
                inline.extend_from_slice(&chunk);
            }
        }
        // No fsync: the file is scratch, read back once and removed, and a
        // crash loses the request it belonged to either way. Syncing it held a
        // runtime thread on the disk for every large answer.
        let body_file = spilled
            .map(|file| file.into_temp_path().keep())
            .transpose()?;
        let response = HttpResponse {
            status,
            headers,
            url: target.url(),
            bytes: total,
            body_base64: body_file
                .is_none()
                .then(|| base64::encode(inline.as_slice())),
            body_id: None,
        };
        Ok(Answer {
            response,
            body: body_file,
        })
    }
}

/// What one hop's check decided.
pub(super) enum Checked {
    /// The request may go to these addresses.
    Go(Vec<IpAddr>),
    /// Somebody has to answer for this host first, and what is on screen about
    /// it already.
    Awaiting(String, Asking),
}

/// What a request may reach: the hosts the manifest lists (with `network`),
/// any public host (`net.any`, allowed), or a listed host for a picture
/// (`images.web`, checked by the caller).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Reach {
    Listed,
    AnyHost,
    Picture,
}

/// Whether a status asks the client to fetch somewhere else.
pub(super) fn is_redirect(status: u16) -> bool {
    matches!(status, 301..=303 | 307 | 308)
}
