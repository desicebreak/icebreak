# Fluxer protocol

The [Fluxer crate](../../crates/icebreak-fluxer) handles instance discovery,
sign-in, the HTTP API, Gateway sessions, voice grants and per-account state.
The application does not yet register a Fluxer adapter. Sign-in and chat
are available to protocol tests only.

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
MFA, rate limits, search and Gateway identification. The server log is
`target/fake-fluxer.log`. No Fluxer account is needed.

## Protocol details

- [Self-hosted instances](self-hosting.md)
- [Authentication](authentication.md)
- [Gateway sessions](gateway.md)
- [Voice grants](voice.md)
