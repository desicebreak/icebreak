# The client

Icebreak's window is `crates/icebreak-rune`, written in
[Rune](https://github.com/anomalyco/rune), a GPU-rendered Rust UI framework with
its own layout, text and windowing. It drives `icebreak-core` through `Action`s,
`AppState`, effects and the backend's events ([architecture](../architecture.md)),
so drafts, sending, the member list and voice are the core's and the window
draws them. It draws on the GPU, or on the CPU when Settings → Advanced →
Render with the GPU is off or no GPU starts.

How it works, one doc per part:

| Doc | What it covers |
| --- | --- |
| [The window and the desktop](window.md) | Building and running, renderers, the tray, notifications, links, the title bar, zoom, updates, themes |
| [Rail and sidebar](navigation.md) | Servers and folders, channels and DMs, the account's card |
| [Header and timeline](timeline.md) | The conversation's header, messages, grouping, Markdown, pictures, reactions, selection |
| [Writing](writing.md) | The composer, uploads, the expression picker, apps' forms and commands |
| [Forums and threads](threads.md) | Forum channels, threads beside a channel |
| [People and sign-in](people.md) | The member list, profiles, friends, menus, linking an account |
| [Calls](calls.md) | Voice channels, DM calls, cameras and streams |
| [A phone in the background](background.md) | Notifications while Icebreak is hidden, what stops meanwhile, network changes |
| [Video on the GPU](video.md) | Hardware decoding and encoding, GPU frames from the stream worker to the window |
| [Settings](settings.md) | The account's settings |
| [Server and channel settings](server-settings.md) | A server's and a channel's settings |
| [Dialogs](dialogs.md) | Questions, forms and their frames |
| [Motion](motion.md) | How dialogs, menus, panels and controls move |
| [Sharing on a phone](sharing.md) | The share sheet, what other apps share in, links, the photo picker and camera |

How it's made:

| Doc | What it covers |
| --- | --- |
| [How the client is built](structure.md) | The window's state and view, areas, where code goes, adding a screen, tests |
| [Not there yet](open.md) | What the window doesn't do yet |
| [The Rune window](rune.md) | Running it, how it's built, the desktop around it |
