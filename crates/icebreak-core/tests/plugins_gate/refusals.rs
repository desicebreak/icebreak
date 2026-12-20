//! What the gate refuses: plain HTTP, Discord's hosts, private addresses and
//! redirects, rebinding.
use super::*;

#[test]
fn plain_http_is_refused_even_for_a_declared_host() {
    let fixture = Fixture::open(
        policy(&[Capability::Network], &["api.example.com"], None),
        Table::fixed("api.example.com", &["93.184.216.34"]),
    );
    let error = fixture
        .fetch("http://api.example.com/messages")
        .expect_err("HTTP is not HTTPS");
    assert!(refusal(&error).contains("HTTPS"), "{}", refusal(&error));
    assert!(
        fixture.recorder.plans().is_empty(),
        "a refused request never reaches a socket"
    );
}

#[test]
fn discord_hosts_are_refused_though_the_manifest_names_them() {
    for host_name in [
        "discord.com",
        "api.discord.com",
        "gateway.discord.gg",
        "cdn.discordapp.com",
        "media.discordapp.net",
        "discordapp.com",
    ] {
        assert!(is_discord_host(host_name), "{host_name} is Discord's");
        // The manifest declares the very host, and the request is still
        // refused: a plugin reaches Discord through Icebreak's actions.
        let fixture = Fixture::open(
            policy(&[Capability::Network], &["*.discord.com"], None),
            Table::fixed(host_name, &["93.184.216.34"]),
        );
        let error = fixture
            .fetch(&format!("https://{host_name}/api/v9/users/@me"))
            .expect_err("Discord's own host is never a plugin's to call");
        assert!(
            refusal(&error).contains("Discord"),
            "{host_name}: {}",
            refusal(&error)
        );
        assert!(fixture.recorder.plans().is_empty());
    }
    assert!(!is_discord_host("discord.com.evil.test"));
    assert!(!is_discord_host("notdiscord.com"));
}

#[test]
fn every_private_shape_is_refused() {
    // The plain function, so the table is exhaustive and readable.
    for (address, expected) in [
        ("127.0.0.1", "loopback"),
        ("::1", "loopback"),
        ("10.1.2.3", "private network"),
        ("172.16.0.1", "private network"),
        ("192.168.1.10", "private network"),
        ("100.64.0.1", "carrier"),
        ("169.254.1.1", "link-local"),
        ("169.254.169.254", "cloud metadata"),
        ("::ffff:169.254.169.254", "cloud metadata"),
        ("fd00:ec2::254", "private network"),
        ("fc00::1", "private network"),
        ("fe80::1", "link-local"),
        ("0.0.0.0", "unspecified"),
        ("::", "unspecified"),
        ("224.0.0.1", "multicast"),
        ("ff02::1", "multicast"),
        ("240.0.0.1", "reserved"),
        ("198.18.0.1", "benchmarking"),
        ("192.0.0.170", "IETF"),
        // NAT64 and 6to4 reach the IPv4 address inside them.
        ("64:ff9b::a9fe:a9fe", "cloud metadata"),
        ("64:ff9b::7f00:1", "loopback"),
        ("64:ff9b:1::1", "NAT64"),
        ("2002:a9fe:a9fe::1", "cloud metadata"),
        ("2001:0:4136:e378::1", "Teredo"),
    ] {
        let parsed: IpAddr = address.parse().expect("a test address");
        let problem = address_problem(parsed).expect("this address is not a public one");
        assert!(
            problem.contains(expected),
            "{address} should be refused as {expected}, and was refused as {problem}"
        );
    }
    // And the sentinel: public addresses are allowed, or the whole gate is a
    // wall and the tests above would prove nothing.
    for address in [
        "93.184.216.34",
        "1.1.1.1",
        "2606:4700:4700::1111",
        // A public address through NAT64 or 6to4 stays public.
        "64:ff9b::5db8:d822",
        "2002:5db8:d822::1",
    ] {
        let parsed: IpAddr = address.parse().expect("a test address");
        assert_eq!(address_problem(parsed), None, "{address} is public");
    }
}

#[test]
fn a_name_that_resolves_privately_is_refused() {
    for (address, reason) in [
        ("10.1.2.3", "private network"),
        ("fc00::1", "private network"),
        ("198.18.0.1", "benchmarking"),
    ] {
        let fixture = Fixture::open(
            policy(&[Capability::Network], &["*.example.com"], None),
            Table::fixed("internal.example.com", &[address]),
        );
        let error = fixture
            .fetch("https://internal.example.com/status")
            .expect_err("a private address is not reachable");
        assert!(refusal(&error).contains(reason), "{}", refusal(&error));
        assert!(fixture.recorder.plans().is_empty());
    }
}

#[test]
fn a_name_that_rebinds_never_reaches_the_address_it_changed_to() {
    let table = Table::rebinding("api.example.com", "93.184.216.34", "127.0.0.1");
    let fixture = Fixture::open(
        policy(&[Capability::Network], &["api.example.com"], None),
        Arc::clone(&table),
    );
    // The first answer is public, so the request goes out — to exactly the
    // address that was checked, which is what makes a second lookup useless.
    let answer = fixture.done("https://api.example.com/x");
    assert_eq!(answer.response.bytes, 2);
    let plans = fixture.recorder.plans();
    assert_eq!(plans.len(), 1);
    assert_eq!(
        plans[0].addresses,
        vec!["93.184.216.34".parse::<IpAddr>().expect("an address")],
        "the transport is given the addresses the gate checked, not the name"
    );

    // The second lookup answers with loopback, and the request stops there.
    let error = fixture
        .fetch("https://api.example.com/x")
        .expect_err("the second answer is not reachable");
    assert!(refusal(&error).contains("loopback"), "{}", refusal(&error));
    assert_eq!(
        fixture.recorder.plans().len(),
        1,
        "nothing was sent to the address it changed to"
    );
}

#[test]
fn every_redirect_hop_is_checked_again() {
    let recorder = Recorder::new(vec![
        Reply::redirect("https://cdn.example.com/real"),
        Reply::ok(&[b"there"]),
    ]);
    let fixture = Fixture::build(
        policy(
            &[Capability::Network],
            &["api.example.com", "cdn.example.com"],
            None,
        ),
        Table::of(&[
            ("api.example.com", &["93.184.216.34"]),
            ("cdn.example.com", &["93.184.216.35"]),
        ]),
        recorder,
    );
    let answer = fixture.done("https://api.example.com/go");
    assert_eq!(answer.response.url, "https://cdn.example.com/real");
    assert_eq!(answer.response.body_base64.as_deref(), Some("dGhlcmU="));
    let plans = fixture.recorder.plans();
    assert_eq!(plans.len(), 2, "both hops went out");
    assert_eq!(plans[1].host, "cdn.example.com");
}

#[test]
fn a_redirect_to_a_private_address_is_refused() {
    let recorder = Recorder::new(vec![
        Reply::redirect("https://internal.example.com/secret"),
        Reply::ok(&[b"never"]),
    ]);
    let fixture = Fixture::build(
        policy(
            &[Capability::Network],
            &["api.example.com", "internal.example.com"],
            None,
        ),
        Table::of(&[
            ("api.example.com", &["93.184.216.34"]),
            ("internal.example.com", &["10.0.0.9"]),
        ]),
        recorder,
    );
    // The first host is public, so the first hop is sent; the second is where a
    // server tries to walk the request into a home network.
    let error = fixture
        .fetch("https://api.example.com/go")
        .expect_err("the second hop is private");
    assert!(refusal(&error).contains("private"), "{}", refusal(&error));
    assert_eq!(
        fixture.recorder.plans().len(),
        1,
        "only the first, public hop was sent"
    );
}
