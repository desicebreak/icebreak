# Signing in to a Fluxer instance

The protocol crate keeps each sign-in in its own
[`SignIn`](../../crates/icebreak-fluxer/src/service/signin.rs).
`start` validates the [instance address](self-hosting.md) and discovers
the endpoints before any credentials are submitted.

`spend` checks the login identity against the instance policy and submits
the password. If the service requests a second factor, keep that sign-in
and pass the code to `spend_code`. The ticket belongs to that attempt.
The result distinguishes a challenge, a failure and a signed-in session.

The protocol returns the session to its caller. Icebreak has no Fluxer
account persistence or Rune credential form yet. The local integration
test `a_second_factor_is_a_ticket_and_a_code` exercises the challenge
against the [fake service](../../testing/fake_fluxer.ts).
