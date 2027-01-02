use super::*;

pub(super) async fn read_json(mut response: Response, limit: usize) -> Result<Value> {
    let size = response.content_length().unwrap_or(0);
    if size > limit as u64 {
        bail!("Discord's JSON answer is too large");
    }
    // Parse a single chunk in place. Only assemble a buffer when a second arrives.
    let mut first = None;
    let mut bytes = Vec::new();
    let mut remaining = limit;
    while let Some(chunk) = response
        .chunk()
        .await
        .context("could not read Discord's answer")?
    {
        if chunk.len() > remaining {
            bail!("Discord's JSON answer is too large");
        }
        remaining -= chunk.len();
        if first.is_none() && bytes.is_empty() {
            first = Some(chunk);
            continue;
        }
        if let Some(head) = first.take() {
            bytes.reserve((size.min(64 * 1024) as usize).max(head.len() + chunk.len()));
            bytes.extend_from_slice(&head);
        }
        bytes.extend_from_slice(&chunk);
    }
    serde_json::from_slice(first.as_deref().unwrap_or(&bytes))
        .context("could not understand Discord's answer")
}

/// An answer's JSON body, or null.
pub(super) async fn body(response: Response) -> Value {
    read_json(response, JSON_LIMIT).await.unwrap_or_default()
}

/// A refusal with this status and body, as an error a person can act on.
pub(super) fn refusal(status: StatusCode, body: &Value) -> anyhow::Error {
    // Discord's own words go in the error's chain, for logs: `{:#}` shows them.
    // The status stays at its root, for callers to tell refusals apart.
    let detail = anyhow::Error::new(Refused(status));
    let detail = match (body["code"].as_u64(), body["message"].as_str()) {
        (Some(code), Some(message)) => detail.context(DiscordError {
            code,
            message: message.to_owned(),
        }),
        _ => detail,
    };
    // A request held back for two-factor authentication carries its ticket.
    if status == StatusCode::UNAUTHORIZED
        && body["code"] == mfa::MFA_REQUIRED
        && let Some(required) = mfa::Required::from_body(body)
    {
        return detail.context(required);
    }
    detail.context(match (status, body["code"].as_u64()) {
        (_, Some(UNKNOWN_USERNAME)) => anyhow!("Discord has nobody by that username."),
        (_, Some(REQUESTS_CLOSED)) => {
            anyhow!("They don't take friend requests from people they don't know.")
        }
        (_, Some(ALREADY_FRIENDS)) => anyhow!("You're already friends."),
        (StatusCode::NOT_FOUND, Some(UNKNOWN_MESSAGE)) => {
            anyhow!("Discord can't find that message. It may have been deleted.")
        }
        (_, Some(UNKNOWN_APPLICATION)) => anyhow!("Discord doesn't know that application."),
        (_, Some(UNKNOWN_INVITE | INVALID_INVITE)) => {
            anyhow!("This invite is invalid or has expired.")
        }
        (StatusCode::NOT_FOUND, Some(INVALID_REMOTE_AUTH_TICKET)) => {
            anyhow!("Discord rejected the QR sign-in ticket. Try again with a new code.")
        }
        (_, Some(BANNED)) => anyhow!("You're banned from this server."),
        (_, Some(TOO_MANY_SERVERS)) => {
            anyhow!("You're in as many servers as Discord allows. Leave one to join another.")
        }
        (_, Some(SERVER_FULL)) => anyhow!("This server is full."),
        (_, Some(INVITES_PAUSED)) => anyhow!("This server has paused invites."),
        (_, Some(UNKNOWN_GIFT)) => anyhow!("This gift code is invalid or has expired."),
        (_, Some(GIFT_EXHAUSTED)) => anyhow!("This gift has already been redeemed."),
        (_, Some(GIFT_OWNED)) => anyhow!("You already have what this gift grants."),
        (_, Some(GIFT_SELF)) => anyhow!("You can't redeem a gift you made."),
        (_, Some(GIFT_SUBSCRIPTION_MANAGED)) => anyhow!(
            "You subscribe to Nitro through another provider, such as an app store, so you can't redeem Nitro gifts."
        ),
        (_, Some(GIFT_SUBSCRIPTION_INCOMPATIBLE)) => {
            anyhow!("You can't redeem this gift while you're subscribed to Nitro.")
        }
        (_, Some(GIFT_INVOICE_OPEN)) => {
            anyhow!("You can't redeem this gift while your subscription has an open invoice.")
        }
        (_, Some(GIFT_FRAUD_REJECTED)) => anyhow!("Discord won't let this account use this gift."),
        (_, Some(UNKNOWN_EVENT)) => anyhow!("This event doesn't exist."),
        (_, Some(mfa::INVALID_MFA)) => anyhow!("That didn't work. Check it and try again."),
        (_, Some(mfa::MFA_REQUIRED)) => {
            anyhow!("Discord asks for two-factor authentication, which Icebreak can't do here.")
        }
        (_, Some(MISSING_PERMISSIONS)) => {
            anyhow!("You don't have permission to do that in this server.")
        }
        (StatusCode::BAD_REQUEST, Some(INVALID_FORM_BODY)) if form_errors(body).is_some() => {
            anyhow!(form_errors(body).unwrap_or_default())
        }
        // Only a 401 without a code of its own is about the login.
        (StatusCode::UNAUTHORIZED, Some(code)) if code != 0 => match body["message"].as_str() {
            Some(message) => anyhow!("Discord refused: {message}"),
            None => anyhow!("Discord answered {status}."),
        },
        _ => match status {
            StatusCode::UNAUTHORIZED => anyhow!(UNAUTHORIZED),
            StatusCode::FORBIDDEN => {
                anyhow!("Discord says you don't have permission to do that here.")
            }
            StatusCode::NOT_FOUND => anyhow!("Discord no longer has that message or channel."),
            StatusCode::PAYLOAD_TOO_LARGE => {
                anyhow!("Discord says the file is too large for your account.")
            }
            StatusCode::TOO_MANY_REQUESTS => {
                let wait = body["retry_after"].as_f64().unwrap_or(1.0).ceil();
                anyhow!("Discord asks Icebreak to slow down. Try again in {wait} s.")
            }
            StatusCode::BAD_REQUEST if body["captcha_key"].is_array() => {
                let message = "Discord asked for a captcha. Do this in the Discord app for now.";
                // The captcha, for a caller that can show it.
                return match Captcha::from_body(body) {
                    Some(captcha) => anyhow::Error::new(captcha).context(message),
                    None => anyhow!(message),
                };
            }
            _ => match body["message"].as_str() {
                Some(message) => anyhow!("Discord refused: {message}"),
                None => anyhow!("Discord answered {status}."),
            },
        },
    })
}

/// What Discord found wrong in a form it refused (code 50035), field by
/// field, as "Name: Must be between 2 and 100 in length."; none when it
/// named no field.
pub(super) fn form_errors(body: &Value) -> Option<String> {
    fn walk(value: &Value, field: &str, found: &mut Vec<String>) {
        let Some(object) = value.as_object() else {
            return;
        };
        if let Some(errors) = object.get("_errors").and_then(Value::as_array) {
            for error in errors {
                if let Some(message) = error["message"].as_str() {
                    found.push(match field {
                        "" => message.to_owned(),
                        field => format!("{field}: {message}"),
                    });
                }
            }
        }
        for (key, value) in object.iter().filter(|(key, _)| *key != "_errors") {
            // An index names the field around it: `traits.0.label` is a
            // trait's label.
            let field = if key.bytes().all(|byte| byte.is_ascii_digit()) {
                field.to_owned()
            } else {
                let mut words = key.replace('_', " ");
                if let Some(first) = words.get_mut(..1) {
                    first.make_ascii_uppercase();
                }
                words
            };
            walk(value, &field, found);
        }
    }
    let mut found = Vec::new();
    walk(&body["errors"], "", &mut found);
    (!found.is_empty()).then(|| found.join(" "))
}

/// Discord's error codes that Icebreak words itself.
pub(super) const REQUESTS_CLOSED: u64 = 80000;

pub(super) const UNKNOWN_USERNAME: u64 = 80004;

pub(super) const ALREADY_FRIENDS: u64 = 80007;

pub(super) const UNKNOWN_APPLICATION: u64 = 10002;
/// The message a request names isn't there, or Discord hasn't found it yet.
pub(crate) const UNKNOWN_MESSAGE: u64 = 10008;

pub(super) const UNKNOWN_INVITE: u64 = 10006;

pub(super) const INVALID_INVITE: u64 = 50020;

pub(super) const INVALID_REMOTE_AUTH_TICKET: u64 = 20042;

pub(super) const BANNED: u64 = 40007;

pub(super) const TOO_MANY_SERVERS: u64 = 30001;

pub(super) const SERVER_FULL: u64 = 30019;

pub(super) const UNKNOWN_GIFT: u64 = 10038;

pub(super) const GIFT_EXHAUSTED: u64 = 50050;

pub(super) const GIFT_OWNED: u64 = 50051;

pub(super) const GIFT_SELF: u64 = 50054;

pub(super) const GIFT_FRAUD_REJECTED: u64 = 50097;

pub(super) const GIFT_SUBSCRIPTION_MANAGED: u64 = 100021;

pub(super) const GIFT_SUBSCRIPTION_INCOMPATIBLE: u64 = 100023;

pub(super) const GIFT_INVOICE_OPEN: u64 = 100024;

pub(super) const INVITES_PAUSED: u64 = 40069;

pub(super) const UNKNOWN_EVENT: u64 = 10070;

pub(super) const MISSING_PERMISSIONS: u64 = 50013;

pub(super) const INVALID_FORM_BODY: u64 = 50035;

/// The X-Context-Properties header Discord's client sends: where an action
/// happened, as base64 JSON.
pub(super) fn context(place: &str) -> String {
    encoded_context(&json!({"location": place}))
}

/// The X-Context-Properties header of a whole context, for an action whose
/// context says more than where.
pub(super) fn encoded_context(context: &Value) -> String {
    use base64::Engine;
    base64::engine::general_purpose::STANDARD.encode(context.to_string())
}

/// Makes a message a reply when `options` names one, as Discord's client
/// does for its composer's sends, text or sticker: the reference without
/// a type (and without a server in a DM), and with the mention off, everyone the text mentions but not
/// the author replied to.
pub(super) fn reply_to(
    body: &mut Value,
    guild: Option<&str>,
    channel: &str,
    options: &Sending<'_>,
) {
    let Some(reply) = options.reply else {
        return;
    };
    let mut reference = json!({
        "channel_id": channel,
        "message_id": reply,
    });
    // A DM's has no server, which the client leaves out.
    if let Some(guild) = guild {
        reference["guild_id"] = guild.into();
    }
    body["message_reference"] = reference;
    if !options.ping_reply {
        body["allowed_mentions"] = json!({
            "parse": ["users", "roles", "everyone"],
            "replied_user": false,
        });
    }
}

/// A new message's body as Discord's client sends it, before attachments
/// and a reply.
pub(super) fn message_body(content: &str, nonce: &str) -> Value {
    json!({
        "mobile_network_type": "unknown",
        "content": content,
        "nonce": nonce,
        "tts": false,
        "flags": 0,
    })
}

/// Uploaded files as messages and interactions name them, indexed from zero.
pub(crate) fn attachments(uploads: &[Upload]) -> Value {
    uploads
        .iter()
        .enumerate()
        .map(|(index, upload)| {
            let mut file = json!({
                "id": index.to_string(),
                "filename": upload.filename,
                "uploaded_filename": upload.uploaded_filename,
            });
            if let Some(words) = &upload.description {
                file["description"] = words.as_str().into();
            }
            file
        })
        .collect()
}

/// A forum post as Discord's client asks for one: the thread, and its
/// first message nested in it, which carries no nonce.
pub(super) fn post_body(
    title: &str,
    archive_after: u16,
    tags: &[String],
    content: &str,
    uploads: &[Upload],
) -> Value {
    let mut message = json!({ "content": content });
    if !uploads.is_empty() {
        message["attachments"] = attachments(uploads);
    }
    json!({
        "name": title,
        "auto_archive_duration": archive_after,
        "applied_tags": tags,
        "message": message,
    })
}

/// A `multipart/form-data` body of text `fields` and a file, given by its
/// name, type and bytes, with its content type.
pub(super) fn form(fields: &[(&str, &str)], file: (&str, &str, &[u8])) -> (String, Vec<u8>) {
    let boundary = format!("icebreak{:016x}", rand::random::<u64>());
    let mut body = Vec::with_capacity(file.2.len() + 512);
    for (name, value) in fields {
        body.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{name}\"\r\n\r\n{value}\r\n"
            )
            .as_bytes(),
        );
    }
    let (filename, mime, data) = file;
    let filename = filename.replace(['"', '\r', '\n'], "_");
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{filename}\"\r\nContent-Type: {mime}\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(data);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (format!("multipart/form-data; boundary={boundary}"), body)
}

pub(super) fn with_json(request: RequestBuilder, body: &Value) -> RequestBuilder {
    request
        .header(header::CONTENT_TYPE, "application/json")
        .body(body.to_string())
}

/// Percent-encodes a path segment.
/// The most of a banned member's messages a ban deletes: a week.
pub const MAX_BAN_DELETE: u32 = 7 * 24 * 3600;

/// Discord keeps up to 512 characters of an audit log's reason.
pub(super) const MAX_REASON: usize = 512;

/// Gives a moderation request the reason the audit log shows, URL-encoded as
/// Discord reads it; none when it's empty.
pub(super) fn audit_reason(request: RequestBuilder, reason: &str) -> RequestBuilder {
    let reason = reason.trim();
    if reason.is_empty() {
        return request;
    }
    let end = reason
        .char_indices()
        .nth(MAX_REASON)
        .map_or(reason.len(), |(end, _)| end);
    request.header("X-Audit-Log-Reason", encode(&reason[..end]))
}

pub(super) fn encode(segment: &str) -> String {
    let mut encoded = String::with_capacity(segment.len() * 3);
    for byte in segment.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            encoded.push(byte as char);
        } else {
            let _ = write!(encoded, "%{byte:02X}");
        }
    }
    encoded
}

/// Refuses a file from anywhere but Discord's CDN and media proxy, the GIF
/// providers and games' pictures, a server's widget image, or the test
/// server.
pub(super) fn allowed(url: &str) -> Result<()> {
    let test_file = client::test_server()
        .and_then(|server| url.strip_prefix(server))
        .is_some_and(|path| path.starts_with('/'));
    if !discord_file(url)
        && !test_file
        && !icebreak_discord_proto::gifs::provider_media(url)
        && !icebreak_discord_proto::activity::outside_picture(url)
        && !icebreak_discord_proto::server_settings::is_widget_image(url)
    {
        bail!("not a Discord file");
    }
    Ok(())
}

/// Whether `url` is on Discord's CDN or its media proxy, which serves
/// embeds' pictures from `images-ext-1.discordapp.net` and the like.
pub(super) fn discord_file(url: &str) -> bool {
    let Some(host) = url
        .strip_prefix("https://")
        .and_then(|rest| rest.split_once('/'))
        .map(|(host, _)| host)
    else {
        return false;
    };
    let proxy = host
        .strip_prefix("images-ext-")
        .and_then(|host| host.strip_suffix(".discordapp.net"))
        .is_some_and(|number| !number.is_empty() && number.bytes().all(|b| b.is_ascii_digit()));
    proxy || host == "cdn.discordapp.com" || host == "media.discordapp.net"
}

/// The query of a search of a channel's threads, in the order Discord's
/// client puts it: the forum's tags joined by commas in one `tag`, and its
/// tag setting always, as the client sends them. Archived ones always come
/// by their latest message; the client sorts them by creation itself.
pub(super) fn search_threads_path(
    channel: &str,
    name: Option<&str>,
    tags: &[String],
    match_all: bool,
    offset: u32,
) -> String {
    let tag = match tags {
        [] => String::new(),
        tags => format!("&tag={}", encode(&tags.join(","))),
    };
    let setting = if match_all { "match_all" } else { "match_some" };
    match name {
        Some(name) => format!(
            "/channels/{channel}/threads/search?name={}{tag}&tag_setting={setting}",
            encode(name)
        ),
        None => format!(
            "/channels/{channel}/threads/search?archived=true&sort_by=last_message_time\
             &sort_order=desc&limit={THREAD_PAGE}{tag}&tag_setting={setting}&offset={offset}"
        ),
    }
}
