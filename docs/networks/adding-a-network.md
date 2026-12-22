# Adding a network

Start with the [architecture](../architecture.md) and the existing adapters
in `icebreak-matrix/src/chat/network.rs` and `icebreak-discord-text/src/network.rs`.

1. In `icebreak-model/src/network.rs`, give the network a stable lowercase
   ID and a unique prefix for room and server IDs. Register its `NetworkInfo`
   in both lookup directions. Test that IDs survive a round trip, including
   the same remote room on two accounts. Matrix owns unprefixed room IDs.
2. Describe the markup dialect and capabilities the service implements.
   Narrow them for each room according to permissions. Check the capability
   at the action as well as when drawing its control.
3. Put discovery, credentials, the gateway and request handling in a service
   crate. Implement `icebreak_protocol::backend::Network`. Supply the sign-in
   flow and saved accounts. Start one session for the requested account and
   translate its commands and events at the service boundary. Keep secrets
   out of events, logs and public account identifiers.
4. Expose settings through `settings` and `apply`. Declare supported URL
   schemes and resolve links with `link`. Answer what no session does, where
   the network has it: its invite codes and web pages, where it keeps a
   sign-in, and a plugin's message feed and pictures. Shared Rune views
   consume these descriptions. Keep service dependencies out of the window and app crates.
5. Wire an optional dependency and feature in the root manifest. Register
   the adapter in `networks()` in `src/main.rs`. Add the service to the
   network checks in `scripts/crate-graph` and `scripts/check-network-cfgs`.
6. Use the same ID in plugin events and [plugin manifests](../plugins/manifest.md).
   Test room selection, event delivery, reads and commands with a plugin
   that allows the new network and one that excludes it.
7. Test against a local fake, including two sessions, reconnects and sign-out.
   Check the feature alone, alongside the other services, and disabled.
   Run the graph checks and the [repository checks](../../CONTRIBUTING.md).
