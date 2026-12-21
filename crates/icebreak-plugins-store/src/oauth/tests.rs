use super::*;

#[test]
fn the_challenge_is_rfc_7636s() {
    // RFC 7636, appendix B.
    assert_eq!(
        challenge("dBjftJeZ4CVP-mB92K27uhbUJU1p1r_wW1gFWFOEjXk"),
        "E9Melhoa2OwvFrEMTJguCHaoeK1t8URWbuGJSstw-cM"
    );
    let (verifier, made) = pkce();
    assert_eq!(verifier.len(), 64);
    assert_eq!(made, challenge(&verifier));
}

#[test]
fn the_authorize_page_asks_for_the_flow_and_the_redirect_comes_back_checked() {
    let spotify = OAuthDecl {
        provider: "spotify".into(),
        client_id: "abc".into(),
        scopes: vec![
            "user-read-playback-state".into(),
            "user-modify-playback-state".into(),
        ],
        ..OAuthDecl::default()
    };
    let url = authorize_url(&spotify, "http://127.0.0.1:4321/callback", "s1", "ch");
    assert!(url.starts_with("https://accounts.spotify.com/authorize?client_id=abc&"));
    assert!(url.contains("response_type=code"));
    assert!(url.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A4321%2Fcallback"));
    assert!(url.contains("code_challenge_method=S256&code_challenge=ch&state=s1"));
    assert!(url.ends_with("scope=user-read-playback-state%20user-modify-playback-state"));

    assert_eq!(
        callback_code("GET /callback?code=A%2Bb&state=s1 HTTP/1.1", "s1").unwrap(),
        "A+b"
    );
    assert!(callback_code("GET /callback?code=x&state=other HTTP/1.1", "s1").is_err());
    assert!(
        callback_code("GET /callback?error=access_denied&state=s1 HTTP/1.1", "s1")
            .unwrap_err()
            .to_string()
            .contains("access_denied")
    );
    assert!(callback_code("GET /elsewhere?code=x&state=s1 HTTP/1.1", "s1").is_err());
}

#[test]
fn a_refresh_without_a_new_refresh_token_keeps_the_old_one() {
    let first = kept_from(
        &serde_json::json!({ "access_token": "a1", "token_type": "Bearer", "expires_in": 3600,
            "refresh_token": "r1", "scope": "user-read-playback-state" }),
        1_000,
        None,
    )
    .unwrap();
    assert_eq!(first.expires_at_ms, 1_000 + 3_600_000);
    let renewed = kept_from(
        &serde_json::json!({ "access_token": "a2", "expires_in": 3600 }),
        2_000,
        Some(&first),
    )
    .unwrap();
    assert_eq!(renewed.refresh_token.as_deref(), Some("r1"));
    assert_eq!(renewed.scopes, vec!["user-read-playback-state"]);
    assert!(
        kept_from(&serde_json::json!({ "error": "invalid_grant" }), 0, None)
            .unwrap_err()
            .to_string()
            .contains("invalid_grant")
    );

    let folder = tempfile::tempdir().unwrap();
    let path = kept_path(folder.path(), "spotify");
    write_kept(&path, &renewed).unwrap();
    assert_eq!(read_kept(&path), Some(renewed));
    assert!(logout(folder.path(), "spotify"));
    assert!(read_kept(&path).is_none());
}

#[test]
fn a_pasted_answer_is_read_as_json_an_address_or_the_token() {
    let token = |text: &str| token_from_paste(text).map(|kept| kept.access_token);
    assert_eq!(
        token(r#"{"success":true,"token":"abc.def"}"#).unwrap(),
        "abc.def"
    );
    assert_eq!(token("  tok-123  ").unwrap(), "tok-123");
    assert_eq!(
        token("https://site.example/done?state=x&token=a%2Bb").unwrap(),
        "a+b"
    );
    assert_eq!(
        token("https://site.example/done#access_token=frag&expires_in=60").unwrap(),
        "frag"
    );
    assert!(
        token_from_paste("https://site.example/done#access_token=frag&expires_in=60")
            .unwrap()
            .expires_at_ms
            > 0
    );
    assert_eq!(token_from_paste("plain").unwrap().expires_at_ms, 0);
    assert!(token("two words").is_err());
    assert!(token(r#"{"error":"no"}"#).is_err());
    assert!(token("").is_err());
}

#[test]
fn a_link_back_needs_the_sign_ins_state() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let returns = Returns::default();
    let waited = returns.wait("com.example.r", "reviewdb", "s1");
    assert!(returns.waits("com.example.r"));
    assert!(
        returns
            .link("com.example.r", "state=other&token=t")
            .is_err()
    );
    assert!(
        returns
            .link("com.example.other", "state=s1&token=t")
            .is_err()
    );
    assert!(
        returns.waits("com.example.r"),
        "a wrong link leaves it waiting"
    );
    returns
        .link("com.example.r", "provider=reviewdb&state=s1&token=t1")
        .unwrap();
    let kept = runtime.block_on(waited).unwrap().unwrap();
    assert_eq!(kept.access_token, "t1");
    assert!(!returns.waits("com.example.r"));

    let waited = returns.wait("com.example.r", "reviewdb", "s2");
    returns.cancel("com.example.r");
    assert!(runtime.block_on(waited).unwrap().is_err());
}

#[test]
fn a_client_id_comes_from_the_setting_when_the_person_filled_it_in() {
    let service = OAuthDecl {
        provider: "spotify".into(),
        client_id: "authors".into(),
        client_id_setting: Some("app".into()),
        ..OAuthDecl::default()
    };
    let resolved = |settings| resolve(service.clone(), &settings).map(|s| s.client_id);
    assert_eq!(
        resolved(serde_json::json!({ "app": " mine123 " })).unwrap(),
        "mine123"
    );
    assert_eq!(
        resolved(serde_json::json!({ "app": "" })).unwrap(),
        "authors"
    );
    assert!(resolved(serde_json::json!({ "app": "has space" })).is_err());
    let none = OAuthDecl {
        client_id: String::new(),
        ..service.clone()
    };
    assert!(resolve(none, &serde_json::json!({})).is_err());

    let server = OAuthDecl {
        provider: "reviewdb".into(),
        client_id: "915".into(),
        authorize: Some("https://discord.com/oauth2/authorize".into()),
        redirect: Some("https://manti.vendicated.dev/api/reviewdb/auth".into()),
        scopes: vec!["identify".into()],
        ..OAuthDecl::default()
    };
    let url = server_authorize_url(&server, server.redirect.as_deref().unwrap(), "s1");
    assert!(
        url.starts_with("https://discord.com/oauth2/authorize?client_id=915&response_type=code")
    );
    assert!(
        url.contains("redirect_uri=https%3A%2F%2Fmanti.vendicated.dev%2Fapi%2Freviewdb%2Fauth")
    );
    assert!(!url.contains("code_challenge"));
    assert!(url.ends_with("&state=s1&scope=identify"));
}
