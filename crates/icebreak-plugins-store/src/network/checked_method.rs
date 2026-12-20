use super::*;

/// The method to send, in uppercase, if it is one a plugin may use.
pub(super) fn checked_method(method: &str) -> Result<String, Denial> {
    let method = method.to_ascii_uppercase();
    if ALLOWED_METHODS.contains(&method.as_str()) {
        Ok(method)
    } else {
        Err(Denial::new(format!(
            "`{method}` isn't a method a plugin may use"
        )))
    }
}

/// The request's body, decoded and inside its cap.
pub(super) fn request_body(request: &HttpRequest) -> Result<Option<Arc<[u8]>>, Denial> {
    let Some(encoded) = request.body_base64.as_deref() else {
        return Ok(None);
    };
    let body =
        base64::decode(encoded).ok_or_else(|| Denial::new("the request's body isn't base64"))?;
    if body.len() as u64 > MAX_REQUEST_BODY_BYTES {
        return Err(Denial::new(format!(
            "this request's body is larger than the {MAX_REQUEST_BODY_BYTES} bytes a plugin may send"
        )));
    }
    Ok(Some(body.into()))
}

/// The plugin's headers, with the ones Icebreak owns taken out.
///
/// Nothing is added on the plugin's behalf but the `User-Agent` and the `Host`,
/// so the only `Authorization` a request can carry is the one the plugin wrote
/// itself: Icebreak's own Discord token never has a path into a plugin request.
pub(super) fn sanitized_headers(
    headers: &[(String, String)],
) -> Result<Vec<(String, String)>, Denial> {
    let mut out = Vec::with_capacity(headers.len());
    for (name, value) in headers {
        let lower = name.to_ascii_lowercase();
        if !is_header_name(&lower) {
            return Err(Denial::new(format!("`{name}` isn't a header name")));
        }
        if value.bytes().any(|byte| byte.is_ascii_control()) {
            return Err(Denial::new(format!(
                "the `{lower}` header carries a control character, so it was refused"
            )));
        }
        if WITHHELD_HEADERS.contains(&lower.as_str()) {
            continue;
        }
        out.push((lower, value.clone()));
    }
    Ok(out)
}

/// Whether every byte of `name` may appear in a header name.
pub(super) fn is_header_name(name: &str) -> bool {
    const EXTRA: &[u8] = b"!#$%&'*+-.^_`|~";
    !name.is_empty()
        && name
            .bytes()
            .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || EXTRA.contains(&byte))
}

/// The headers a request goes out with.
pub(super) fn request_headers(
    target: &Target,
    headers: &[(String, String)],
) -> Vec<(String, String)> {
    let mut out = Vec::with_capacity(headers.len() + 4);
    out.push(("host".to_owned(), target.authority()));
    out.push(("user-agent".to_owned(), USER_AGENT.to_owned()));
    // The cap counts bytes, so the bytes that arrive are the bytes that count:
    // asking for a compressed body would let a small compressed answer expand
    // past what the plugin was allowed to receive.
    out.push(("accept-encoding".to_owned(), "identity".to_owned()));
    out.extend(headers.iter().cloned());
    // Every request opens and closes its own connection, so nothing is shared
    // with Discord's traffic or with the next request.
    out.push(("connection".to_owned(), "close".to_owned()));
    out
}

/// Writes one piece of a body to the file it is streaming into.
pub(super) fn write_chunk(file: &mut std::fs::File, chunk: &[u8]) -> Result<()> {
    file.write_all(chunk)?;
    Ok(())
}

/// The scratch directory a gate writes large bodies into, under `data_dir`.
pub fn scratch_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("plugins-http")
}

/// Removes the bodies a gate before this one left in `scratch`: a run that
/// ended before its ten minutes were up, or crashed, left files nothing will
/// read again, and they would otherwise stay for as long as the data directory.
pub fn sweep_scratch(scratch: &Path) {
    let Ok(entries) = std::fs::read_dir(scratch) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path
            .extension()
            .is_some_and(|extension| extension == "body")
        {
            let _ = std::fs::remove_file(&path);
        }
    }
}
