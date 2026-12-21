use std::net::IpAddr;

use url::Url;

use super::*;

struct NoRedirect;
impl DiscoveryTransport for NoRedirect {
    fn get(&self, url: &Url, _bounds: &Bounds) -> Result<Fetched, Error> {
        let body = discovery_body(url);
        Ok(Fetched {
            status: 200,
            location: None,
            body,
        })
    }
}

fn discovery_body(url: &Url) -> Vec<u8> {
    let origin = format!("{}://{}", url.scheme(), url.host_str().unwrap());
    format!(
        r#"{{"version":1,"endpoints":{{
            "api_public":"{origin}",
            "api_client":"{origin}/app",
            "api_transport":"{origin}/desktop",
            "gateway":"wss://{host}/gateway?v=1",
            "media":"{origin}/media",
            "upload_relay":"{origin}/relay",
            "static_cdn":"{origin}/static",
            "marketing":"{origin}",
            "admin":"{origin}/admin",
            "invite":"{origin}/invite"
        }},"features":{{"registration":"invite","account_identity":"username_or_email","voice":true,"captcha":"altcha"}},"limits":{{"message_length":4000}}}}"#,
        host = url.host_str().unwrap()
    )
    .into_bytes()
}

struct PublicResolver;
impl Resolver for PublicResolver {
    fn resolve(&self, _host: &str) -> Result<Vec<IpAddr>, Error> {
        Ok(vec![IpAddr::from([93, 184, 216, 34])])
    }
}

struct PrivateResolver;
impl Resolver for PrivateResolver {
    fn resolve(&self, _host: &str) -> Result<Vec<IpAddr>, Error> {
        Ok(vec![IpAddr::from([10, 0, 0, 7])])
    }
}

fn public_origin(input: &str) -> Origin {
    Origin::parse(input, AddressPolicy::default()).expect("a public origin")
}

#[test]
fn an_origin_is_normalised() {
    let origin = public_origin("  HTTPS://Fluxer.COM/  ");
    assert_eq!(origin.to_string(), "https://fluxer.com");
    assert_eq!(origin.host(), "fluxer.com");
    assert_eq!(
        public_origin("https://fluxer.com:443").to_string(),
        "https://fluxer.com"
    );
    assert_eq!(
        public_origin("https://fluxer.com.").to_string(),
        "https://fluxer.com"
    );
    assert_eq!(
        public_origin("https://fluxer.com/sub/").to_string(),
        "https://fluxer.com/sub"
    );
    assert_eq!(
        public_origin("https://bücher.example").host(),
        "xn--bcher-kva.example"
    );
    assert_eq!(
        public_origin("https://[2001:db8::1]:8443").to_string(),
        "https://[2001:db8::1]:8443"
    );
    assert_eq!(
        public_origin("https://93.184.216.34").to_string(),
        "https://93.184.216.34"
    );
}

#[test]
fn a_bad_origin_is_refused_with_a_reason() {
    let policy = AddressPolicy::default();
    for (input, expected) in [
        ("", "empty"),
        ("   ", "empty"),
        ("fluxer.com", "not a url"),
        ("ftp://fluxer.com", "https"),
        ("http://fluxer.com", "https"),
        ("https://user:pass@fluxer.com", "user name or password"),
        ("https://fluxer.com/?q=1", "query"),
        ("https://fluxer.com/#frag", "fragment"),
        ("https://localhost", "local instance"),
        ("http://192.168.1.2", "https"),
    ] {
        let error = Origin::parse(input, policy).expect_err(input);
        assert!(
            error.to_string().to_lowercase().contains(expected),
            "{input:?} gave {error}, which does not mention {expected:?}"
        );
    }
}

#[test]
fn a_local_instance_needs_saying_so() {
    let local = AddressPolicy { allow_local: true };
    assert_eq!(
        Origin::parse("http://192.168.1.2:8090", local)
            .unwrap()
            .to_string(),
        "http://192.168.1.2:8090"
    );
    assert_eq!(
        Origin::parse("http://localhost:8090", local)
            .unwrap()
            .to_string(),
        "http://localhost:8090"
    );
    assert!(Origin::parse("https://example.com", local).is_ok());
}

#[test]
fn a_private_address_is_refused_unless_allowed() {
    let origin = public_origin("https://lan.example");
    let refused = origin
        .check_policy(AddressPolicy::default(), &PrivateResolver)
        .expect_err("a private address");
    assert!(refused.to_string().contains("private network"));
    assert!(
        origin
            .check_policy(AddressPolicy { allow_local: true }, &PrivateResolver)
            .is_ok()
    );
    assert!(
        origin
            .check_policy(AddressPolicy::default(), &PublicResolver)
            .is_ok()
    );
    // A literal address skips the resolver, so there is nothing to rebind.
    let literal = public_origin("https://10.1.2.3");
    assert!(
        literal
            .check_policy(AddressPolicy::default(), &PublicResolver)
            .is_err()
    );
}

#[test]
fn metadata_and_reserved_addresses_are_private() {
    for text in [
        "127.0.0.1",
        "10.1.2.3",
        "172.16.0.1",
        "192.168.0.1",
        "169.254.169.254",
        "100.64.0.1",
        "0.0.0.0",
        "224.0.0.1",
        "255.255.255.255",
        "198.18.0.1",
        "fd00::1",
        "fe80::1",
        "::1",
        "::ffff:10.0.0.1",
    ] {
        let address: IpAddr = text.parse().expect(text);
        assert!(!is_public(address), "{text} is public");
    }
    for text in [
        "93.184.216.34",
        "8.8.8.8",
        "2606:4700::1111",
        "::ffff:8.8.8.8",
    ] {
        let address: IpAddr = text.parse().expect(text);
        assert!(is_public(address), "{text} is private");
    }
}

#[test]
fn a_document_is_read_and_validated() {
    let origin = public_origin("https://fluxer.com");
    let url = origin.discovery_url();
    assert_eq!(url.as_str(), "https://fluxer.com/.well-known/fluxer");
    let discovered = discover(
        &origin,
        &NoRedirect,
        &PublicResolver,
        AddressPolicy::default(),
        &Bounds::default(),
    )
    .expect("discovery");
    assert_eq!(discovered.version, 1);
    assert_eq!(
        discovered.endpoints.api_public.as_str(),
        "https://fluxer.com/"
    );
    assert_eq!(
        discovered.endpoints.gateway.as_str(),
        "wss://fluxer.com/gateway?v=1"
    );
    assert_eq!(discovered.limits.message_length, 4000);
    assert_eq!(discovered.features.registration, Registration::Invite);
    assert_eq!(
        discovered.features.account_identity,
        Identity::UsernameOrEmail
    );
    assert_eq!(discovered.features.captcha, Captcha::Altcha);
    assert!(discovered.features.voice);
    assert!(discovered.features.can_register());
}

#[test]
fn the_api_base_never_double_versions() {
    let origin = public_origin("https://fluxer.com");
    let discovered = discover(
        &origin,
        &NoRedirect,
        &PublicResolver,
        AddressPolicy::default(),
        &Bounds::default(),
    )
    .unwrap();
    let url = discovered
        .endpoints
        .api_url("channels/10/messages")
        .unwrap();
    assert_eq!(url.as_str(), "https://fluxer.com/v1/channels/10/messages");

    let mut versioned = discovered.endpoints;
    versioned.api_public = Url::parse("https://fluxer.com/v1/").unwrap();
    assert_eq!(
        versioned.api_url("/channels/10").unwrap().as_str(),
        "https://fluxer.com/v1/channels/10"
    );
}

#[test]
fn a_document_that_is_not_fluxer_is_refused() {
    let origin = public_origin("https://example.com");
    let error = Discovered::parse(&origin, b"<html>hello</html>", &Bounds::default())
        .expect_err("not JSON");
    assert!(error.to_string().contains("not Fluxer's"));

    let missing = Discovered::parse(
        &origin,
        br#"{"version":1,"endpoints":{}}"#,
        &Bounds::default(),
    )
    .expect_err("no endpoints");
    assert!(missing.to_string().contains("api_public"));

    let insecure = Discovered::parse(
        &origin,
        br#"{"endpoints":{"api_public":"http://x","gateway":"wss://x","media":"https://x","static_cdn":"https://x","marketing":"https://x"}}"#,
        &Bounds::default(),
    );
    assert!(insecure.is_err());

    let credentials = Discovered::parse(
        &origin,
        br#"{"endpoints":{"api_public":"https://u:p@x","gateway":"wss://x","media":"https://x","static_cdn":"https://x","marketing":"https://x"}}"#,
        &Bounds::default(),
    );
    assert!(credentials.is_err());

    let plain_gateway = Discovered::parse(
        &origin,
        br#"{"endpoints":{"api_public":"https://x","gateway":"https://x","media":"https://x","static_cdn":"https://x","marketing":"https://x"}}"#,
        &Bounds::default(),
    );
    assert!(plain_gateway.is_err());

    let deep = format!("{}{}", "[".repeat(64), "]".repeat(64));
    let error =
        Discovered::parse(&origin, deep.as_bytes(), &Bounds::default()).expect_err("too deep");
    assert!(error.to_string().contains("nests too deeply"));
    assert!(Discovered::parse(&origin, b"", &Bounds::default()).is_err());
}

#[test]
fn unknown_feature_values_do_not_break_a_document() {
    let origin = public_origin("https://fluxer.com");
    let body = br#"{"version":9,"endpoints":{"api_public":"https://x","gateway":"wss://x","media":"https://x","static_cdn":"https://x","marketing":"https://x"},"features":{"registration":"lottery","account_identity":"phone","captcha":"hcaptcha","age":"strict"},"limits":{"attachment_bytes":123}}"#;
    let discovered = Discovered::parse(&origin, body, &Bounds::default()).unwrap();
    assert_eq!(discovered.features.registration, Registration::Unknown);
    assert_eq!(discovered.features.account_identity, Identity::Unknown);
    assert_eq!(discovered.features.captcha, Captcha::Unsupported);
    assert!(!discovered.features.can_register());
    assert!(!discovered.features.captcha_is_solvable());
    assert_eq!(discovered.features.age, AgePolicy::Unknown);
    assert_eq!(discovered.limits.attachment_bytes, 123);
    assert_eq!(
        discovered.limits.message_length,
        Limits::default().message_length
    );
    assert_eq!(discovered.version, 9);
}

#[test]
fn api_transport_is_kept_out() {
    let origin = public_origin("https://fluxer.com");
    let discovered = discover(
        &origin,
        &NoRedirect,
        &PublicResolver,
        AddressPolicy::default(),
        &Bounds::default(),
    )
    .unwrap();
    // It reached the document, and the desktop's transport is not one of
    // the endpoints Icebreak keeps.
    assert!(discovered.endpoints.api_client.is_some());
    assert!(
        discovered
            .endpoints
            .api_public
            .as_str()
            .contains("fluxer.com")
    );
}

struct Redirects {
    status: u16,
    location: Option<&'static str>,
}
impl DiscoveryTransport for Redirects {
    fn get(&self, _url: &Url, _bounds: &Bounds) -> Result<Fetched, Error> {
        Ok(Fetched {
            status: self.status,
            location: self.location.map(str::to_owned),
            body: Vec::new(),
        })
    }
}

#[test]
fn discovery_redirects_are_bounded_and_checked() {
    let origin = public_origin("https://fluxer.com");
    let resolver = PublicResolver;
    let policy = AddressPolicy::default();
    let bounds = Bounds {
        max_redirects: 1,
        ..Bounds::default()
    };

    let looped = discover(
        &origin,
        &Redirects {
            status: 302,
            location: Some("/.well-known/fluxer"),
        },
        &resolver,
        policy,
        &bounds,
    )
    .expect_err("a redirect loop");
    assert!(looped.to_string().contains("redirects too often"));

    let refused = discover(
        &origin,
        &Redirects {
            status: 302,
            location: Some("http://10.0.0.1/"),
        },
        &resolver,
        policy,
        &bounds,
    )
    .expect_err("a redirect down to http");
    assert!(refused.to_string().contains("leaves https"));

    let elsewhere = discover(
        &origin,
        &Redirects {
            status: 301,
            location: Some("https://lan.example/.well-known/fluxer"),
        },
        &PrivateResolver,
        policy,
        &bounds,
    )
    .expect_err("a redirect to a private address");
    assert!(elsewhere.to_string().contains("private network"));

    let missing = discover(
        &origin,
        &Redirects {
            status: 404,
            location: None,
        },
        &resolver,
        policy,
        &bounds,
    )
    .expect_err("no document");
    assert!(missing.to_string().contains("is not a Fluxer instance"));

    let broken = discover(
        &origin,
        &Redirects {
            status: 302,
            location: None,
        },
        &resolver,
        policy,
        &bounds,
    )
    .expect_err("a redirect nowhere");
    assert!(broken.to_string().contains("names nowhere"));
}

#[test]
fn an_empty_discovery_fetch_is_refused() {
    struct Empty;
    impl DiscoveryTransport for Empty {
        fn get(&self, _url: &Url, _bounds: &Bounds) -> Result<Fetched, Error> {
            Ok(Fetched {
                status: 200,
                location: None,
                body: Vec::new(),
            })
        }
    }
    let origin = public_origin("https://fluxer.com");
    assert!(
        discover(
            &origin,
            &Empty,
            &PublicResolver,
            AddressPolicy::default(),
            &Bounds::default()
        )
        .is_err()
    );
}
