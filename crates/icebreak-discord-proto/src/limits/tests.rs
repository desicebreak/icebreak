use super::*;
use reqwest::header::HeaderValue;
use serde_json::json;

fn headers(pairs: &[(&'static str, &str)]) -> HeaderMap {
    let mut map = HeaderMap::new();
    for (name, value) in pairs {
        map.insert(*name, HeaderValue::from_str(value).unwrap());
    }
    map
}

#[test]
fn names_routes_by_their_major_id() {
    assert_eq!(
        route(&Method::GET, "/api/v9/channels/12/messages/34"),
        "GET /channels/12/messages/:id"
    );
    assert_eq!(
        route(
            &Method::PUT,
            "/channels/12/messages/34/reactions/%F0%9F%91%8D/@me"
        ),
        "PUT /channels/12/messages/:id/reactions/:emoji/@me"
    );
    assert_eq!(
        route(&Method::GET, "/users/56/profile"),
        "GET /users/:id/profile"
    );
}

#[test]
fn waits_for_an_empty_bucket_and_a_global_limit() {
    let limits = Limits::default();
    let now = Instant::now();
    let route = "POST /channels/1/messages";
    let ok = StatusCode::OK;
    let limited = StatusCode::TOO_MANY_REQUESTS;
    assert_eq!(
        limits.reserve(route, now),
        Duration::ZERO,
        "unknown routes go"
    );
    limits.update_at(
        route,
        ok,
        &headers(&[
            ("x-ratelimit-bucket", "abc"),
            ("x-ratelimit-remaining", "1"),
            ("x-ratelimit-reset-after", "2.5"),
        ]),
        &Value::Null,
        now,
    );
    assert_eq!(limits.reserve(route, now), Duration::ZERO, "one left");
    assert_eq!(limits.reserve(route, now), Duration::from_millis(2500));
    assert_eq!(
        limits.reserve(route, now + Duration::from_secs(3)),
        Duration::ZERO,
        "refilled"
    );

    // A 429 for the bucket empties it until Discord says.
    limits.update_at(
        route,
        limited,
        &headers(&[
            ("x-ratelimit-bucket", "abc"),
            ("x-ratelimit-remaining", "3"),
            ("retry-after", "4"),
        ]),
        &Value::Null,
        now,
    );
    assert_eq!(limits.reserve(route, now), Duration::from_secs(4));

    // A global one holds every route.
    limits.update_at(
        "GET /users/@me",
        limited,
        &headers(&[("x-ratelimit-global", "true"), ("retry-after", "7")]),
        &Value::Null,
        now,
    );
    assert_eq!(limits.reserve("GET /gateway", now), Duration::from_secs(7));
    assert_eq!(
        limits.reserve("GET /gateway", now + Duration::from_secs(8)),
        Duration::ZERO
    );
}

#[test]
fn channels_sharing_a_bucket_count_apart() {
    let limits = Limits::default();
    let now = Instant::now();
    let first = "POST /channels/1/messages";
    let second = "POST /channels/2/messages";
    let answer = |route, remaining| {
        limits.update_at(
            route,
            StatusCode::OK,
            &headers(&[
                ("x-ratelimit-bucket", "abc"),
                ("x-ratelimit-remaining", remaining),
                ("x-ratelimit-reset-after", "5"),
            ]),
            &Value::Null,
            now,
        );
    };
    answer(first, "0");
    answer(second, "4");
    assert_eq!(
        limits.reserve(first, now),
        Duration::from_secs(5),
        "the second channel's answer leaves the first one's count"
    );
    for _ in 0..4 {
        assert_eq!(limits.reserve(second, now), Duration::ZERO);
    }
    assert_eq!(limits.reserve(second, now), Duration::from_secs(5));

    // A 429 in one channel doesn't hold the other.
    let limits = Limits::default();
    answer(second, "4");
    limits.update_at(
        first,
        StatusCode::TOO_MANY_REQUESTS,
        &headers(&[("x-ratelimit-bucket", "abc"), ("retry-after", "3")]),
        &Value::Null,
        now,
    );
    assert_eq!(limits.reserve(first, now), Duration::from_secs(3));
    assert_eq!(limits.reserve(second, now), Duration::ZERO);
}

#[test]
fn a_429_without_a_bucket_still_waits() {
    let limits = Limits::default();
    let now = Instant::now();
    let route = "PUT /channels/1/messages/:id/reactions/:emoji/@me";
    let limited = StatusCode::TOO_MANY_REQUESTS;
    limits.update_at(
        route,
        limited,
        &HeaderMap::new(),
        &json!({"retry_after": 0.75, "global": false}),
        now,
    );
    assert_eq!(limits.reserve(route, now), Duration::from_millis(750));
    assert_eq!(
        limits.reserve("PUT /channels/2/messages/:id/reactions/:emoji/@me", now),
        Duration::ZERO,
        "another channel goes"
    );
    assert_eq!(
        limits.reserve(route, now + Duration::from_secs(1)),
        Duration::ZERO
    );

    // Only the header.
    limits.update_at(
        route,
        limited,
        &headers(&[("retry-after", "2")]),
        &Value::Null,
        now,
    );
    assert_eq!(limits.reserve(route, now), Duration::from_secs(2));

    // Nothing at all: a second.
    let other = "GET /users/:id/profile";
    limits.update_at(other, limited, &HeaderMap::new(), &Value::Null, now);
    assert_eq!(limits.reserve(other, now), Duration::from_secs(1));

    // Global in the body alone holds every route.
    limits.update_at(
        other,
        limited,
        &HeaderMap::new(),
        &json!({"retry_after": 6.0, "global": true}),
        now,
    );
    assert_eq!(limits.reserve("GET /gateway", now), Duration::from_secs(6));
}

#[test]
fn finds_the_major_part_of_a_route() {
    assert_eq!(major("POST /channels/1/messages"), "/channels/1");
    assert_eq!(major("GET /guilds/2"), "/guilds/2");
    assert_eq!(
        major("POST /webhooks/3/token/messages"),
        "/webhooks/3/token"
    );
    assert_eq!(major("GET /users/@me"), "");
}

#[test]
fn a_window_counts_only_what_is_recent() {
    let start = Instant::now();
    let mut window = Window::new(2, Duration::from_secs(10));
    window.push(start);
    assert_eq!(window.full(start), None);
    window.push(start + Duration::from_secs(4));
    assert_eq!(
        window.full(start + Duration::from_secs(5)),
        Some(Duration::from_secs(5)),
        "full until the first is ten seconds old"
    );
    assert_eq!(window.full(start + Duration::from_secs(10)), None);
}

#[test]
fn refusals_stop_requests_before_discord_blocks_the_address() {
    let refusals = Refusals::default();
    for _ in 0..REFUSAL_LIMIT - 1 {
        refusals.answered(StatusCode::FORBIDDEN);
        refusals.answered(StatusCode::OK);
        refusals.answered(StatusCode::NOT_FOUND);
    }
    assert_eq!(refusals.check(), Ok(()));
    refusals.answered(StatusCode::TOO_MANY_REQUESTS);
    assert!(
        matches!(refusals.check(), Err(Stopped::Refused(wait)) if wait > Duration::from_secs(9 * 60))
    );

    let refusals = Refusals::default();
    refusals.answered(StatusCode::UNAUTHORIZED);
    assert_eq!(
        refusals.check(),
        Ok(()),
        "one refused request isn't a refused login"
    );
    refusals.unauthorized();
    assert_eq!(refusals.check(), Err(Stopped::Unauthorized));
}
