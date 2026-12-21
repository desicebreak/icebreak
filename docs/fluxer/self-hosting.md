# Self-hosted instances

The [instance module](../../crates/icebreak-fluxer/src/instance) reads
`/.well-known/fluxer` from the supplied origin. The document provides the
API, Gateway and media endpoints as well as instance features and limits.
The protocol uses the same discovery path for hosted and self-hosted instances.

For local tests, both the caller and the address policy must allow a local
instance. Passing `allow_local` alone cannot widen the policy. Discovery
and address validation run before sign-in. See the [fake-server tests](../../crates/icebreak-fluxer/tests/fake_server.rs)
for examples of alternate endpoints and invalid discovery documents.
