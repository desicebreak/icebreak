# Signing in with a password

The form on the sign-in screen takes an email address or phone number and a
password, beside the [QR code and the token](README.md#account-linking). It
follows [Discord's authentication](https://docs.discord.food/authentication) as
its login page does. There is no account creation, and "Forgot your password?"
opens Discord's login page in the browser.

Discord may treat a password sign-in from another app as suspicious, and ask
for an email confirmation or a password reset; the form says so.

## The requests

`crates/icebreak-discord-api/src/password_login.rs` runs one sign-in, and
`api/sign_in.rs` sends its requests, each without a login:

1. `GET /experiments` for the fingerprint, sent as `X-Fingerprint` after.
   Signing in goes on without one.
2. `POST /auth/login` with `login` and `password`. A phone number goes without
   its spaces, brackets and dashes. It answers with the login, or with what
   else it wants:
   - two steps verification: a `ticket` and the ways it takes
     (`totp`, `sms`, `backup`, `webauthn`);
   - a new location: the 400 code 70007 when Discord texted the number a code,
     or the form error `ACCOUNT_LOGIN_VERIFICATION_EMAIL` when it emailed a
     link.
3. Two steps verification: `POST /auth/mfa/totp`, `/auth/mfa/backup` or
   `/auth/mfa/sms` with the ticket and the code; `/auth/mfa/sms/send` texts
   one.
4. A texted location code: `POST /phone-verifications/verify`, then
   `/auth/authorize-ip` with the token it gives. `/phone-verifications/resend`
   sends it again. The password is gone by then, so the form asks for it again.

A wrong code asks again. An expired ticket, a suspended, disabled or
to-be-deleted account and an anti-abuse block end the sign-in with their
reason. A rate limit isn't retried: the form says how long to wait.

A captcha on any of these is shown as the other captchas are
([Account linking](README.md#account-linking)): a page on `127.0.0.1` with the
challenge, opened in the browser, and the request sent again with the
solution.

A phone shows that page over Icebreak's own window instead
(`Desktop::show_page`): in a web view on Android (`PageDialog.kt`), and in
Safari's view on iOS (`ios_page.rs`). The phone's browser would put Icebreak in
the background, where the system freezes it and nothing answers the page. It
closes once the page is served no longer (`captcha::on_close`), solved or given
up; closed by hand, "Open it again" shows it. An Android phone without a web view
uses the browser.

Security keys and passkeys can't be used: a platform passkey is bound to
`discord.com`, which only Discord's own apps and pages may ask for. An account
that offers one beside a code gets the codes, with a line saying so; one with
nothing else is told to sign in with the QR code or a token.

## What is kept

Only the login Discord hands over, stored as a [QR code's
is](README.md#account-linking), with how the account was linked as `password`.
Logging out ends that session with `POST /auth/logout`.

The password goes from the field to the sign-in as `SignInAnswers`, which has
no `Debug` of its contents and wipes its answers as it drops
(`crates/icebreak-protocol/src/backend/sign_in.rs`). The API keeps it in
`Zeroizing` memory: the request's body is made at once, the password wiped, and
the body wiped when Discord has answered. It is never written to disk or a log.
The field is masked, and a password field to password managers and screen
readers. The form empties it as it sends; the toolkit's own text buffer is
freed then but not wiped.

## In the window and the session

The form is data in Discord's `SignInFlow`
(`crates/icebreak-discord-text/src/network/linking.rs`). What Discord asks for
comes back as `SignInProgress::Challenge`, a `SignInChallenge`
(`icebreak_model::sign_in`): the factor wanted, the others offered, and why the
last code failed. A code or another factor goes back as `SignInAnswers` to the
sign-in that waits (`network/password.rs`), and `CancelSignIn` drops it.
