# A phone in the background

A phone neither draws nor runs the window while Icebreak is behind another
app, on a locked screen or swiped from the recent apps. This is how messages
still notify, and what stops meanwhile. A computer's window keeps running, so
none of this runs there.

## What notifies, and when it doesn't

Notifications follow the rules they follow everywhere: each Discord server's
and channel's settings and mutes, the Matrix account's push rules, and do not
disturb. A tap opens the conversation, whether Icebreak was in the background,
swiped away or not running.

On Android each conversation has one notification, which holds its last eight
messages with their authors' pictures (`Conversations.kt`, asked for through
`Background::talk`, `android_talks.rs`). Two buttons work without opening
Icebreak:

- **Reply** sends what's written there and reads the conversation. It asks for
  the phone to be unlocked. The conversation needn't be open or loaded
  (`Action::AnswerNotified`, `RoomCommand::Answer`). A reply that can't be sent
  goes to the conversation's composer, and a notification says so. With
  Icebreak's process gone there is nothing to send it, and the notification
  says that instead.
- **Mark as Read** reads the conversation, as its menu does.

A notification goes when its conversation is read, here or on another device
(`sync_talks`). With message text off it shows "New message". A notification a
plugin reworded, a call's and an update's go through Rune's as before, one for
each. Messages and silent messages have a channel each in Android's settings,
which decide their sound and vibration.

On Android messages arrive while Icebreak keeps its own connection. No push
service is used, neither Discord's, nor Google's, nor one of Icebreak's, so
there are limits, which Settings → Notifications says in a line:

- After a restart or a force stop, nothing arrives until Icebreak is opened.
  It doesn't start at boot: that would keep a connection, and use battery, on
  a phone whose owner hasn't opened Icebreak since.
- While the phone sleeps deeply its processor stops, Icebreak's heartbeats
  with it, and a server may close the connection. Messages then arrive once
  the phone wakes, and can be late.
- A phone maker's own battery saver may stop the app regardless.
- Fluxer sends no notifications yet, on any platform.
- With the connection off, or notifications refused in Android's settings,
  nothing notifies until Icebreak is opened.

iOS stops an app in the background and Icebreak has no way around that
without a push service, so there it notifies nothing once hidden. A
notification's tap opens its conversation, and the icon shows the unread
count while Icebreak runs.

## The service

`MessageService.kt` is a foreground service, asked for by
`icebreak-rune/src/background.rs` through `Desktop::background`
(`icebreak_protocol::desktop::background`, `android_background.rs`) while all
of these hold: **Stay connected in the background** is on (it is by default),
notifications are on, an account is signed in, and Android lets Icebreak's
notifications show. Without any of them it would cost battery for nothing.

It runs from the moment they hold, in front too: Android starts a foreground
service only for an app that's in front, so it can't wait for the app to be
hidden. A start the system refuses is asked again each time Icebreak comes to
the front. It isn't restarted if the system kills the process.

Its permanent notification is quiet (a channel of its own, low importance),
hidden from the lock screen, and a tap opens Icebreak. A call's notification
is the call service's ([calls](calls.md#in-the-background)) and shows beside
it. Each has a group of its own, as Android otherwise bundles them, and a
collapsed bundle hides the call's Mute and Hang up.

Its type is `specialUse`, with the reason in the manifest. Android's other
types don't describe a client keeping its own connection for notifications:
`dataSync` and `mediaProcessing` may run only six hours a day, and
`remoteMessaging` is documented for carrying text messages from one device to
another. Google Play reviews `specialUse` apps; an APK installed directly
needs no review.

It holds no wake lock and no Wi-Fi lock and sets no alarm. What wakes the
processor is what arrives.

## Swiped away

Android destroys the activity of an app swiped from the recent apps, and Rune
would end its Rust side, and the connections, with it. While the service runs,
`RuneActivity.keepsHost` has Rune park it instead: it runs with no window, and
the next activity takes it back, so opening Icebreak again is immediate
([the Rune patch](../../vendor/rune/README.icebreak.md)). Turning the
connection off, or signing out, ends a parked runtime.

## While hidden

The backend's events are still taken, from the task that carries them
(`Pump::set_quiet`) through a handle to the window's thread, so the core's
state, unread counts and notifications stay current and coming back shows
them at once. Nothing is drawn or laid out.

- Video isn't decoded, and the pictures and previews nothing on screen holds
  are let go; the allocator's free pages go back to Android
  ([memory](../memory.md)). What was on screen stays.
- Pictures, GIFs and nearby channels aren't fetched ahead.
- Discord is told the device is idle, so it goes on notifying the person's
  other devices.
- Icebreak's message sounds don't play: the notification sounds and vibrates
  as Android's settings say, and not at all with the message sound turned down
  to nothing.
- A reminder set on a message shows with the next thing that arrives, or when
  Icebreak is opened.

## When the network changes

`Connectivity.kt` follows the default network while the process lives and
tells `icebreak_model::link`:

- Discord asks its gateway to answer a heartbeat at once, and resumes the
  session if nothing comes back within five seconds. While there's no network
  it doesn't try, and it connects a second after one returns.
- Matrix drops the sync request waiting on the old network and asks again.
- Fluxer, started without a network, shows its saved account offline and signs
  in when one comes ([the saved login](../fluxer/authentication.md#the-saved-login)).
  An account of Fluxer's alone keeps no service, as it notifies nothing.

## Testing

The lifecycle's rules have unit tests (`background.rs`,
`tests/phone_background.rs`). `testing/android_background.py`, run by
`scripts/test-android`, has a message arrive with Icebreak hidden, swiped
away, with the phone locked and dozing, and with its process gone, taps the
notification, answers and marks read from one, and turns the switch off and on.
`testing/android_idle.py --apk …` measures on the emulator the app's private
memory in front, at Home and swiped away, and what an idle stretch in the
background costs.
