# Fluxer protocol

The [Fluxer crate](../../crates/icebreak-fluxer) handles instance discovery,
sign-in, the HTTP API, Gateway sessions, voice grants and per-account state.
Enable the optional `fluxer` feature to use Fluxer alongside Discord in Rune.

```sh
nix develop path:./nix --command cargo run --locked --profile fast -p icebreak --features fluxer
```

Select Fluxer, check the instance address and enter your email or username
and password. Enter your authenticator code if prompted. The session stays
in memory. You can open guild text channels
and direct messages, send text and scroll back through history in pages of 50.
The newest page refreshes when you open a room or send a message. The
window does not yet subscribe to Gateway events or support uploads or calls.

See the [default sign-in screen](../images/fluxer-default.webp), the
[Fluxer form](../images/fluxer-signin.webp), the
[verification prompt](../images/fluxer-code.webp) and a
[conversation with the fake service](../images/fluxer-chat.webp).

Guild rooms use `f:<account>.<guild>:<channel>` and direct messages use
`f:@me:<account>.<channel>`. The account UUID makes the same remote channel
distinct across sign-ins. The shared router recognizes the `f:` prefix and
keeps these commands out of Matrix and Discord sessions.

The [API inventory](api.md) lists the operations checked by
`tests/coverage.rs`. A catalog entry describes a route. It does not imply
a corresponding control in the window.

## Testing

On Linux, run these from the checkout root.

```sh
nix develop path:./nix --command cargo test --locked --profile fast -p icebreak-fluxer
scripts/test-fake-fluxer
```

The second command starts a local Bun server and runs the integration
tests serially. It exercises discovery, two accounts with separate sessions,
MFA, rate limits, search, Gateway identification and a complete adapter
session from sign-in through sending a message and logging out. The server log is
`target/fake-fluxer.log`. No Fluxer account is needed.

## Protocol details

- [Self-hosted instances](self-hosting.md)
- [Authentication](authentication.md)
- [Gateway sessions](gateway.md)
- [Voice grants](voice.md)
