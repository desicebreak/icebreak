# Adding a Discord feature

A Discord feature runs through every layer, from the HTTP call to the
window. Take them in this order, and build and test each layer that
has tests before the next. "List the people you blocked"
(5ebf7bc) and "Leave a group DM" (a5d1904) are small commits that show the
whole path.

1. **Find what Discord does.** The endpoint, payload and gateway event are
   on https://docs.discord.food. What its client shows and sends around
   them (which menu lists it, defaults, dialogs, query flags such as
   `silent`) is only in Discord's web bundle; see the area doc for what
   Icebreak already matches.
2. **The call and the state, in `crates/icebreak-discord-api`.** The request
   goes in `src/api/`, wrapped by a method on `Discord` in
   `src/service/mod.rs`. Anything the UI shows from the gateway is a field of
   `Snapshot` (`crates/icebreak-discord-proto/src/snapshot.rs`), filled by the
   tracker (`src/service/tracker/`), with a test in the tracker's
   `mod tests`. Payload types the call returns go in
   `crates/icebreak-discord-proto`, and voice's transport in
   `crates/icebreak-discord-voice-net`; consumers name each of the three
   crates directly.
3. **The fake.** Give the fake the route, in Discord's shape, and the
   gateway event it dispatches: the route in the function of its area in
   `testing/fake_discord/api/`, its state in the module of its area
   ([the fake's layout](fake.md)). Record what the client sent
   in a list that a `GET /_control/...` route returns (`testing/fake_discord/http/`),
   and describe both in the header comment of `testing/fake_discord.ts`. Then test it in
   `crates/icebreak-discord/tests/fake_server/`, in its area's file and the
   test of its area there,
   and run that test alone, as
   `scripts/test-fake-discord makes_group_dms`.
4. **The command and its answer, in `crates/icebreak-protocol/src/chat/`.**
   Add a variant to the `Command` of its area (`command/room.rs`,
   `people.rs`, `server.rs`...), and an event to the `Event` of its area (`event/room.rs`...) that says whether it
   worked. In `crates/icebreak-discord-text/src/`, `discord_text/commands.rs` passes a command through each module's
   `command` in turn; handle it in the module of its area
   (`discord_text/account.rs`, `people.rs`, `server_settings.rs`...), which
   spawns the call and sends the event.
5. **The app, in `crates/icebreak-app-state` and the `icebreak-app-*` crates.** An `Action` (in
   `crates/icebreak-app-state/src/action/`, in its group's enum when the
   group has one: `place.rs`, `settings.rs`...) for what the person does, state in `AppState` and the
   area's types in `crates/icebreak-app-state/src/state/<area>.rs` for a dialog or list, and the
   handling of the event, in the module of its area as methods of its
   `XActions` or `XQueries` trait, in the area's crate. `icebreak-core`'s
   `application/dispatch/` routes the action and the event to it. A snapshot
   field reaches the app through the account's view: a field of
   `AccountView` that `crates/icebreak-discord-text/src/discord/view.rs`
   fills, sharing it while the snapshot does, and that
   `AppState::show_discord_view` keeps in the Discord account's
   `AccountState` (`state.discord()`); a question about one person or
   place is a `Directory` method the snapshot answers instead.
   Test it in its area's file in core's `application/tests/`, which drive
   `Application` with snapshots, as the session's views of them, and
   actions; `application/tests.rs` has what they share.
6. **A menu item, if it's one.** The variant and which menus offer it are
   in `crates/icebreak-app-conversation/src/rooms/mod.rs`, tested by
   `menus_offer_what_fits_their_conversation_or_server` in
   `application/tests/menus.rs`. In `crates/icebreak-rune-people/src/menu`, a new
   `MenuChoice` needs its group for the lines between groups (`group_of`), its
   label (`label`) and red if it destroys (`danger`), all in `labels.rs`, and
   what it does: `choose_place` in `choose.rs` for a place's menu,
   `choose_person` in `person.rs` for a person's. A person's choice also
   joins `acts` in `person.rs`, or its row shows greyed.
7. **The window, in the `icebreak-rune-*` crates.** A view reads the application's state
   from the `Window` each time it's built, so a field of `AppState` needs no
   copy on the way. What the person does is a handler in a module of the area's
   group crate, which dispatches the action (`Window::dispatch`). A dialog or
   panel that opens over the window is a screen, which
   [Adding a screen](../client/structure.md#adding-a-screen) takes step by
   step. Test it in `crates/icebreak-rune/src/tests/`, which drives the
   window on the application's preview ([Rune](../client/rune.md)).
   `docs/architecture.md` has the path in full; `scripts/ui-session` shows
   it running against the fake.
8. **The docs, in the same commit.** The section of the area doc
   (`docs/discord/*.md`), the status table in [README.md](README.md), and
   the root README's feature list, taking it out of "Not there yet" if it
   was there.

Something the fake's built-in people don't show, such as a blocked person,
can be seeded with `--env` and a file typed by `testing/fake_discord_env.ts`.
