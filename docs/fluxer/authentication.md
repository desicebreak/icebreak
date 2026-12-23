# Signing in to a Fluxer instance

The protocol crate keeps each sign-in in its own
[`SignIn`](../../crates/icebreak-fluxer/src/service/signin.rs).
`start` validates the [instance address](self-hosting.md) and discovers
the endpoints before any credentials are submitted.

`spend` checks the login identity against the instance policy and submits
the password. If the service requests a second factor, keep that sign-in
and pass the code to `spend_code`. The ticket belongs to that attempt.
The result distinguishes a challenge, a failure and a signed-in session.

The Rune form starts a password session with the selected instance. When the instance asks for a second factor, Rune shows a masked code
field. The session keeps the ticket and accepts another code after a typo
without resending the password. Cancelling discards the ticket. The local
test `the_network_retries_a_second_factor_without_the_password` exercises this
against the [fake service](../../testing/fake_fluxer.ts).

## The saved login

One login is kept per data folder
([`saved.rs`](../../crates/icebreak-fluxer/src/network/saved.rs)):
`fluxer.json` names the account, the instance, the user and the name it was
last reached under, and the token is
in the OS credential store, or on a phone in the Android Keystore or the iOS
Keychain. The file holds no secret. If the store refuses the token, the session
lasts until Icebreak closes, My Account says "Memory only" and the reason is
shown.

At the next start the adapter discovers the instance again and asks it who the
token is. A token the instance no longer takes is forgotten, and Icebreak says
to sign in again. Any other failure keeps the login: the account shows signed
in and offline, with no rooms, and is tried again
([`retry.rs`](../../crates/icebreak-fluxer/src/network/retry.rs)) a second
after a phone says it has a network, after a delay that doubles from two
seconds to five minutes, and at once from **Reconnect**. Signing out revokes the session on the instance and forgets the file and the token.
