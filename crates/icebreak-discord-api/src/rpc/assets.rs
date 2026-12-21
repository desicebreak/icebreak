use super::*;

pub(super) async fn load_images(
    api: &Api,
    client: &str,
    base: Arc<Value>,
    pictures: Value,
    named: bool,
    addresses: Vec<String>,
) -> LoadedImages {
    let application = async {
        if !named {
            return Ok(None);
        }
        let response = tokio::time::timeout(WAIT, api.rpc_assets(client)).await??;
        asset_lookup(&response).map(Some)
    };
    let external = async {
        if addresses.is_empty() {
            return Ok(None);
        }
        let addresses: Vec<_> = addresses.iter().map(String::as_str).collect();
        let response =
            tokio::time::timeout(WAIT, api.rpc_external_assets(client, &addresses)).await??;
        external_lookup(&response).map(Some)
    };
    let (application, external) = tokio::join!(application, external);
    let log_failure = |result: Result<Option<Assets>>| {
        result
            .inspect_err(|error| tracing::debug!(%error, "Discord RPC images unavailable"))
            .ok()
            .flatten()
    };
    LoadedImages {
        base,
        pictures,
        named: log_failure(application),
        external: log_failure(external),
    }
}

pub(super) fn snowflake(value: &str) -> bool {
    !value.is_empty()
        && value.len() <= 20
        && value.bytes().all(|b| b.is_ascii_digit())
        && value.parse::<u64>().is_ok_and(|id| id > 0)
}

pub(super) type Assets = HashMap<String, String>;

/// Evict older covers without evicting a cached image this very activity
/// still uses, such as the artist badge beside a new album cover.
pub(super) fn remember_images(images: &mut Assets, new: Assets, pictures: &Value) {
    if images.len() + new.len() > KEPT_IMAGES {
        images.retain(|url, _| {
            ["large_image", "small_image"]
                .iter()
                .any(|key| pictures[key].as_str() == Some(url))
        });
    }
    images.extend(new);
}

pub(super) fn web_address(text: &str, longest: usize) -> bool {
    text.len() <= longest && (text.starts_with("https://") || text.starts_with("http://"))
}

/// The media proxy's names for image addresses, as `mp:` asset keys.
pub(super) fn external_lookup(response: &Value) -> Result<Assets> {
    Ok(response
        .as_array()
        .context("invalid external assets")?
        .iter()
        .filter_map(|asset| {
            Some((
                asset["url"].as_str()?.to_owned(),
                format!("mp:{}", asset["external_asset_path"].as_str()?),
            ))
        })
        .collect())
}

pub(super) fn asset_lookup(response: &Value) -> Result<Assets> {
    Ok(response
        .as_array()
        .context("invalid application assets")?
        .iter()
        .filter_map(|asset| {
            Some((
                asset["name"].as_str()?.to_owned(),
                asset["id"].as_str()?.to_owned(),
            ))
        })
        .collect())
}

pub(super) fn normalize_images(
    images: &Value,
    assets: Option<&Assets>,
    addresses: &Assets,
) -> Result<Option<Value>> {
    ensure!(images.is_object(), "invalid assets");
    let mut converted = serde_json::Map::new();
    for (image_key, text_key) in [("large_image", "large_text"), ("small_image", "small_text")] {
        if let Some(value) = images.get(image_key).filter(|v| !v.is_null()) {
            let text = value.as_str().context("asset must be text")?;
            let resolved = if web_address(text, usize::MAX) {
                addresses.get(text).map(String::as_str)
            } else if !text.is_empty() {
                assets
                    .and_then(|lookup| lookup.get(text))
                    .map(String::as_str)
                    .or_else(|| snowflake(text).then_some(text))
            } else {
                None
            };
            if let Some(resolved) = resolved {
                converted.insert(image_key.into(), json!(resolved));
            }
        }
        // As Discord's client does, an unresolved image keeps its hover text.
        if let Some(hover) = images.get(text_key).filter(|v| !v.is_null()) {
            let hover = hover.as_str().context("asset must be text")?;
            converted.insert(text_key.into(), json!(hover));
        }
    }
    Ok((!converted.is_empty()).then_some(Value::Object(converted)))
}

/// RPC uses seconds for timestamps and asset names; the Gateway needs
/// milliseconds and asset ids. Select fields so callers cannot inject a
/// custom status, another application id, or internal gateway metadata.
pub(super) fn normalize(
    input: &Value,
    client: &str,
    registered_name: &str,
    assets: Option<&Assets>,
    addresses: &Assets,
) -> Result<Value> {
    ensure!(input.is_object(), "activity must be an object");
    let kind = match input.get("type") {
        None => 0,
        Some(value) => value.as_u64().context("invalid activity type")?,
    };
    ensure!(matches!(kind, 0 | 2 | 3 | 5), "unsupported activity type");
    // As Discord's client does: the game's own name, else the registered
    // one; a name that isn't 1 to 128 characters is refused.
    let name = match input.get("name").filter(|v| !v.is_null()) {
        None => registered_name,
        Some(value) => value
            .as_str()
            .filter(|name| !name.is_empty() && name.chars().count() <= 128)
            .context("invalid name")?,
    };
    let mut output = json!({"name":name,"type":kind,"application_id":client});
    for key in [
        "state",
        "details",
        "state_url",
        "details_url",
        "party",
        "secrets",
        "instance",
        "status_display_type",
    ] {
        if let Some(value) = input.get(key).filter(|v| !v.is_null()) {
            output[key] = value.clone();
        }
    }
    for key in ["state", "details"] {
        if let Some(value) = output.get(key) {
            ensure!(
                value.as_str().is_some_and(|s| s.chars().count() <= 128),
                "invalid {key}"
            );
        }
    }
    for key in ["state_url", "details_url"] {
        if let Some(value) = output.get(key) {
            ensure!(
                value
                    .as_str()
                    .is_some_and(|s| s.len() <= 256
                        && (s.starts_with("https://") || s.starts_with("http://"))),
                "invalid {key}"
            );
        }
    }
    if let Some(value) = output.get("instance") {
        ensure!(value.is_boolean(), "instance must be a boolean");
    }
    if let Some(value) = output.get("status_display_type") {
        ensure!(
            value.as_u64().is_some_and(|n| n <= 2),
            "invalid status_display_type"
        );
    }
    if let Some(party) = output.get("party") {
        ensure!(party.is_object(), "party must be an object");
        if let Some(id) = party.get("id") {
            ensure!(
                id.as_str().is_some_and(|s| s.chars().count() <= 128),
                "invalid party id"
            );
        }
        if let Some(size) = party.get("size") {
            ensure!(
                size.as_array().is_some_and(|s| s.len() == 2
                    && s[0]
                        .as_u64()
                        .zip(s[1].as_u64())
                        .is_some_and(|(current, max)| max > 0 && current <= max)),
                "invalid party size"
            );
        }
    }
    if let Some(secrets) = output.get("secrets") {
        ensure!(secrets.is_object(), "secrets must be an object");
        for key in ["join", "spectate", "match"] {
            if let Some(value) = secrets.get(key) {
                ensure!(
                    value.as_str().is_some_and(|s| s.chars().count() <= 128),
                    "invalid {key} secret"
                );
            }
        }
    }
    if let Some(timestamps) = input.get("timestamps").filter(|v| !v.is_null()) {
        ensure!(timestamps.is_object(), "invalid timestamps");
        let mut converted = json!({});
        for key in ["start", "end"] {
            if let Some(value) = timestamps.get(key) {
                let seconds = value
                    .as_u64()
                    .context("timestamp must be a positive integer")?;
                // Some modern SDKs already send milliseconds.
                converted[key] = json!(if seconds < 1_000_000_000_000 {
                    seconds.checked_mul(1000).context("timestamp overflow")?
                } else {
                    seconds
                });
            }
        }
        output["timestamps"] = converted;
    }
    if let Some(images) = input.get("assets").filter(|value| !value.is_null())
        && let Some(resolved) = normalize_images(images, assets, addresses)?
    {
        output["assets"] = resolved;
    }
    if let Some(buttons) = input.get("buttons").filter(|v| !v.is_null()) {
        let buttons = buttons.as_array().context("buttons must be an array")?;
        ensure!(buttons.len() <= 2, "at most two buttons");
        let mut labels = Vec::new();
        let mut urls = Vec::new();
        for button in buttons {
            let label = button["label"].as_str().context("button needs a label")?;
            let url = button["url"].as_str().context("button needs a URL")?;
            ensure!(
                !label.is_empty() && label.chars().count() <= 32,
                "invalid button label"
            );
            ensure!(
                url.len() <= 512 && (url.starts_with("https://") || url.starts_with("http://")),
                "invalid button URL"
            );
            labels.push(label);
            urls.push(url);
        }
        output["buttons"] = json!(labels);
        output["metadata"] = json!({"button_urls":urls});
    }
    // Leave room for a custom status and the rest of the Gateway envelope.
    ensure!(
        serde_json::to_vec(&output)?.len() <= 3072,
        "activity is too large"
    );
    Ok(output)
}
