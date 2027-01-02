# Calls

The call's views and what they do are in `crates/icebreak-rune-calls/src/call/`.

- A voice channel this account isn't in shows its name, who is there and
  Join voice (Switch voice channel while in another call), or why it can't
  be joined. A click on the channel in the sidebar joins it without
  showing it, as Discord's client does; a second click, or the dock's
  channel line, shows the call.
- Open chat, in the header and on the channel's row, shows the channel's
  messages at the call's right in a panel as wide as a thread's, with Close
  over it (`voice_with_chat` in `crates/icebreak-rune-timeline/src/conversation.rs`).
  In a window under 1000 px wide, and on a phone, the messages take the
  call's place, and the header's button goes back to it.
- The stage lays the tiles out in a grid, or one large with the rest in a row under
  it; a click on a tile makes it large, and a click beside it the grid
  again. The large tile takes its picture's shape where that's wider than
  16:9, as an ultrawide screen's is. While a tile is large beside others, a pill in a band of its own
  between it and the strip (Hide Members), clear of the tiles' buttons,
  hides the strip, so its cameras stop decoding and the large tile fills
  the stage's height; the pill then sits just over the controls, under
  the tile (Show Members), to bring it back. Each voice
  channel keeps its choice while Icebreak runs, through leaving and joining
  again, as Discord's client keeps it. The stage takes the height left
  between the line over it and the controls, laid out where it is drawn, so a banner over the call (the preview's line, a notice)
  never pushes the tiles under the controls; Everyone fits while
  tiles stay 120 px wide, and the tiles scroll past that. On a tile under
  200 px tall the avatar sits above the name's chip, where its neighbours'
  do. The buttons across a tile's top (Watch stream, Stop watching, Pop
  Out) carry their labels while the labels fit across it, and are icons
  otherwise, an eye, a struck-out eye and an arrow out of a box, named by
  their tooltips. Each tile is a camera, a stream or the avatar (a camera shows the
  avatar until its first frame, and keeps its last if frames stop), a green ring while the
  person speaks, their name and marks, LIVE and who watches, whose names
  are cut short where the tile is too narrow for them, as in the strip. On a
  full-screen stream the green ring goes around the streamer's name chip
  at the bottom left, leaving the edges of the screen clear. A stream
  not watched offers Watch stream, and while another is watched an eye
  with a plus beside it, an icon named by its tooltip (Start watching
  multiple streams), which watches
  it beside the others; a plain click watches it in place of the one
  watched, unless two or more are, and Shift and a click beside them
  ([Go Live](../discord/go-live.md)). Each watched stream keeps its own
  tile, with its own Stop watching under the pointer, and its pictures are
  looked for only while the tile is in sight. A watched one shows large
  with Stop
  watching and the full-screen button under the pointer, which has the stage
  over the whole window and the window full screen on the desktop until
  Escape, the button, or the tile or the call going (`stage::fill_screen`,
  after every update). A window the desktop had full screen already stays
  so after. Closed to
  the tray meanwhile, the tile is back in the call and the next window
  opens as a window; brought forward while full screen, it stays so. A
  stream or screen share shown large (not a camera) comes closer with the
  wheel, as Discord's client zooms a focused stream: 1.1 times a notch
  about the pointer, from its fitted size up to 5 times, and a drag moves
  it while it's closer, never past its tile's edges (`call/tile_zoom.rs`).
  Under the pointer it has a magnifier, which brings it twice as close
  about the middle or, while it's closer, fits it again, and the
  full-screen button, both icons named by their tooltips. The zoom holds
  into and out of full screen and goes when
  another tile is shown large. A right click opens the participant or
  stream menu, with Pop Out near the top.
- A tile pops out from its menu, as Discord's client's does: Pop Out Stream on a stream or the screen shared, Pop Out
  Video on a camera, Pop Out User on someone without one
 . A window of its own, titled by whose it
  is (Bob, Bob's Stream), shows that one tile filling it: the call's
  stage keeps the others, and the corner never shows it. A tile shown
  large that pops out isn't large any more. Under the pointer it has a
  stream's zoom controls (its own zoom, the wheel and a drag as on the
  stage), Stay On Top (Remove From Top while it is), and Return to
  Icebreak, which closes it. A right click opens the same menu on the card
  without Pop Out. A stream popped out that isn't watched is watched,
  beside any others, and one stopped elsewhere offers Watch Stream in the
  window. Someone sharing without a camera keeps their own tile, with
  their picture, while their stream is out. Each tile has one card,
  which closes, its tile back in the call, by Return or its own close, as
  its tile goes (they leave, the stream or the share ends), and with the
  call. With every tile out the stage says All Participants Are Popped
  Out.
- Participants whose speaking permission Discord denies show a red blocked
  microphone. The local microphone control shows the restriction in both
  the account panel and the call stage.
- The controls under the stage, in this order: mute and
  deafen (each with its device menu), the camera, Go Live, the soundboard,
  and leave. The mute and deafen glyphs draw their strike-through as
  their state changes, both here and on the account panel.
- The device menus (`popups/device.rs`), the same in a call and from the
  account panel out of one: Input or Output Device, which names the one in
  use (the system's own as "Default (its name)", one chosen that went away
  as not connected) and opens the list beside the menu, or under the row on
  a phone; on the input side Input Profile, once a Discord account is linked
  (`popups/input_profile.rs`), a name for what Voice & Video is set to:
  Voice Isolation (DeepFilterNet), Studio (the microphone raw) or Custom,
  anything else, which opens Voice & Video; the volume, which plays while
  it's dragged and is kept in `layout.toml` when let go; and Voice Settings.
  In a call the input side adds the microphone's level, measured only while
  the menu shows, and the noise suppression kind, one card split
  into segments. Out of a call nothing listens to the microphone. Escape
  closes an open list before the menu. Right-clicking deafen
  opens the output menu, as Discord's does, and right-clicking the
  soundboard button opens Discord's Soundboard volume slider on its own.
- The soundboard lists each server's sounds under its name, with a search
  field over them once there are twelve or more.
- Go Live's menu lists what to share: screen and
  window previews two to a row, the system dialog where supported and the
  available cameras, which scroll past two rows of previews, or sooner in a
  short window. It opens above the button pressed, the dock's or the
  stage's, once all of that is listed, so it never changes size; until then
  the button is lit, and a press elsewhere or Escape cancels it. With
  nothing to picture it is narrow. The preview
  worker exits when it finishes or the menu closes. Under them, always in
  view, each setting is one line that names what's chosen at its end (Audio,
  Resolution, Frame rate, Bitrate), then, when the CPU encodes, Higher
  quality's checkbox, and the action button. Click a row to open its choices, or point at Resolution,
  Frame rate or Bitrate. The list opens beside its row with the current choice
  ticked. Like a context submenu, it opens on the
  right or the left, wherever it fits. The menu stays in place and keeps its size.
  One list shows at a time; a choice is taken and its list closes, as it
  does with the pointer on Audio or that checkbox, a source picked, or
  Escape, which closes the menu only after. The audio's list scrolls where many
  windows are open. Source shows the selected screen's dimensions once known.
  Presets of more lines than it has are disabled. A saved one of more
  falls back to Source for the current stream. To share text, choose
  Source and set Frame rate to 5 fps. This keeps the original resolution
  up to 4K while sending fewer frames. Under the presets a field takes any
  other frame rate, as it's typed; in a live stream's Stream
  Quality, with Enter (`frame_rate.rs` of the kit).
  Bitrate (Lean, Balanced or Sharp) is the most a Discord stream may take
  ([Go Live](../discord/go-live.md)); a stream already live keeps its own.
  "Higher quality" is x264's: the menu shows it off Linux with "Encode
  streams with the GPU" off ([Voice & Video](settings.md)). The GPU's encoders
  have one setting.
  Click Audio to open or close its choices. The audio chosen is the call's at once
  and is kept for the next start. On Linux the menu lists applications playing
  through PulseAudio or PipeWire's PulseAudio server when the menu opens.
  Open the menu again after starting playback to refresh the list. If the
  chosen application stops, the stream stays silent until that application
  plays again or you choose another source.
  On Windows an application is kept by its program
  and found again by a window it has as the menu opens, and everything
  is shared while it isn't running
  ([Go Live](../discord/go-live.md)). During a stream, open Stream Quality
  from Stream Settings in the dock or on the stage, from the ellipsis in
  the corner preview, or from your stream tile's context menu. The dock
  shows the stream and source above Voice connected. Stream Settings also
  offers Stop Streaming, Change Stream and Share Stream Audio. Turning
  audio back on restores the last audio source used in this stream, even
  after choosing No audio in Change Stream.
  The selected resolution and frame rate stay marked even if the window
  shrinks below that resolution or a plugin chose a custom frame rate.
  Those values appear as read-only rows. Changes apply to the running
  stream and are remembered for the next share. To share another source,
  pick it in the share menu and select Switch. Audio changes there apply
  immediately. If the system dialog is the only source while switching,
  it opens directly. Escape, a second click, another popup or leaving the
  call cancels a pending source listing.
- The soundboard lists the servers' sounds and the defaults in three even
  columns, each played on a click, with its preview and favourite star
  over its end under the pointer. It opens above the control pressed, the
  dock's or the stage's, as the other popups do.
- Right-click a participant, on the stage, in the dock or under the channel
  in the sidebar, for their menu with User volume over it, and to mute their voice.
  Disable Video replaces their camera with their avatar and leaves their
  screen share alone. Icebreak remembers this choice per person across
  restarts. On Discord it requests zero camera quality. On Matrix it asks
  LiveKit to pause camera delivery and keeps the subscription for quick resume.
  Their own menu's rows (Profile, Mention, Message, the friend choices and
  the rest) are with them, in Discord's order. Mute Soundboard
  silences their soundboard separately. Move to lists available channels.
  Server mute, Server deafen and Disconnect appear directly below when
  permitted. Your own menu offers mute and deafen.
- Right-click a stream to watch it, stop watching or pop it out. Your
  own stream offers Stop sharing and Stream Quality. Someone else's
  stream puts Stream volume first, then User volume for their voice.
  Stream volume sits above
  its mute control in the same menu. Mute Stream
  appears while watching and affects only that stream. Icebreak remembers
  mutes and volumes per person. Both sliders run from 0% to 400% with
  100% in the middle. Drag a slider to hear changes and release
  to save, or select it with Up or Down and adjust with Left or Right.
- The dock (`dock.rs`) at the sidebar's foot, drawn with Icebreak's icons
  as the iced dock was: the signal (its bars by the link's quality, a
  speaker until the call measures it) and the connection's state, then in
  Discord calls noise suppression's noise bars (red while off; it turns back
  on the kind last used) and leave's phone, on one line; under it the
  channel line (underlined under the pointer, which shows the call) and the
  call's time, so that at the default sidebar width neither is cut with an
  ellipsis (the dock test checks it); with Voice & video's switch on
  (`dock_people`, off by default), who else is in the call, up to eight rows
  then "and N more", each a click from their card and a right click from
  their menu (the list is Icebreak's own, not Discord's; see
  `docs/discord/voice.md`); while sharing its state with a stop; one line
  of equal icon buttons, the soundboard, camera, Go Live and streamer mode
  (an eye, lit while it's on), each saying what it does as its tip; an
  error with Dismiss. Mute and deafen, with their device menus, are the
  account card's (`docs/client/navigation.md`). In a
  narrower sidebar the state and the line end in an ellipsis, not the time.
- More Options (…) switches between Grid View and a large tile, opens
  Voice & Video Settings and toggles the local camera tile and the tiles
  of participants without video. Both are shown by default. Hiding those
  tiles only affects this window. Server calls offer Invite to Voice
  where permitted. Discord DM and group DM calls have a Region picker
  that displays Automatic until a region is chosen.
- The connection's details (`details.rs`): once the call measures
  its connection, the dock's signal shows the last ping as its tooltip. A
  click on the signal or the dock's status opens the details above the dock.
  Under the pointer, this account's live stream and the first stream watched
  have a chart button (Stream stats) that opens them on the Stream tab, in
  full screen too.
  Connection shows a graph of the pings of the last five minutes, a line
  across its whole width in the signal's colour with its scale at the left
  (`ping_graph.rs`), the average and
  last ping, the Discord voice server’s name and packet loss, with a note on what
  they do to the sound once the ping reaches 250 ms or the loss passes 10%. Privacy, while the call is end-to-end
  encrypted with someone else in it, the voice privacy code in groups of
  five with Copy; Stream (below); and, while it is, that the call is end-to-end
  encrypted. What they
  show is copied out of the call only while they or the tooltip show, again
  each second. Their words and graph are the core's `call_details`.
- The Stream tab says what a bug report needs about a share or a watched
  stream, and "Copy diagnostics" puts it all on the clipboard as text, in
  English whatever the window speaks; in a short window the rows scroll
  above that button. It holds no name, id, address or
  token: what's captured is its size and "screen", "window", "camera" or
  "test pattern", never a title. A row nothing gave a value isn't listed.
  While this account's screen is live: the encoder and whether the GPU
  runs it, as the worker says; the GPU (Linux's render node with its
  driver or device name, or the card a Windows share captures and encodes
  on while it stays on the card); why a Windows share left the card's
  path; codec, what's captured, size, bitrate sent and aimed for, frames
  not encoded because sending was backed up, keyframes asked for, packets
  sent and resent; while sound is shared, how much of it waits to be
  mixed and how much was dropped since its capture started; and how the
  window gets the share's own preview (the GPU's buffers, or copies).
  While this account watches streams, for the first one: the decoder and
  its GPU, codec, size, bitrate received, packets lost and resent, frames
  dropped, how far the picture is from the sound ("ahead" or "behind",
  Unknown while it can't be known), late pictures skipped since watching
  began, and how the pictures reach the window. An encoder's optional
  settings aren't listed: none is retried without one, so a refused one
  fails the encoder, and another takes over.
  The copied text ends with this computer's memory: whether it's short,
  and once it has been, how often and what was given back the last time.
  The tab lists the same rows from then on ([memory](../memory.md)).
- A DM's call (`dm.rs`) shows above its messages. While a tile is
  large it takes the window's height but 360 px, no more than the tile
  fills and at least 480 px: the stage and controls while in it, else who is
  in it with Join the call, or Accept and Decline while it rings. A call
  ringing in a DM that isn't open shows a card at the window's top, its
  ring round the caller pulsing once a second (drawn
  anew 30 times a second only while it rings), and
  switching calls asks first (Escape cancels, Enter confirms). The DM's
  header starts a call or a video call, its buttons greyed while the call
  can't be joined (Discord offline, another call joining or leaving).
  Settings → Sounds can play files of the user's own for the ring and the
  ringback.
- While the call isn't on screen, the stream watched last, this account's
  screen or a camera stays in a corner of the window (`corner.rs`),
  its title and stop under the pointer; a click returns to the call, a
  drag moves it to the nearest corner. A drag at its grip, the corner of
  it away from the window's, where the pointer takes the shape that
  resizes, makes it larger or smaller, its 16:9 shape kept, as Discord's
  picture in picture: the width follows the pointer across only, 320 px
  at first, from 200 px up to the window's room (where Discord's stops at
  960 px), and settles on the nearest 40 px when let go. The grip takes
  its press before the stop button under it (the picture sat top left). The width is kept in `layout.toml` (`corner_width`), narrowed
  while the window has less room, and its frames are made at it.
- Sounds play as the core says (joining, leaving, muting, someone
  streaming), and a DM's call rings while it's incoming. Push to talk's
  sounds are the window's own: it hears the key through
  `icebreak_core::push_to_talk::changes` only during a push-to-talk call.
- Push to talk and the other keybinds (the root `src/keybinds/`,
  started by `crates/icebreak-rune-settings/src/keybinds/`, which runs with Settings closed): the
  keybinds kept in `layout.toml` are watched through the
  desktop portal's global shortcuts, X11, or `handy-keys` on Windows and macOS, beside the
  window. In a call, unmuted, the last key of a push to talk keybind
  (told by its scan code) types nothing into the composer it would go
  to; every other key types as ever, held or not.

## On a phone

In the compact layout ([rune.md](rune.md#compact-layout)) the call is one
column a thumb can work: the connection's line with noise suppression on top
(`stage_compact::status`), the tiles, and at the bottom round buttons
on one row (mute, deafen, camera, soundboard, More, the plugins' and
Leave), as large as lets them share it, from 44 to 56 px
(`stage_controls::sides`); only a plugin's can wrap onto a second. A tap on
a voice channel opens this page and joins from it (`mobile_joins`), where a
wide window joins and stays on what it shows. Every other button of the call is at least 44 points
each way (`Window::tap`, `Window::tapped`). The device menus, Go Live, the
soundboard, More Options and someone's volumes are sheets from the bottom
(`mobile::bottom_sheet`); the soundboard lists one sound a row there, and the
card beside a sidebar row isn't shown. A DM's call takes six tenths of the
room between the system's bars.

A tile can't pop out, as a phone has no second window, so nothing offers it
or Stay On Top. Neither captures a camera yet, so they offer none, and a DM's
header has no video call. On Android, Go Live shares the screen or one app
([Go Live](../discord/go-live.md#on-android)); iOS has no Go Live yet.

While there's a call that the page doesn't show, a green bar across the top
of the page (`bar.rs`) says what the call is doing, where and for how long,
and a press goes back to it. Home shows the dock instead.

## In the background

A phone's window doesn't run while the screen is locked or another app is in
front, but the call does: its connection and sound are the backend's. What the
system has to show and hold for it is told as the backend reports the call
(`icebreak_protocol::desktop::calls`, `Desktop::calls`), from the task that
carries the backend's events (`call_watch.rs`) rather than by the window, and
the system's side asks the backend itself to mute or leave. That task also
keeps only the newest voice state for the window, so a long call behind a
locked screen doesn't queue one for each time someone spoke.

On Android, from joining until leaving:

- A foreground service of the microphone's type (media playback's where the
  microphone is refused, until it's allowed; the screen's too while that's
  shared) with a call notification: the channel's name, what the
  call is doing, its time, Mute or Unmute, and Hang up; a tap returns to
  Icebreak. Swiping Icebreak from the recent apps leaves the call, as does
  anything else that destroys its activity: the window goes, and without the
  [background connection](background.md) what carries the call goes with it,
  so the activity leaves first and waits until the network has been told.
- The communication audio mode and audio focus. The sound a call opens is
  marked as voice communication (`voice_streams.rs`), so the volume keys
  change the call's volume and the system keeps the mode: Android 12 and
  later drops it within seconds from an app that plays and records only media.
  The phone's own cleaning of the microphone stays off unless the voice
  settings turn it on ([voice](../discord/voice.md)).
  While a phone call rings or
  another use takes the sound for a while, the call is deafened and muted, and
  comes back as it was. Another app that plays for good is left to play beside
  the call.
- The sound goes to a wired headset or Bluetooth where there is one, else to
  the speaker; one plugged in or paired during the call takes it. Where there
  is more than one place to hear it, a button on the call's screen lists them.
  On the earpiece the proximity sensor turns the screen off at the ear.
- A partial wake lock and a Wi-Fi lock. Android 14 and later hold a Wi-Fi
  lock's low latency only with the screen on.

All of it is let go the moment the call ends, and none of it exists outside
one. Where the microphone or notifications are refused, the call's screen says
what that costs.

Messages and ringing calls notify as [the background](background.md) says.
The join and leave sounds wait for the window to come back. iOS has none of
this yet.

## Files

`crates/icebreak-rune-calls/src/call/` draws the call; `crates/icebreak-rune-calls/src/area/calls.rs` holds
its state (`Ui`) and the hooks the window calls: `escape` (a popup closes
with Escape, the person menu and the share-side list first), `sync` (the
dock's clock, the incoming ring and its pulse, the share listing and its
previews, the connection card's stats, the input meter) and `overlays`.

- `dock.rs` is the call's line over the account's card: signal, status,
  room, noise and leave, the soundboard/camera/share/streamer mode icons and, with `dock_people` on,
  the people (eight, then "and N more"). `stage_view.rs` is a voice
  channel's Join or its stage; `tile_view.rs` the tiles, `stage_controls.rs`
  the controls under them (`stage_compact.rs` a phone's status line and
  controls), and `stage_layout.rs` places tiles without a window.
- `popups/` opens above the control that asked for it (`.above(key)`), with
  a backdrop that closes it: the device lists with their volume sliders,
  input level and noise suppression, Go Live (`share.rs` holds its
  state, `share_view.rs` the menu and the side lists, `stream.rs` the live stream's
  settings), the soundboard,
  More Options (grid view, own camera, non-video people, the region) and
  someone's volume, opened by a right click on their row or tile, and
  where a phone's call is heard (`route.rs`).
- `slider.rs` is the volume track (a drag, or the arrow keys once it has the
  focus; 0–400 %, the middle at 100 %). `Slider::line` is the same track with
  its value beside it, for a settings row.
- `details.rs` is the connection card (Connection, Privacy, Stream tabs).
- `dm.rs` shows a DM's call over its messages, the incoming card (a ring
  that pulses while the tone plays) and the switch modal.
- `popout.rs` is what a tile popped out of the stage (a button on each tile)
  shows; `popout_window.rs` is its window: a shared secondary window
  (`Tx::open_shared_window`) keyed `popout/own`, `popout/stream/{id}` or
  `popout/person/{id}`, whose view reads the same `Window` as the main one, so
  it follows the call's frames with no copy. It has the picture, Return to
  Icebreak (closes it) and Stay On Top / Remove From Top (the window's level,
  `WindowHandle::set_always_on_top`). Closing it, however, returns the tile
  to the stage (`on_close`), and the call ending closes it.
- `bar.rs` is a phone's way back to the call from other pages.
- `corner.rs` is the call while it isn't on screen: the stream watched, this
  account's screen or someone's camera in a corner (a click returns to the
  call, a drag to another corner moves it, its grip resizes it and
  `corner_width` in `layout.toml` keeps the width).
- `roster.rs` is the card beside a voice channel's sidebar row, while the
  pointer is on it: who is there, their cameras and LIVE, and how long.
- Rune has no tooltip or icon API, so controls are small buttons carrying
  their words.
