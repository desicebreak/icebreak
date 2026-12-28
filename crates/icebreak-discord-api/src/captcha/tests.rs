use serde_json::json;

use super::*;

fn captcha() -> Captcha {
    Captcha::from_body(&json!({
        "captcha_key": ["captcha-required"],
        "captcha_service": "hcaptcha",
        "captcha_sitekey": "a9b5fb07-92ff-493f-86fe-352a2803b3df",
        "captcha_rqdata": "data</script>",
        "captcha_rqtoken": "token",
        "captcha_session_id": "session",
    }))
    .unwrap()
}

#[test]
fn reads_discords_captcha() {
    let captcha = captcha();
    assert_eq!(captcha.rqdata.as_deref(), Some("data</script>"));
    assert_eq!(
        captcha.headers("solved"),
        [
            ("X-Captcha-Key", "solved"),
            ("X-Captcha-Rqtoken", "token"),
            ("X-Captcha-Session-Id", "session"),
        ]
    );
    assert_eq!(
        Captcha::from_body(&json!({"captcha_key": ["x"], "captcha_service": "recaptcha"})),
        None
    );
    assert_eq!(Captcha::from_body(&json!({"message": "no"})), None);
}

#[tokio::test]
async fn serves_the_page_and_takes_the_solution() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let page = Page::serve(&captcha()).await.unwrap();
    let url = page.url.clone();
    let solution = tokio::spawn(async move { page.solution().await });
    let client = reqwest::Client::new();
    let html = client.get(&url).send().await.unwrap().text().await.unwrap();
    assert!(html.contains("host=discord.com"), "{html}");
    assert!(html.contains(r#""data<\/script>""#), "{html}");
    let elsewhere = url.rsplit_once('/').unwrap().0.to_owned() + "/guess";
    let status = client.get(elsewhere).send().await.unwrap().status();
    assert_eq!(status, reqwest::StatusCode::NOT_FOUND);
    client.post(&url).body("solved").send().await.unwrap();
    assert_eq!(solution.await.unwrap().unwrap(), "solved");
}

#[tokio::test]
async fn an_idle_browser_connection_does_not_block_the_captcha() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let page = Page::serve(&captcha()).await.unwrap();
    // A browser can open a connection before it has a request to send.
    let _idle = TcpStream::connect(page.listener.local_addr().unwrap())
        .await
        .unwrap();
    let client = reqwest::Client::builder()
        .timeout(Duration::from_secs(2))
        .build()
        .unwrap();
    let url = page.url.clone();
    let solution = tokio::spawn(async move { page.solution().await });
    let status = client
        .get(&url)
        .send()
        .await
        .map_err(reqwest::Error::without_url)
        .expect("the captcha page did not respond")
        .status();
    assert_eq!(status, reqwest::StatusCode::OK);
    let status = client
        .post(&url)
        .body("solved")
        .send()
        .await
        .unwrap()
        .status();
    assert_eq!(status, reqwest::StatusCode::NO_CONTENT);
    assert_eq!(solution.await.unwrap().unwrap(), "solved");
}

#[test]
fn the_page_loads_hcaptcha_from_the_relay_when_there_is_one() {
    let direct = page(&captcha(), None);
    assert!(
        direct.contains(r#"src="https://js.hcaptcha.com/1/api.js?"#),
        "{direct}"
    );
    let relay = "http://127.0.0.1:1/captcha/00/hc";
    let relayed = page(&captcha(), Some(relay));
    assert!(!relayed.contains("hcaptcha.com"), "{relayed}");
    for part in [
        "src=\"http://127.0.0.1:1/captcha/00/hc/js/1/api.js?",
        "&endpoint=http://127.0.0.1:1/captcha/00/hc/api&",
        "&assethost=http://127.0.0.1:1/captcha/00/hc/assets&",
        "&imghost=http://127.0.0.1:1/captcha/00/hc/imgs&",
        "&reportapi=http://127.0.0.1:1/captcha/00/hc/accounts&",
        "&sentry=false&pat=off",
    ] {
        assert!(relayed.contains(part), "{part} in {relayed}");
    }
}

/// A relayed request reaches the host its path names with its body and
/// the headers that say what it wants, as from hCaptcha's frames; the
/// answer comes back whole, and a host not in the list isn't reached.
#[tokio::test]
async fn relays_a_request_to_the_host_it_names() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
    let upstream = TcpListener::bind("127.0.0.1:0").await.unwrap();
    let host = format!("http://{}", upstream.local_addr().unwrap());
    let heard = tokio::spawn(async move {
        let (mut stream, _) = upstream.accept().await.unwrap();
        let (head, body) = read(&mut stream).await.unwrap();
        respond(
            &mut stream,
            "200 OK",
            "application/wasm",
            &[0, 159, 146, 150],
        )
        .await
        .unwrap();
        (head, body)
    });
    let hosts = [("api", host.as_str())];
    let client = reqwest::Client::new();
    let ask = |head: &'static str, body: Vec<u8>| {
        let client = client.clone();
        async move {
            let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
            let mut browser = TcpStream::connect(listener.local_addr().unwrap())
                .await
                .unwrap();
            let (mut stream, _) = listener.accept().await.unwrap();
            let (method, rest) = head.split_once(' ').unwrap();
            let relayed = rest.split(' ').next().unwrap();
            relay(
                &client,
                &hosts,
                &mut stream,
                Some(method),
                relayed,
                head,
                body,
            )
            .await
            .unwrap();
            drop(stream);
            let mut answer = Vec::new();
            browser.read_to_end(&mut answer).await.unwrap();
            answer
        }
    };
    let answer = ask(
        "POST api/getcaptcha/key?s=1 HTTP/1.1\r\nContent-Type: application/octet-stream\r\nOrigin: http://127.0.0.1:9\r\nCookie: no\r\nContent-Length: 3",
        vec![1, 255, 2],
    )
    .await;
    assert!(answer.starts_with(b"HTTP/1.1 200 OK\r\n"));
    assert!(answer.ends_with(b"application/wasm\r\nContent-Length: 4\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n\0\x9f\x92\x96"));
    let (head, body) = heard.await.unwrap();
    assert!(
        head.starts_with("POST /getcaptcha/key?s=1 HTTP/1.1\r\n"),
        "{head}"
    );
    assert!(
        head.contains("content-type: application/octet-stream\r\n"),
        "{head}"
    );
    assert!(
        head.contains("origin: https://newassets.hcaptcha.com\r\n"),
        "{head}"
    );
    assert!(!head.to_ascii_lowercase().contains("cookie"), "{head}");
    assert_eq!(body, [1, 255, 2]);
    let answer = ask("GET elsewhere/x HTTP/1.1", Vec::new()).await;
    assert!(answer.starts_with(b"HTTP/1.1 404 Not Found\r\n"));
}

#[test]
fn only_a_captchas_own_page_is_one() {
    let id = "0123456789abcdef0123456789abcdef";
    assert!(is_page(&format!("http://127.0.0.1:4321/captcha/{id}")));
    for other in [
        format!("https://127.0.0.1:4321/captcha/{id}"),
        format!("http://127.0.0.1:4321@example.com/captcha/{id}"),
        format!("http://127.0.0.1:4321/captcha/{id}/../x"),
        "http://127.0.0.1:4321/captcha/".to_owned(),
        "http://127.0.0.1:4321/".to_owned(),
        "https://discord.com/login".to_owned(),
    ] {
        assert!(!is_page(&other), "{other}");
    }
}

#[tokio::test]
async fn a_page_no_longer_served_is_told_of() {
    static HEARD: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
    on_close(|url| HEARD.lock().unwrap().push(url.to_owned()));
    let page = Page::serve(&captcha()).await.unwrap();
    let url = page.url.clone();
    assert!(is_page(&url));
    assert!(!HEARD.lock().unwrap().contains(&url));
    drop(page);
    assert!(HEARD.lock().unwrap().contains(&url));
}
