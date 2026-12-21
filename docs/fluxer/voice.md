# Fluxer voice grants

The [voice module](../../crates/icebreak-fluxer/src/voice.rs) represents
call state, participant updates and grants. A grant carries the endpoint,
region and token. `check_grant` requires a nonempty token and checks the
endpoint host against the discovered host and its subdomains.

The protocol distinguishes a LiveKit grant from a peer-to-peer offer.
Peer-to-peer calls require consent. Transport security alone does not
establish end-to-end encryption.

The Icebreak call registry and Rune controls have no Fluxer session to
join yet. The protocol tests cover grant handling without opening a device.
