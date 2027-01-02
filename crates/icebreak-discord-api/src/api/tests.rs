#[tokio::test]
async fn bounds_json_with_and_without_content_length() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let client = reqwest::Client::builder()
        .no_proxy()
        .timeout(std::time::Duration::from_secs(2))
        .build()
        .unwrap();
    for body in [
        "Content-Length: 5\r\n\r\n12345",
        "Transfer-Encoding: chunked\r\n\r\n2\r\n12\r\n3\r\n345\r\n0\r\n\r\n",
    ] {
        for limit in [4, 5] {
            let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let addr = listener.local_addr().unwrap();
            let server = tokio::spawn(async move {
                let (mut stream, _) = listener.accept().await.unwrap();
                let _ = stream.read(&mut [0; 1024]).await.unwrap();
                stream
                    .write_all(format!("HTTP/1.1 200 OK\r\n{body}").as_bytes())
                    .await
                    .unwrap();
            });
            let response = client.get(format!("http://{addr}")).send().await.unwrap();
            let result = super::read_json(response, limit).await;
            if limit == 5 {
                assert_eq!(result.unwrap(), 12345);
            } else {
                assert!(result.unwrap_err().to_string().contains("too large"));
            }
            server.await.unwrap();
        }
    }
}

#[test]
fn a_poll_goes_as_discords_client_sends_it() {
    use super::{NewAnswer, NewPoll};
    let answer = |text: &str, emoji: Option<&str>| NewAnswer {
        text: text.into(),
        emoji: emoji.map(Into::into),
    };
    let poll = NewPoll {
        question: "Lunch?".into(),
        answers: vec![
            answer("Pizza", Some("🍕")),
            answer("Soup", Some("talk:77")),
            answer("Salad", None),
        ],
        hours: 24,
        multiselect: true,
    };
    assert_eq!(
        poll.body(),
        serde_json::json!({
            "question": {"text": "Lunch?"},
            "answers": [
                {"poll_media": {"text": "Pizza", "emoji": {"name": "🍕"}}},
                {"poll_media": {"text": "Soup", "emoji": {"id": "77", "name": ""}}},
                {"poll_media": {"text": "Salad"}},
            ],
            "allow_multiselect": true,
            "duration": 24,
            "layout_type": 1,
        })
    );
}

#[test]
fn a_forum_post_nests_its_first_message() {
    let upload = super::Upload {
        filename: "crash.png".into(),
        uploaded_filename: "uploads/1/crash.png".into(),
        description: Some("A stack trace".into()),
    };
    assert_eq!(
        super::post_body("Crash", 4320, &["7".into()], "It closes.", &[upload]),
        serde_json::json!({
            "name": "Crash",
            "auto_archive_duration": 4320,
            "applied_tags": ["7"],
            "message": {
                "content": "It closes.",
                "attachments": [
                    { "id": "0", "filename": "crash.png", "uploaded_filename": "uploads/1/crash.png", "description": "A stack trace" },
                ],
            },
        })
    );
}

#[test]
fn downloads_that_may_work_later() {
    use super::{Refused, StatusCode, may_work_later};
    let refused = |status| anyhow::Error::from(Refused(status));
    assert!(may_work_later(&refused(StatusCode::SERVICE_UNAVAILABLE)));
    assert!(may_work_later(&refused(StatusCode::TOO_MANY_REQUESTS)));
    assert!(!may_work_later(&refused(StatusCode::NOT_FOUND)));
    assert!(!may_work_later(&refused(StatusCode::FORBIDDEN)));
    assert!(!may_work_later(&anyhow::anyhow!("the file is too large")));
}

#[test]
fn upload_limits_follow_nitro_and_boosts() {
    use super::{MIB, upload_limit};
    assert_eq!(upload_limit(0, None), 20 * MIB, "without Nitro");
    assert_eq!(upload_limit(3, None), 50 * MIB, "Nitro Basic");
    assert_eq!(upload_limit(2, None), 500 * MIB, "Nitro");
    assert_eq!(upload_limit(0, Some(1)), 20 * MIB, "level 1 adds nothing");
    assert_eq!(upload_limit(0, Some(2)), 50 * MIB);
    assert_eq!(upload_limit(0, Some(3)), 100 * MIB);
    assert_eq!(upload_limit(2, Some(3)), 500 * MIB, "the larger wins");
}

#[test]
fn message_limits_follow_nitro() {
    use super::message_limit;
    assert_eq!(message_limit(0), 2000, "without Nitro");
    assert_eq!(message_limit(3), 2000, "Nitro Basic has no longer messages");
    assert_eq!(message_limit(1), 2000, "nor has Nitro Classic");
    assert_eq!(message_limit(2), 4000, "Nitro");
}

#[test]
fn says_where_actions_happen_as_discords_client_does() {
    // The values Discord's client sends, as discord.py-self records them.
    assert_eq!(
        super::context("User Profile"),
        "eyJsb2NhdGlvbiI6IlVzZXIgUHJvZmlsZSJ9"
    );
    assert_eq!(
        super::context("Friends"),
        "eyJsb2NhdGlvbiI6IkZyaWVuZHMifQ=="
    );
}

#[test]
fn encodes_emoji_for_paths() {
    assert_eq!(super::encode("👍"), "%F0%9F%91%8D");
    assert_eq!(super::encode("pog:5"), "pog%3A5");
}

#[tokio::test]
async fn a_download_discord_stops_sending_gives_up() {
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    // The first answer stops partway through the file; the second never
    // comes. Both keep their connections open.
    tokio::spawn(async move {
        let mut held = vec![];
        for answer in [
            &b"HTTP/1.1 200 OK\r\ncontent-length: 8\r\n\r\nhalf"[..],
            b"",
        ] {
            let (mut socket, _) = listener.accept().await.unwrap();
            let _ = socket.read(&mut [0; 1024]).await;
            socket.write_all(answer).await.unwrap();
            held.push(socket);
        }
        std::future::pending::<()>().await;
    });
    let mut api = super::Api::anonymous().unwrap();
    api.stall = std::time::Duration::from_millis(200);
    let url = format!("http://{address}/a.png");
    for _ in 0..2 {
        let error = api.read_file(&url, 1 << 10).await.unwrap_err();
        assert!(error.is::<super::Stalled>(), "{error:#}");
        assert!(super::may_work_later(&error));
    }
}

/// What reaches the server when a tag is chosen and when it's taken off.
#[tokio::test]
async fn a_server_tag_goes_to_its_own_endpoint() {
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
    };
    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let address = listener.local_addr().unwrap();
    let requests = tokio::spawn(async move {
        let mut requests = vec![];
        for _ in 0..2 {
            let (mut socket, _) = listener.accept().await.unwrap();
            let mut read = vec![];
            let (head, body) = loop {
                let mut chunk = [0; 4096];
                let got = socket.read(&mut chunk).await.unwrap();
                read.extend_from_slice(&chunk[..got]);
                let text = String::from_utf8_lossy(&read).into_owned();
                let Some((head, body)) = text.split_once("\r\n\r\n") else {
                    continue;
                };
                let length = head
                    .lines()
                    .find_map(|line| {
                        line.to_lowercase()
                            .strip_prefix("content-length: ")?
                            .parse::<usize>()
                            .ok()
                    })
                    .unwrap_or_default();
                if body.len() >= length {
                    break (head.to_owned(), body.to_owned());
                }
            };
            socket
                .write_all(b"HTTP/1.1 204 No Content\r\nconnection: close\r\n\r\n")
                .await
                .unwrap();
            let line = head.lines().next().unwrap().to_owned();
            let body: serde_json::Value = serde_json::from_str(&body).unwrap();
            requests.push((line, body));
        }
        requests
    });
    let mut api = super::Api::anonymous().unwrap();
    api.base = format!("http://{address}/api/v9");
    api.set_server_tag(Some("9")).await.unwrap();
    api.set_server_tag(None).await.unwrap();
    let line = "PUT /api/v9/users/@me/clan HTTP/1.1".to_owned();
    assert_eq!(
        requests.await.unwrap(),
        [
            (
                line.clone(),
                serde_json::json!({"identity_guild_id": "9", "identity_enabled": true})
            ),
            (
                line,
                serde_json::json!({"identity_guild_id": null, "identity_enabled": false})
            ),
        ]
    );
}

#[test]
fn downloads_only_from_discord() {
    assert!(super::discord_file(
        "https://cdn.discordapp.com/attachments/1/2/a.png"
    ));
    assert!(super::discord_file(
        "https://images-ext-2.discordapp.net/external/x/https/example.com/a.png"
    ));
    assert!(!super::discord_file(
        "https://images-ext-.discordapp.net/a.png"
    ));
    assert!(!super::discord_file("https://example.com/a.png"));
    assert!(!super::discord_file(
        "https://cdn.discordapp.com.example.com/a.png"
    ));
}

#[test]
fn refusals_carry_discords_code_and_say_what_went_wrong() {
    use super::{StatusCode, code, mfa, refusal};
    use serde_json::json;
    let form = json!({"code": 50035, "message": "Invalid Form Body", "errors": {
        "name": {"_errors": [{"code": "BASE_TYPE_BAD_LENGTH", "message": "Must be between 2 and 100 in length."}]},
        "traits": {"0": {"label": {"_errors": [{"message": "Too long."}]}}},
    }});
    let error = refusal(StatusCode::BAD_REQUEST, &form);
    assert_eq!(code(&error), Some(50035));
    assert_eq!(
        error.to_string(),
        "Name: Must be between 2 and 100 in length. Label: Too long."
    );

    let denied = json!({"code": 50013, "message": "Missing Permissions"});
    let error = refusal(StatusCode::FORBIDDEN, &denied);
    assert_eq!(
        error.to_string(),
        "You don't have permission to do that in this server."
    );

    let held = json!({"code": 60003, "message": "Two factor is required for this operation",
        "mfa": {"ticket": "t", "methods": [{"type": "totp"}]}});
    let error = refusal(StatusCode::UNAUTHORIZED, &held);
    let required = error.downcast_ref::<mfa::Required>().unwrap();
    assert_eq!(required.methods, [mfa::Method::Totp]);
    assert_eq!(code(&error), Some(60003));

    // Only a 401 without a code is about the login.
    let other = json!({"code": 50001, "message": "Missing Access"});
    assert_eq!(
        refusal(StatusCode::UNAUTHORIZED, &other).to_string(),
        "Discord refused: Missing Access"
    );
    let login = json!({"code": 0, "message": "401: Unauthorized"});
    assert_eq!(
        refusal(StatusCode::UNAUTHORIZED, &login).to_string(),
        super::UNAUTHORIZED
    );
}

#[test]
fn a_429_is_a_rate_limit_and_other_refusals_are_not() {
    use super::{Refused, StatusCode};
    assert!(Refused(StatusCode::TOO_MANY_REQUESTS).rate_limited());
    assert!(!Refused(StatusCode::NOT_FOUND).rate_limited());
    assert!(!Refused(StatusCode::FORBIDDEN).rate_limited());
    assert!(Refused(StatusCode::NOT_FOUND).gone());
    assert!(!Refused(StatusCode::TOO_MANY_REQUESTS).gone());
}

#[test]
fn thread_search_path_asks_as_discords_client_does() {
    assert_eq!(
        super::search_threads_path("15", None, &[], false, 0),
        "/channels/15/threads/search?archived=true&sort_by=last_message_time&sort_order=desc&limit=25&tag_setting=match_some&offset=0"
    );
    assert_eq!(
        super::search_threads_path("15", None, &["7".into(), "8".into()], true, 25),
        "/channels/15/threads/search?archived=true&sort_by=last_message_time&sort_order=desc&limit=25&tag=7%2C8&tag_setting=match_all&offset=25"
    );
    assert_eq!(
        super::search_threads_path("15", Some("dark mode"), &["7".into()], false, 0),
        "/channels/15/threads/search?name=dark%20mode&tag=7&tag_setting=match_some"
    );
}

#[tokio::test]
async fn retries_any_request_after_captcha_is_solved() {
    use serde_json::json;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let port = listener.local_addr().unwrap().port();
    let server = tokio::spawn(async move {
        let captcha_body = json!({
            "captcha_key": ["captcha-required"],
            "captcha_service": "hcaptcha",
            "captcha_sitekey": "site-key-123",
            "captcha_rqdata": "rq-data",
            "captcha_rqtoken": "rq-tok",
            "captcha_session_id": "sess-id",
        })
        .to_string();
        let mut seen_headers = String::new();
        for attempt in 0..2 {
            let (mut stream, _) = listener.accept().await.unwrap();
            let mut buf = vec![0u8; 4096];
            let n = stream.read(&mut buf).await.unwrap();
            let req = String::from_utf8_lossy(&buf[..n]).into_owned();
            if attempt == 0 {
                let resp = format!(
                    "HTTP/1.1 400 Bad Request\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    captcha_body.len(),
                    captcha_body
                );
                stream.write_all(resp.as_bytes()).await.unwrap();
            } else {
                seen_headers = req.to_ascii_lowercase();
                stream
                    .write_all(b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                    .await
                    .unwrap();
            }
        }
        seen_headers
    });

    let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<Option<String>>();
    let mut api = super::Api::new("tok".into())
        .unwrap()
        .with_captcha(move |url| {
            let _ = tx.send(url.map(str::to_owned));
        });
    api.base = format!("http://127.0.0.1:{port}");

    let call = tokio::spawn(async move { api.add_friend("42", "User Profile").await });

    let page_url = rx.recv().await.unwrap().expect("expected captcha page URL");
    reqwest::Client::new()
        .post(&page_url)
        .body("solved-token")
        .send()
        .await
        .unwrap();

    call.await.unwrap().unwrap();
    assert_eq!(rx.recv().await.unwrap(), None);

    let headers = server.await.unwrap();
    assert!(headers.contains("x-captcha-key: solved-token"), "{headers}");
    assert!(headers.contains("x-captcha-rqtoken: rq-tok"), "{headers}");
    assert!(
        headers.contains("x-captcha-session-id: sess-id"),
        "{headers}"
    );
}
