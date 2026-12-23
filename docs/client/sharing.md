# Sharing, links and pictures on a phone

What passes between Icebreak and the rest of a phone. The window's side is
`icebreak-rune-kit`'s `outgoing` and `incoming`, over Rune's share hooks and
[`Desktop`](../../crates/icebreak-protocol/src/desktop.rs); Android's side is
`icebreak-mobile`'s `Share.kt`, `ShareProvider.kt` and `share.rs`. A desktop
offers none of it.

| | Android | iOS |
| --- | --- | --- |
| Share out | the system's share sheet | Rune's share sheet |
| Share into Icebreak | yes | no |
| `icebreak:` links from other apps | yes | yes |
| Attach from the photo picker, take a photo | yes | no |

## Share out

A message's menu has **Share Text** and **Share Message Link**. A picture's or
file's menu has **Share**; on a phone a file's or sound's card opens that menu
with a long press, as a picture does. An attachment is saved to the app's cache
first, as Save saves it, then offered under its own name.

Android has no share sheet in Rune, so `Share.send` shows the system's chooser,
without Icebreak's own activity in it. A file goes as a
`content://dev.icebreak.mobile.share/…` address with a grant to read it, served
by `ShareProvider`: the provider isn't exported, and serves only what is under
the cache's `out/` (shared out) and `photos/` (being taken or picked) folders.
It is Icebreak's own small provider, since `rune android build` compiles the
app's Kotlin against the platform alone, with no AndroidX `FileProvider`. What
was shared out is deleted when Icebreak next starts, once a day old.

## Share into Icebreak

Icebreak is in Android's share sheet for text, links and files of any type, one
or several. It opens **Share to**: the conversations this account can write in,
ranked as the quick switcher ranks them, with a search. Voice channels, forums
and message requests are left out. Choosing one opens it with the text in the
composer and the files staged; nothing is sent until the person sends it. Back
or Cancel drops it. A share while nobody is signed in waits, with a line saying
so over the sign-in screen. A later share replaces one still waiting.

What comes in isn't trusted:

- `Share.screen` rebuilds the intent before Rune reads it, keeping only the
  text, the subject and `content://` streams of other apps: no `file:` path,
  and none of Icebreak's own providers, so no app can have Icebreak send its
  own private files.
- Text loses control characters and is cut at 8,000 characters.
- A share keeps ten files and 500 MiB in all. Each is copied into the app's
  cache off the window's thread, under its name without any path or control
  characters. A notice says when something was left out.

## Links

Another app opens `icebreak:` links, which lead to the same places as on a
desktop ([single instance and links](rune.md#single-instance-and-links-rune)):
an invite, a gift, an event or an app's authorization asks first, in the same
dialog. A phone claims neither `discord:` nor `discord.com` links.

## Pictures

On Android the composer's **+** menu has **Photos**, the system's photo picker
(before Android 11's updates, its file chooser limited to pictures and videos),
and **Take Photo**, the system's camera app. Neither needs a permission; if the
manifest declares the camera's, Android wants it granted before the camera app
opens. What comes back is staged in the composer. If the conversation changed
meanwhile, **Share to** asks where it goes. A photo is lost when Android ends
Icebreak's process while the camera is up. A thread's composer and New Post
don't offer either.
