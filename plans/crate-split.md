# Crate split plan (draft, not merged)

This file holds the plan for splitting Icebreak into about 35 crates. It lives only on the draft
PR's branch as a reminder, and is removed by the first commit that starts the split.

## Decisions (agreed 2026-12-20)

1. Core depends on a data-only `icebreak-discord-proto` in phase 1.
2. The window's crates depend on the area crates for queries.
3. Audio stays its own crate, separate from media.
4. About 35 crates, as in §4.
5. Try mold as the linker.
6. The `fast` profile builds workspace crates at opt-level 1, and dependencies at 3.

Skip the before/after timing runs in §7 unless they're wanted later; the split goes ahead without
them.

## When to start

After PR #5 (the Rune window) and PR #7 (TOML and fjall) are on `main`. The rename to Icebreak
(the plan's PR #12) has landed on `main` already. The line counts and module maps below were read
on `feat/rune-window` @ `95ef57813`, before the rename and before the Luau plugin migration;
re-read the plugin crates on `main` before cutting them.

---

# Crate split plan: yapfast → icebreak (design only, nothing in the repo was touched)

Branch read: `feat/rune-window` @ `95ef57813`. Written by the design sub-agent. Crate names are the
post-rename ones (`icebreak-*`); today's names are `yapfast-*`. Line counts come from my scan
(see §1): **"scan lines" = non-test lines with comments stripped, blank lines kept**. Raw non-test
lines are about 1.2× larger (core: 126k scan lines vs the 157k in the brief). Tests are
counted separately.

---------------------------------------------------------------------------------------------------

## 0. TL;DR

1. **Core's tangle is concentrated and fixable.** Of 116 core modules, 31 sit in one cycle
   (`application`, `chat`, `discord_text`, `matrix_chat`, `voice`, `audio_io`, …). I measured
   **31 "upward" module edges** against the proposed layering (§2.1) and each has a known fix. They
   come from only five causes:
   - `chat.rs` mixes the model, the Command/Event protocol, picture decoding and the backend runner.
   - `voice.rs` mixes the voice types and the runner.
   - The Discord id helpers sit in `discord.rs`.
   - Plugin types appear in `chat::Command/Event`.
   - A few media modules reach into plugins and Discord.
2. **`application/` (the real problem).** Use **state types below, behaviour above, behaviour as
   extension traits**:
   - The state crate holds `Application`, `AppState`, `Action`, `Effect` and every per-area state
     struct, with all fields `pub`.
   - Each area crate holds `impl XActions for Application` / `impl XQueries for Application`
     blocks. The method bodies are **unchanged**; only the `impl` header and a generated trait
     signature change.
   - Static dispatch, no generics, zero runtime cost.
   - The one upward call, `Application::dispatch/apply` → every area, goes through a
     function-pointer table installed once at start-up (one indirect call per user action).
   - The area call graph is a knot: 25 of 41 areas are one strongly-connected component. I
     therefore propose **5 area crates plus the assembler**, not 41. Only about 18 call sites
     (§3.4) need cutting.
3. **Crate graph:** ~12k–25k lines per crate at most, ≤ 9 levels deep, and the UI stack and the
   logic stack only meet in the root binary (§4):
   - Foundation: `text`, `model`, `protocol`.
   - Media: `audio`, `media`.
   - Standalone: `themes`, `matrix`.
   - Discord: `discord-{proto, voice-net, api, text, voice}`.
   - App: `app-state`, 4 area crates, `app-plugins`, `core`.
   - Plugins: 4 crates.
   - Window: `rune-kit` plus 8 area crates plus a thin `rune`.
4. **Critical path (expected, to verify with §7):**
   - A core app-area edit goes from `core(157k) → rune(72k) → root` to
     `area(2–9k) → core(5k) → root`. The UI crates are untouched.
   - A Discord service edit goes from `discord → core → rune → root` to
     `discord-api → discord-text → discord facade → root`. Core and the window are untouched
     unless the edit changes `discord-proto`.
   - A window view edit goes from `rune(72k) → root` to `rune-<area>(6–15k) → rune(7k) → root`.
5. **Migration:** four mostly independent lanes (§6) that touch disjoint files:
   - Lane D: Discord crate split, with a facade crate so nothing downstream changes.
   - Lane P: plugin crates split, same trick.
   - Lane C: core, in-crate preparation first (cut the 31 edges inside the one crate), then
     mechanical `git mv` cuts.
   - Lane R: window.
   - `icebreak-themes` is the cheapest first win, since nothing in core depends on it.
   - Land the rename (PR #12) first. Every step ends with `cargo check`, `scripts/check-doc-links`
     and `cargo machete`, and `scripts/check --fast` once per lane.
6. **Two things can eat the gain; measure both first (§7):**
   - The `fast` profile is `inherits = "measure"` → release, opt-level 3, incremental, 256 CGUs.
     Codegen and the final link (115 MB binary, `strip = false`) are in every critical path.
   - Cargo re-runs rustc in every dependent of an edited crate even when the public API didn't
     change. It is cheap when incremental is green, but it is not free. So *depth* costs and
     *width* doesn't, which is why the graph below is wide.

---------------------------------------------------------------------------------------------------

## 1. How the maps were made, and their limits

I wrote a throw-away scanner (bun, since the host has no python; scratchpad
a scratch directory:
`deps.ts`, `show.ts`, `areas.ts`, `layers.ts`, `cut.ts`, `rlayers.ts`, `appendix.ts`).

**Module edges.**
- It reads every `.rs`, drops `#[cfg(test)] mod` blocks and `tests*` files, strips comments, and
  collects `use crate::…`/`use super::…` trees plus inline `crate::a::b` paths.
- It resolves `super::` against the file's module path and collapses to the top-level module. For
  `application/`, `view/`, `area/`, `window/`, `plugins/`, `desktop/`, `keybinds/` and `prefs/` it
  goes one level deeper.
- Counts are *references*, not types, so "27" means 27 path mentions.
- Items living directly in `application.rs` show up as `application`.

**Area-to-area calls inside `application/`.**
- I collected every fn defined in an `impl Application`/`impl AppState` block per area file, then
  counted `.name(` / `Self::name(` / `self.name(` uses in other areas.
- Names defined in more than one place, or shorter than 5 characters, are skipped. This **can miss
  calls and can include false hits**, so treat it as ±20 %.
- Before each move, an agent must re-derive the exact list with the compiler. Moving the file and
  letting `cargo check` list the unresolved names is the ground truth.

**Not measured.**
- Compile times (forbidden: no cargo while others compile). All timing statements are hypotheses
  that §7 turns into numbers.
- Type-level coupling that never shows as a path, e.g. a field whose type is inferred.

The tool should be ported to `scripts/crate-graph` (python3 is in the nix shell) and run as a
check ("no upward edges, no file > 600 lines"). This is migration step 0.

---------------------------------------------------------------------------------------------------

## 2. Module dependency maps

Full tables are in Appendix A (core), B (window), C (Discord), D (plugins). This section is the
reading of them.

### 2.1 yapfast-core

**Size by what the module is** (scan lines, non-test / test):

| Group | Modules | Lines |
|---|---|---:|
| application | `application.rs` 7.2k, `application/*` areas 30.2k, `application/plugins` 9.8k | 47.2k / 5.9k |
| themes | `theme.rs` 1.7k, `themes/` 16.5k | 18.3k / 5.5k |
| Discord text | `discord.rs` 2.1k, `discord_text/` 14.2k, `discord_link`, `discord_network` | 16.5k / 4.7k |
| chat | `chat.rs` (model + protocol + decoders + runner) | 7.1k / 0.4k |
| media | `audio_io`, `stream_*`, `video*`, `camera`, `encode`, `decode`, `noise`, … | 14.4k / 5.9k |
| plugins glue | `plugins.rs` + `plugins/` | 5.0k / 1.8k |
| Matrix | `matrix_*`, `session`, `calls`, `voice_demo`, `experiment` | 4.8k / 2.6k |
| Discord voice | `discord_audio`, `discord_video`, `discord_voice` | 3.1k / 1.0k |
| small value modules | `mention`, `links`, `emoji` 2.4k, `clock`, `i18n`, `network`, … | ~10k |

**What everything depends on** (distinct modules that reference it): `chat` 48,
`application` (its items) 44, `clock` 18, `audio_io` 14, `voice` 13, `discord` 11, `picture` 11,
`network` 10, `camera` 8, `plugins` 7, `session` 7, `sounds` 6, `volume` 6, `i18n` 6, `mention` 5,
`links` 5, `video` 5, `frames` 5. So the would-be model layer is **`chat` (the types in it),
`network`, `picture`/`frames`, the voice *types*, and the small text modules**.

**Cycles** (strongly-connected components of the module graph):
1. A **31-module SCC**: `application`, `application/{plugins, profile_editor, server_settings}`,
   `audio_io`, `camera`, `chat`, `cli`, `clip`, `discord`, `discord_{audio, text, video, voice}`,
   `emoji`, `matrix_{chat, video, voice}`, `network`, `playback`, `plugins`, `ring`, `soundboard`,
   `sounds`, `stream_{audio, worker}`, `video`, `video_player`, `voice`, `voice_{message,
   recorder}`.
2. `clock` ↔ `i18n`, and `theme` ↔ `themes`. Both are harmless: same crate.

**Why the 31-module SCC exists.** There are five causes, all upward references from a low module
to a high one:

| # | Cause | Edges | Fix |
|---|---|---|---|
| a | `chat.rs` holds `run()` (the loop that starts `matrix_chat`, `discord_text`, `discord_link`) | `chat→discord_text` 10, `→matrix_chat` 3, `→discord_link` 1, `→discord` 2 | Move `run`/`Wake`/`connect_discord`/`stop_discord`… (chat.rs 6600–7140, ~0.5k) to the assembler. Services register through a `Backend` trait (§4.5) |
| b | `chat.rs` holds the picture decoders (`decode_picture`, `decode_lottie`, `read_still`, `apng_*`, …; 6007–6600 ≈ 0.55k) | `chat→lottie` 4, `→video` 3, `→frames` 1; and `video/clip/…→chat::{Picture, decode_picture, fit}` | Decoders move to `icebreak-media`; the `Picture`/`Pixels`/`Animation` *types* stay in model |
| c | `voice.rs` holds both the types (`Phase`, `Device`, `Participant`, `State`, `StreamAudio`, `PlaybackApp`, `Resolution`, `LinkStats`…) and the runner that picks `matrix_voice`/`discord_voice` | `audio_io→voice` 17, `camera→voice`, `call_details→voice` 4, `stream_*→voice`, `voice→discord_voice/matrix_voice/session/discord` | Types → model; `list_devices` (`voice/listing.rs`, 80 lines) → audio; runner → assembler behind a `VoiceBackend` trait |
| d | Discord id helpers live in `discord.rs`: `PREFIX`, `DM_GUILD`, `room_id`, `parse_room`, `server_id`, `sender_user`, `item_order` | `network→discord`, `chat→discord::item_order`, `emoji/card→discord` 2, `plugins/{world, dress}→discord` 9 | New `ids.rs` in model (~0.25k) |
| e | Plugin types inside the protocol: `Command::More(plugins::bridge::more_calls::MoreCall)`, `Event::PluginSlot(plugins::slots::Output)`, `Event::PluginRate(rates::Note)`, `Event::Plugin(application::plugins::News)`; `discord_text` also calls `application::plugins::{News, envelope, message_view}` (11) | `chat→plugins` 3, `chat→application/plugins` 1, `discord_text→application/plugins` 11, `plugins→application/plugins` 3 | Extract those four types (+ `envelope`, `message_view`) into a small `icebreak-plugin-types` crate below the protocol (size to be measured, expect ≤ 1.5k) |

**The complete list of upward edges** under the layering of §4. Everything else in the module graph
already points downward. "Fix" numbers refer to the table above.

| Edge | Count | Fix |
|---|---:|---|
| `model/chat → discord_text, matrix_chat, discord_link, discord` | 16 | a |
| `model/chat → lottie, video, voice, frames` | 10 | b, c |
| `model/chat → plugins, application/plugins, application` | 5 | e; doc links and `MEMBERS_CHUNK` const (chat.rs:4436) → move const to protocol |
| `model/network → discord`; `model/emoji → application, discord` | 5 | d; `emoji/card.rs` (uses `ChatServer`) moves up to an app crate |
| `model/call_details → voice` | 4 | c (call_details joins model) |
| `model/meter → audio_io`; `model/cli → session, camera`; `model/experiment → calls, session` | 8 | `meter` → audio; `cli` and `experiment` → assembler/matrix |
| `media/voice → matrix_voice, matrix_chat session, discord_voice, discord` | 6 | c |
| `media/sounds → plugins::audio::decoded`; `themes/theme → plugins::ui::unreadable` | 2 | Move the two small fns down (`decoded` into audio; `unreadable` into plugin-ui types) |
| `media/soundboard → discord_audio::Hearing` | 1 | `Hearing` is a mixing struct; move to audio |
| `plugins(glue) → discord` 9, `→ application/plugins` 3 | 12 | d; the 3 are plugin-news types (e) |
| `discord_text → application/plugins` | 11 | e |
| `application → application/plugins` 15, `application/slash → plugins` 1 | 16 | Layering (app-plugins above the area crates, root calls it); `slash` via hook |

### 2.2 `chat.rs` anatomy (7.1k scan lines; 199 pub types)

| Lines (file) | Contents | Goes to |
|---|---|---|
| 1–3175 | Constants, `ChatRoom`, `ChatServer`, `ChatMember`, `ChatMessage`, `Picture`/`Pixels`/`Animation`/`PixelBuffer`, `Reaction`, `Role`, `Profile`, polls, embeds, `NameStyle`, … and four `From<yapfast_discord::…>` impls | `icebreak-model` (the four `From` impls move to the Discord crate: `impl From<Local> for Foreign` is allowed by the orphan rule) |
| 3175–5100 | Payload types: `VerificationForm`, `GiftPreview`, `Interaction`, `PluginAsk`, `*Action`, `*Form`, `ServerSettingsPage`, `AuditLog`, `RoleDetail`, `ProfileChange`, `MemberChange`, … | `icebreak-protocol` |
| 3465–4340 | `DiscordCommand` (~900 lines) | `icebreak-protocol` |
| 5100–5179 | `Route`, `Command` | `icebreak-protocol` |
| 5179–6007 | `Event` (~830 lines) | `icebreak-protocol` |
| 6007–6600 | `sort_members`, `decode_*`, `read_still`, `decode_svg`, APNG/GIF/WebP delay readers, `fit`, `plain_snippet`, `reply_snippet`, `notification_text`, `can_restore` | decoders → `icebreak-media`; snippets/`sort_members` → model |
| 6600–7140 | `DiscordAccount`, `Notification`, `Alert`, `PluginAlert`, `Wake`, `run`, `connect_discord`, `stop_discord`, `unlink_discord` | types → protocol; loop → core |

Model and protocol are separate crates on purpose. `Command`/`Event` change with every feature;
the model should not (and `media`/`audio` don't need the protocol).

### 2.3 yapfast-rune (71k scan lines; 334 files)

Coarse map: `view/` 57.3k, `area/` 1.6k, `window/` 0.9k, everything else 11.4k.

Shape:
- **`Window` is the hub.** It is referenced by 126 modules. Its ~45 fields are the state structs of
  the view modules (`SettingsUi`, `PickerUi`, `ForumUi`, …). There are 76 `impl Window` blocks
  spread over `view/*`, `area/*`, `plugins/*`, `shortcuts.rs`, …
- **Other hubs:** `look` 87 referrers, `view/kit.rs` 69 (the shared widgets), `pictures` 12,
  `dialogs` 10, `pump` 9, `prefs` 9.
- The raw SCC (69 modules) is entirely "`Window` ↔ views". **Remove `window`, `look`, `view/kit`,
  `prefs*`, `pump`, `client`, `lists`, `pictures`, `dialogs`, `clipboard`, `plugins*`, `area`,
  `desktop*`, `keybinds*`, `updates`, … (treat them as the kit) and the view graph is almost
  acyclic.** The only remaining cycles are:
  - `view/chrome ↔ header ↔ inbox ↔ search_filters` (6.0k, keep in one crate)
  - `view/profile_editor ↔ view/settings` (12.5k, keep together or cut one edge)
  - `signin ↔ signin_matrix`
  - `channels ↔ sidebar_top`
  - `message_extras ↔ timeline`
- **Shared helpers that other views reach into** (to be hoisted into the kit):
  - `view/server_settings::form` (widgets used by the settings, profile, forum, mfa and dialogs
    screens)
  - `view/settings::{theme_look, apply_rings, Section, Tab, show_dialog, sync, SoundsUi, SettingsUi}`
  - `view/chrome::{unreads, bell, emoji_suggest::Suggest, tag_card, dialogs::suppress}`
  - `view/call::dm::ringing`
  - `view/header::close_side_panels`
  - `view/picker::{PickerUi, PickerTab}`
  - `view/profile_{kit, look, tabs}`
  - `view/markdown`
  - `view/uploads`
  - `view/link_tip`
  - Each is 1–5 symbols per consumer.
- The window uses `yapfast_discord` in just 5 non-test places, all through core's re-export.
- Rune's view code calls about **80 distinct read-only `Application` methods** (177 sites):
  `may`, `can_start_threads`, `settings_channels`, `person_choices`, `expression_rules`,
  `discord_nitro`, `forum_posts`, `emoji_sets`, … These queries decide how the UI depends on the
  logic crates (§3.6).

### 2.4 yapfast-discord (55k raw lines; 49k scan)

Three clean layers, found by SCC:
- **Payload and data types**: `ready`(32 referrers), `message`(18), `guild`, `settings`, `embed`,
  `components`, `stickers`, `forum`, `marked`, `notifications`, `unread`, `collectibles`,
  `member_list`, `activity`, `activity_feed`, `scheduled_event`, `server_settings`, `onboarding`,
  `soundboard`, `wishlist`, `widgets`, `invite`, `link`, `gift`, `oauth`, `profile_effect`,
  `connected_apps`, `favorites`, `frecency`, `gifs`, `search`, `mfa`, `event`, `limits`, `stream`,
  `profile`: **15.6k**. `collectibles, components, embed, forum, marked, message, notifications,
  ready, server_settings, stickers` form one 10-module SCC (keep together).
- **Voice transport**: `rtp/`(4.0k) `congestion`, `dave`, `opus`, `ogg_opus`, `voice_qos`,
  `voice_regions`, `call_connection`, `call_stats`, `call_video`, `pool`, `stream_connection`,
  `voice`, `voice_connection`: **9.3k** (`websocket` and `net` are shared with the gateway and go to the types crate). It is a separate 7-module SCC with no edges
  back into gateway/API except `net` and `service::Discord` (`voice.rs`).
- **Gateway, REST, session**: `client`, `net`, `cookies`, `cache`, `token`, `captcha`,
  `remote_auth`, `gateway`, `api`, `spotify`, `game_detection`, `rpc`, `interactions`, `commands`,
  `own_activity`, `plugin_activity`, `service/` (8.0k; `tracker` 2.5k, `session` 1.1k): **24.7k**.
  A 13-module SCC (`api, cache, commands, cookies, game_detection, interactions, own_activity,
  plugin_activity, profile, rpc, service, spotify, token`) lies mostly here. `profile→service:1` is
  the one edge that crosses back into types.
- **Upward edges (7):** `activity→client`, `ready→client`, `profile→service`, voice→`net` ×5,
  `voice→service`. The fix is to put `client` (218), `net` (390), `websocket` (58) in the types
  crate and move `SharedNames`/`Snapshot` (§4.2) out of `service`.

### 2.5 Plugin crates

- **`yapfast-plugin-api`** (14k, serde only): wire types shared with the helper. Stays as is.
- **`yapfast-plugin-host`** (13k): the helper binary. Depends on the api only. Stays as is.
- **`yapfast-plugins`** (47k raw, ~38k scan; `bridge/` 13.9k non-test + 10k tests):
  - `store`-side (manifests, store, registry, permissions, grants, scopes, budget, rates, usage,
    network gate, socket, transport, oauth, files, listen, powerful, uploads, fetch, installing,
    …): 8.7k.
  - `spawn` (the sandbox and process: 2.8k, Windows AppContainer code).
  - UI-side (`ui`, `slots`, `prefs`, `places`, `settings`, `tweaks`, `page`, `marketplace`,
    `bring`, `view`, `safe_mode`): 12.7k.
  - `bridge/` (supervisor + sessions): 13.9k.
  - Layering is clean except: `installing → page` (3), `store → settings` (1), `web_picture → ui`
    (2), `safe_mode → bridge::messages` (2), `view → bridge` (3). `bridge` and `view` are
    mutually dependent, so `view` goes with `bridge`.

---------------------------------------------------------------------------------------------------

## 3. The `application/` problem

### 3.1 What is there

`application.rs` (7.2k scan lines, 7.2k raw) plus `application/` (29.6k + plugins 9.8k):

- **`AppState`** (`application.rs:672`): a ~500-line struct of ~250 fields, with a 0.9k-line
  `impl AppState` (accessors). It is the data the window draws and almost all of what an area
  reads. The `impl Application` that follows is 3.3k lines, of which `dispatch_action` (`:4481`)
  and `apply_event` (`:5857`) are 1.4k each.
- **`Application`** (`:3257`): `state: AppState` plus private bookkeeping: per-account composers,
  `discord: Option<Arc<Snapshot>>`, `discord_index`, `matrix_rooms/servers`, pending forwards,
  plugin state, …
- **`Action`** (`:2086`, ~1.1k lines) and **`Effect`** (`:3182`).
- **41 area files/dirs**, each with its state types (`PollDraft`, `ForumPosts`, …) and an
  `impl Application { … }` doing `use super::*;`. 54 files hold such an impl.
- The central `match` in `dispatch_action` (`:4481`, ~1.4k lines) and `apply_event` (`:5857`,
  ~1.2k lines) call into every area.
- `pub use` of ~400 area types at the top of `application.rs`.

Inherent impls must be in the type's own crate, so **per-area crates need `Application` to be
defined below them** and the areas' behaviour to attach some other way.

### 3.2 Findings that decide the design

1. **What areas use from the root is almost all `AppState`.** Areas call 52 root-defined fns
   (`areas.ts`/`rootfns.ts`). 48 are `AppState` accessors or methods of its small helper types
   (`selected_room`, `message`, `draft`, `conversation_that`, `can_write_in`, `person`, `relation`,
   …, all in the 0.9k-line `impl AppState`); only 4 are on `Application` (`dispatch`, `apply`,
   `start`, `unlocks_emoji`). So the accessors move down with the state, and areas depend
   downward on them. The 2.7k lines of `dispatch_action`/`apply_event` are the only code that must
   see every area, and they go to the assembler.
2. **The area-to-area call graph is a knot.** With the root removed, 25 areas form one SCC. With the
   hubs (`aside, rooms, server, compose, messages`) and `plugins` removed there are still a
   7-module SCC (`channel_settings, commands, interactions, members, places, server_settings,
   slash`) and a 3-module SCC (`forum, header, threads`). **One crate per area would need
   rewriting many calls. Group by coupling instead.**
3. **Cutting the grouped layering costs 18 call sites** (§3.4), plus the root-tier call sites which
   disappear because the root's accessors move into the state crate.
4. **The window calls ~80 `Application` queries** (§2.3).
5. **Private-field access:** areas reach `self.state.x` (pub where the window needs it) and
   `self.private_field` of `Application`. In the state crate every field becomes `pub`; they were
   only private because they shared a module. `pub(super)`/`pub(in crate::application)` methods
   (1,137 `pub(crate|super|in …)` in core overall) become trait methods or `pub`.

### 3.3 Options considered

| Option | Churn | Runtime | Verdict |
|---|---|---|---|
| **A. Extension traits on `Application`, one trait pair per area, state types in a lower crate** | Low: bodies unchanged; header and a generated signature list change; one `use` per caller | None (static dispatch, non-generic) | **Chosen** |
| B. Free functions `fn open_poll_draft(app: &mut Application)` | Medium: rewrite `self.` → `app.` in ~25k lines; every call site changes | None | Rejected: more churn than A, same result |
| C. Per-area state struct owned by the app, `update(&mut AreaState, Action, &World) -> Vec<Effect>` (Elm style) | High: each area must stop touching other state; effects/world views need design | None | Best for *new* areas; not for the migration. Document as the target for new code |
| D. `trait Host { … }` and areas generic over `H: Host` | Low-medium | Monomorphised in the assembler: all codegen happens in the last crate, which defeats the parallelism | Rejected (the generics point from the brief) |
| E. Type-map / `Any` slots in `AppState` | Medium | Dynamic lookups per access | Rejected |
| F. Leave `application/` in one crate, split everything else | None | None | Fallback if A hits a wall. About 55k of core stays; every other win is kept |

### 3.4 The chosen layering for `application/`

```
icebreak-app-state  (types, accessors, Action, Effect, Application struct)          ~16k
        ▲
icebreak-app-conversation  (aside, compose, messages, rooms, server, header, threads, forum,
        │                    new_post, slash, commands, browse, members, interactions, unreads,
        │                    peek, ephemeral, preview, calls, activity_panel, session,
        │                    place_search, onboarding)                              9.3k logic
        ▲
icebreak-app-admin     (server_settings, channel_settings, places, arrange)         5.0k logic
icebreak-app-account   (profiles, profile_editor, mfa, oauth, join, gift,
                        scheduled_event, connected_apps, link_prompts)              2.4k logic
icebreak-app-expressions (gifs, stickers, polls, reactions)                         1.5k logic
        ▲                     (these three are siblings: they compile in parallel)
icebreak-app-plugins   (application/plugins + the core plugins glue: state, world, audio,
        │               dress, identity, presence, recorder, retention, tasks)      ~13k
        ▲
icebreak-core          (dispatch, apply, discord_account sync, runner, voice runner,
                        startup, cli, hook install)                                  ~5k
```

Sizes are scan lines, **logic only** (the `impl Application` lines of each area); the area
*types* sit in `icebreak-app-state` (about 12k of the state crate's 16k: server_settings 6.1k,
conversation 3.0k, plugins 1.7k, account 0.9k, expressions 0.7k; the rest is the `AppState`
struct 0.5k, its accessors 0.9k, `Action` 1.1k, `Effect`/`Application` 0.4k).

**Two more types the state crate needs from below:** `Effect::Sound(crate::sounds::Sound)` and
`AppState::{volume, voice::JoinSound}` name items of the audio modules. Rule: *any type the
`application/` code names moves to `model`; only engines stay in `icebreak-audio`*
(`sounds::Sound` enum, `volume` types, `voice_modules`/`push_to_talk` setting types). Otherwise
`app-state` would depend on a crate with cpal/pulse/df natives, and every audio edit would rebuild
the whole logic stack.

**The call sites that go the wrong way and must be cut** (from `cut.ts`, after moving
`place_search`, `onboarding` to conversation and `places`, `arrange` to admin):

| From → To | Sites | Cut |
|---|---:|---|
| `discord_account` (account sync) → `channel_settings`, `server_settings`, `gifs`, `stickers` ×3, `plugins` | 6 | `discord_account` stays in `icebreak-core` (it is the Discord-snapshot→state sync, run from `apply_event`), so it may call upward |
| `conversation::{messages, rooms}` → `discord_account` 3 | 3 | Move the 3 called fns into `app-state` accessors or `app-conversation` |
| `conversation::{interactions, members, messages, rooms, server}` → `admin::places` | 5 | `places` opens dialogs. Put the five `open_*` calls behind `Effect`/`Action` so they route through `dispatch` (already the pattern), or keep them as a hook |
| `conversation::messages → plugins` 1; `gifs → plugins` 3; `stickers → plugins` 2; `slash → plugins` 1 | 7 | A tap-point table `PluginTaps` (fn pointers) in `Application`, filled by `app-plugins` at start-up; one indirect call per user action |
| `server_settings → stickers` | 1 | Move the one helper into `app-state` |

About 22 sites in total; each is a few lines. Everything that points *down* needs only an `use`.

### 3.5 What an area looks like: `polls`, before and after

**Before** (`application/polls.rs`, `application.rs`)

```rust
// application/polls.rs
use super::*;
use crate::chat::{NewPoll, NewPollAnswer, Permission};

pub const POLL_HOURS: [u32; 7] = [1, 4, 8, 24, 72, 168, 336];
pub struct PollDraft { pub room: String, /* … */ next: u32, /* … */ }
impl PollDraft { fn new(room: String) -> Self { … } pub fn can_post(&self) -> bool { … } fn poll(&self) -> NewPoll { … } }
pub enum PollEdit { … }

impl Application {
    pub fn can_create_polls(&self) -> bool { … self.may(&room.id, Permission::SendPolls) … }
    pub(super) fn open_poll_draft(&mut self) -> Vec<Effect> { … self.state.poll_draft = Some(PollDraft::new(room)); … }
    pub(super) fn edit_poll(&mut self, edit: PollEdit) -> Vec<Effect> { … }
    pub(super) fn post_poll(&mut self) -> Vec<Effect> { … }
    pub(super) fn poll_posted(&mut self, room: String, result: Result<(), String>) { … }
    pub(super) fn vote(&mut self, item: String, answers: Vec<u64>) -> Vec<Effect> { … }
    pub(super) fn ask_end_poll(&mut self, item: String) -> Vec<Effect> { … }
    pub(super) fn end_poll(&mut self) -> Vec<Effect> { … }
}

// application.rs
mod polls;
pub use polls::{ANSWER_LIMIT, DraftAnswer, POLL_ANSWERS, POLL_HOURS, PollDraft, PollEdit, QUESTION_LIMIT};
pub struct AppState { …  pub poll_draft: Option<PollDraft>,  … }
// in dispatch_action:   Action::OpenPollDraft => self.open_poll_draft(),
// in apply_event:       Event::PollPosted { room, result } => self.poll_posted(room, result),
```

**After**

```rust
// icebreak-app-state/src/area/polls.rs      (the types and their pure methods)
pub const POLL_HOURS: [u32; 7] = [1, 4, 8, 24, 72, 168, 336];
pub struct PollDraft { pub room: String, /* … */ pub next: u32, /* … */ }
impl PollDraft { pub fn new(room: String) -> Self { … } pub fn can_post(&self) -> bool { … } pub fn poll(&self) -> NewPoll { … } }
pub enum PollEdit { … }
// icebreak-app-state/src/state/mod.rs
pub struct AppState { …  pub poll_draft: Option<PollDraft>,  … }

// icebreak-app-expressions/src/polls.rs     (the behaviour; bodies byte-for-byte as before)
use icebreak_app_state::prelude::*;                       // Application, AppState, Effect, Command, Network, …
use icebreak_app_state::area::polls::*;

/// Read side. The window imports it; it is the area's public query API.
pub trait PollQueries { fn can_create_polls(&self) -> bool; }

/// Write side, called from `icebreak-core`'s dispatch. Not part of the window's API.
#[doc(hidden)]
pub trait PollActions {
    fn open_poll_draft(&mut self) -> Vec<Effect>;
    fn edit_poll(&mut self, edit: PollEdit) -> Vec<Effect>;
    fn post_poll(&mut self) -> Vec<Effect>;
    fn poll_posted(&mut self, room: String, result: Result<(), String>);
    fn vote(&mut self, item: String, answers: Vec<u64>) -> Vec<Effect>;
    fn ask_end_poll(&mut self, item: String) -> Vec<Effect>;
    fn end_poll(&mut self) -> Vec<Effect>;
}
impl PollQueries for Application { fn can_create_polls(&self) -> bool { /* unchanged */ } }
impl PollActions for Application { /* each fn: unchanged body */ }

// icebreak-core/src/dispatch/expressions.rs  (dispatch_action split by area; each ≤ 600 lines)
use icebreak_app_expressions::prelude::*;
pub(super) fn dispatch(app: &mut Application, action: Action) -> Result<Vec<Effect>, Action> {
    Ok(match action {
        Action::OpenPollDraft => app.open_poll_draft(),
        Action::EditPoll(edit) => app.edit_poll(edit),
        // …
        other => return Err(other),                 // not ours: the next area's dispatcher gets it
    })
}
```

How it is mechanised:
1. Move the *non-`impl Application`* items of each area file into
   `icebreak-app-state/src/area/<area>.rs`, making private fields and constructors `pub`.
2. Rename `impl Application {` to `impl <Area>Actions for Application {`, and the `pub fn`s (those
   with `&self`, called by the window) into `impl <Area>Queries for Application {`. A script
   (a 60-line generator, easy to write with the same scanner) emits the trait signatures from
   the fns.
3. Add `use … ::prelude::*;` to callers.

**Why the bodies don't change:** `self.state.x`, `self.may(..)`, `self.update_sample(..)` still
resolve. The accessors on `AppState` live in the state crate; sibling areas' trait methods are
in scope via `use`.

### 3.6 The hook table, and who calls what

- **`Application::dispatch(Action)` and `apply(Event)`** stay inherent *in the state crate* so every
  existing call site (`client.app.dispatch(..)` in the window, 11 area uses) compiles unchanged.
  They call through a table the assembler installs once:

  ```rust
  // icebreak-app-state
  pub struct Driver {
      pub dispatch: fn(&mut Application, Action) -> Vec<Effect>,
      pub apply: fn(&mut Application, Event) -> Vec<Effect>,
  }
  static DRIVER: OnceLock<Driver> = OnceLock::new();
  pub fn install(driver: Driver) { … }
  impl Application {
      pub fn dispatch(&mut self, a: Action) -> Vec<Effect> { (DRIVER.get().expect("icebreak_core::install()").dispatch)(self, a) }
      pub fn apply(&mut self, e: Event) -> Vec<Effect> { (DRIVER.get().expect(…).apply)(self, e) }
  }
  ```

  Cost: one atomic load and an indirect call per user action or event batch. Tests call
  `icebreak_core::install()` in their helpers.
- **Why not make the window depend on `icebreak-core`?** Then every logic edit would rebuild the
  whole UI stack. With the table the UI crates depend on state, protocol and (for queries) on the
  area crates, **never on the assembler**.
- **The ~80 UI queries.** A query that reads only state (`&self`, no area logic) belongs on
  `AppState` in the state crate. Queries that need area logic stay in `XQueries`, and the UI crate
  that uses them depends on that area crate directly. Expect `app-conversation`,
  `app-expressions` and `app-admin` to be dependencies of the matching UI crates; this costs one
  green re-check, not a rebuild.

### 3.7 `Action`, `Effect`, `AppState` size and churn

- `Action` (1.1k lines), `Effect`, the `AppState` struct (500) and its accessors (0.9k), the
  `impl Application` (3.3k): all must be split to ≤ 600-line files anyway. In the state
  crate that becomes `state/{mod, conversation, voice, discord, …}.rs` (the struct split with
  `#[derive(Default)]` sub-structs *only where the area already isolates the fields*), and
  `action/{conversation, admin, …}.rs` with one `pub enum Action { Conversation(ConversationAction), … }`
  as the long-term shape (not needed for the first cut; nested enums let an area add a variant
  without editing a shared file, but `Action::X` call sites in the window change).
- **First cut:** keep `Action` flat, split the *file* by `impl`-free `#[path]`-free modules:
  Rust can't split an enum across files, so `Action` stays one 1.1k-line file until nested
  per-area enums are introduced. That one file is a **documented exception to the cap**, or take the
  nested-enum step (churn: every `Action::Foo` in the window becomes `Action::Area(AreaAction::Foo)`;
  mechanical, ~900 sites; the window crates could do it in parallel). I recommend the nested step
  *after* the crate cuts, not during them.

### 3.8 The window has the same problem; same answer

`Window` holds ~45 `XUi` state structs defined in view modules, so the view modules cannot be crates
above the type that holds them unless the state structs sit below. Same rule: **`XUi` state structs
and the `Window` struct go into `icebreak-rune-kit`; the view functions and the `impl Window`
blocks go to area crates as free functions or extension traits** (`impl Window` has 76 blocks; most
are view helpers that become free fns or `trait XWindow`). `area/`'s `escape/sync/overlays` hooks
become free functions and a small hook table in the thin `icebreak-rune`.

---------------------------------------------------------------------------------------------------

## 4. Proposed crate graph

### 4.1 Rules checked by `scripts/crate-graph`

- No cycles. No file over 600 lines in a crate when it lands.
- A crate may depend only on crates in a lower row below.
- The UI stack never depends on `icebreak-core` or on `icebreak-discord-{api,text,voice,voice-net}`
  or `icebreak-matrix`.
- Service crates never depend on the app crates.

### 4.2 The graph (rows are layers; arrows go down; same-row crates compile in parallel)

```
 L0  icebreak-text    icebreak-plugin-api(14k)
 L1  icebreak-model    icebreak-plugin-types    icebreak-discord-proto(16.6k)
                       (interim: model → discord-proto. After M3 it is discord-proto → model)
 L2  icebreak-protocol            icebreak-audio          icebreak-media(video, codecs)
 L3  icebreak-app-state   icebreak-themes   icebreak-discord-voice-net(9k)   icebreak-matrix(5k)
 L4  icebreak-app-conversation
 L5  icebreak-app-admin  icebreak-app-account  icebreak-app-expressions    icebreak-discord-api(24.7k)
 L6  icebreak-app-plugins        icebreak-discord-text(16.5k)    icebreak-discord-voice(3k)
 L7  icebreak-core(assembler)    icebreak-discord(facade)

 UI stack, in parallel with the above:
 U1  icebreak-rune-kit    (depends on: app-state, protocol, model, text, rune; not themes, not core)
 U2  icebreak-rune-{settings, server-admin, composer, timeline, calls, people, nav, plugins-ui}
 U3  icebreak-rune        (thin: assembler, desktop, area hooks, tests)
 root `icebreak` binary = rune + core + discord facade + matrix (optional) + plugin-host launcher
```

Depth to the root binary: UI path text→model→protocol→app-state→rune-kit→rune-X→rune→icebreak
(8 hops); logic path …→app-state→conversation→admin→plugins→core→icebreak (9 hops). Most single
edits touch 3–4 of them (§5).

### 4.3 The crates

Sizes are scan lines (non-test / test). "est." means I could not measure the carve exactly.

**Foundation**

| Crate | Contents | Depends on | Lines | Notes |
|---|---|---|---|---|
| `icebreak-text` | `mention`, `links`, `link_host`, `paste_link`, `spoiler`, `blocks`, `inline`, `search_words`, `new_tags`, `clock`, `clock_format`, `i18n` (+ `build.rs` translations), `emoji` (data only; `emoji/card.rs` moves up) | `emojis`, `pulldown-cmark`, `sys-locale`, `psl/idna/icu_properties`, `url` | ~5.8k / 1.4k | Leaf. Changes only with i18n catalogues and markdown rules |
| `icebreak-model` | `chat` types (rooms, servers, members, messages, `Picture/Pixels/Animation`, roles, profiles, polls, embeds, …), `ids.rs` (from `discord.rs`), `network`, voice types (`voice.rs` types + `call_details` + `voice_roster`), `picture`, `frames` types, the neutral Discord types it re-exports today (`Activity`, feed, `CommandIndex`, collectibles; see M3) | `text`, `serde`, `bytemuck` | ~5.2k (est.) / 1.0k | "Small and stable". `RichText` is not a type in the current code; the message body model is `ChatMessage` + `inline/blocks/mention` |
| `icebreak-protocol` | `Command`, `DiscordCommand`, `Event`, payload/form/action types (chat.rs 3175–6007), `Notification`, `Alert`, `Backend`/`VoiceBackend` traits, `Desktop` trait (`desktop.rs`), `keybinds` types, `backend.rs` | `model`, `text`, `plugin-types`, `plugin-api`, `tokio` (channels) | ~3.5k (est.) / 0.4k | Changes with every feature. Everything that talks to a backend depends on it; `audio`/`media`/`themes` do not |
| `icebreak-plugin-types` | `MoreCall`, `slots::Output`, `rates::Note`, `News`, `envelope`, `message_view` closure | `plugin-api`, `model` (for `message_view`: check) | ≤ 1.5k (est.) | The protocol's only plugin dependency |

**Media**

| Crate | Contents | Depends on | Lines | Notes |
|---|---|---|---|---|
| `icebreak-audio` | `audio_io` (cpal, pulse, WASAPI), `stream_audio`, `noise`, `declick`, `dereverb`, `meter`, `leveling`, `volume`, `voice_modules`, `push_to_talk`, `sounds` (engine), `soundboard`, `ring`, `voice_recorder`, `voice_message`, `voice/listing.rs`; the `Sound` enum and the `volume`/`voice_modules`/`push_to_talk` setting types go to `model` | `model` (voice types), `text`, `df`, `nnnoiseless`, `ndarray`, `realfft`, `cpal`, libpulse, `windows` | ~8.4k / 3.1k | Heavy native deps and two vendored crates. Rarely edited |
| `icebreak-media` | `video`, `video_player`, `camera`, `decode`, `encode`, `lottie`, `clip`, `playback`, `stream_worker`, `dominant_colour`, `chat::decode_*` (picture decoders), `native/*.c` + the C part of `build.rs` | `model`, `image`, `gif`, `resvg`, `thorvg-sys`, `x264-src`, `ffmpeg-src`, `webrtc-sys`, `cxx`, `cc` | ~6.5k / 2.7k | The future `HwCodec`/`GpuFrame` home (streaming-crates.md §8). `stream_worker` splits later: runner → media, Discord loops → `discord-voice`. Building the C shims is its own serial cost; keeping it out of core is a win on every core edit |
| `icebreak-themes` | `theme.rs`, `themes/` (check, creator, install, package, remote, …) + `theme_template` build step | `model`, `text`, `audio` (sounds), `plugin-types` (the one `unreadable` fn) | 18.3k / 5.5k | **Nothing in core depends on it today.** First, cheapest extraction |

**Services**

| Crate | Contents | Depends on | Lines | Notes |
|---|---|---|---|---|
| `icebreak-discord-proto` | Payload/data types (§2.4) + `client`, `net`, `websocket`, `limits`, `Snapshot`/`SharedNames` | `model` (after M3), `serde`, `chrono` | ~16.6k / 7.9k | What core's state crate sees of Discord. `Snapshot` is a plain struct: 20 fields of data types, no I/O |
| `icebreak-discord-voice-net` | `rtp/`, `congestion`, `dave`, `opus`, `ogg_opus`, `voice_qos`, `voice_regions`, `call_*`, `pool`, `stream_connection`, `voice`, `voice_connection` | `discord-proto`, `davey`, `webrtc-sys`, `tokio-tungstenite` | ~9.3k / 2.5k | Pure transport, no core. Hardware path later |
| `icebreak-discord-api` | `cache`, `token`, `captcha`, `remote_auth`, `gateway`, `api`, `cookies`, `spotify`, `game_detection`, `rpc`, `interactions`, `commands`, `own_activity`, `plugin_activity`, `service/` | `discord-proto`, `voice-net`, `reqwest`, `rustls`, `keyring`, `rsa`, `aes-gcm`… | ~24.7k / 7.6k | The biggest. Can be split again: `service/` (8k) from REST (3.5k) if the SCC allows |
| `icebreak-discord-text` | `discord.rs` (Index, id wiring), `discord_text/`, `discord_link`, `discord_network`, the `From<discord::…>` impls | `protocol`, `model`, `discord-api`, `discord-proto`, `plugin-types` | ~16.5k / 4.7k | Implements the `Backend` trait for text |
| `icebreak-discord-voice` | `discord_voice`, `discord_audio`, `discord_video`, Discord loops of `stream_worker` | `protocol`, `audio`, `media`, `discord-api`, `discord-voice-net` | ~3.1k / 1.0k | Implements `VoiceBackend` |
| `icebreak-discord` | Facade: `pub use` of the five; `pub fn backend()` | the five | <0.3k | Keeps today's `yapfast_discord::x` paths working during the migration |
| `icebreak-matrix` | `matrix_chat`, `matrix_media`, `matrix_video`, `matrix_voice`, `session`, `calls`, `voice_demo`, `experiment` | `protocol`, `audio`, `media`, `matrix-sdk*`, `livekit`, `matrix-rtc-*` | ~4.8k / 2.6k | Takes `#![recursion_limit = "256"]`, the matrix-sdk futures that need it, and the `matrix` feature |

**App (logic)**

| Crate | Contents | Depends on | Lines | Notes |
|---|---|---|---|---|
| `icebreak-app-state` | `Application`, `AppState` (+ accessors), `Action`, `Effect`, `Driver`/`install`, `PluginTaps`, all area state types, `test-fixtures` | `protocol`, `model`, `text`, `plugin-types`, `plugin-api`, `discord-proto` (interim; see M3) | ~16k / 2.4k | **The one crate whose edits rebuild everything above it.** Adding a field to `AppState` is a wide edit |
| `icebreak-app-conversation` | §3.4 | `app-state` (+ `audio` only if `calls` still names an engine type after the `Sound` move) | ~9.3k logic / 1.9k | The hub knot |
| `icebreak-app-admin` | §3.4 | `app-state`, `app-conversation` | ~5.0k logic / 0.6k | |
| `icebreak-app-account` | §3.4 | `app-state`, `app-conversation` | ~2.4k logic | |
| `icebreak-app-expressions` | §3.4 | `app-state`, `app-conversation` | ~1.5k logic | |
| `icebreak-app-plugins` | `application/plugins` + core `plugins/` | all four app crates, the plugin crates | ~13k / 5.3k | |
| `icebreak-core` | `Application` dispatch/apply (per-area files), `discord_account` sync, backend runner (`chat::run`), voice runner, `startup`, `cli`, `logging`, `runtime`, `install()`, `prelude` facade, `application/tests` | all of the above | ~5k + tests 20k | The assembler. **Thin**, so green re-checks are quick |

**Plugin crates**

| Crate | Contents | Lines | Notes |
|---|---|---|---|
| `icebreak-plugin-api` | unchanged | 14k | wire types |
| `icebreak-plugins-store` | store-side modules (§2.5) | ~8.7k / 3.4k | |
| `icebreak-plugins-spawn` | `spawn/` | 2.8k | Windows AppContainer code, own crate |
| `icebreak-plugins-ui` | ui-side modules | ~12.7k / 4.4k | |
| `icebreak-plugins` | `bridge/` + `view` + facade `lib.rs` | ~14.4k / 0.4k (+ tests ~10k) | keeps today's name so core compiles unchanged |
| `icebreak-plugin-host` | unchanged | 13k | helper binary |

**Window**

| Crate | Contents | Lines (scan) | Notes |
|---|---|---:|---|
| `icebreak-rune-kit` | `Window`, all `XUi` state structs, `Client`, `Pump`, `Prefs`, `Look`, `Lists`, `pictures`, `dialogs`, `clipboard`, `apply`, `view/kit.rs`, the hoisted shared widgets (settings/server-settings `form`, profile kit/look, markdown, uploads, link tip), desktop-around handle types | ~10.6k now; ~13k with the hoisted helpers (est.) | The UI's `app-state`: edits here rebuild all UI crates, so keep it lean |
| `icebreak-rune-settings` | `view/settings` (10.3k), profile editor 2.3k, `status`, `account(s)`, `signin*`, `theme_cli/run`, `area/{settings, themes, profile, titlebar}` | ~15.3k | One crate because of `profile_editor ↔ settings`; second pass can split Voice/Sounds/Theme pages |
| `icebreak-rune-server-admin` | `view/server_settings`, `channel_settings`, `server_dialogs`, `boosts`, `discover`, `servers`, `area/{server_admin, servers}` | ~9.4k | |
| `icebreak-rune-composer` | `chrome`, `header`, `inbox`, `search_filters`, `picker`, `composer_tools`, `commands`, `header_popovers`, `forward`, `aside`, `new_thread`, `poll`, `panels`, `friends_extra`, `area/{chrome, search}` | ~10.4k | `chrome ↔ header ↔ inbox ↔ search_filters` stay together |
| `icebreak-rune-timeline` | `timeline`, `timeline_edges`, `message_*`, `embed`, `attachment`, `actions`, `fold`, `reactions`, `link_dialogs`, `info_cards`, `interactions`, `forum`, `threads`, `conversation`, `onboarding`, `mfa`, `area/messages` | ~7.1k | |
| `icebreak-rune-calls` | `view/call` (5.4k), `call_video`, `voice`, `voice_message`, `playback`, `device_menu`, `area/calls` | ~6.6k | |
| `icebreak-rune-people` | `profile*`, `name_style`, `person_dialog`, `friends`, `requests`, `members`, `menu`, `area/menus` | ~5.8k | |
| `icebreak-rune-nav` | `rail`, `channels`, `sidebar_top`, `switcher`, `new_dm`, `activity`, `browse`, `area/rail` | ~2.2k | |
| `icebreak-rune-plugins-ui` | `plugins/{look, tree, slots, toasts, safe_mode, overlay}` | ~2.2k | |
| `icebreak-rune` | `lib.rs` (`run`, `AppSpec`), `view/mod.rs` (assembles the screens), `area/` hooks, `window` poll/key glue, `desktop*`, `tray`, `notify`, `instance`, `autostart`, `updates`, `away`, `idle`, `crash_dialog`, `tests/` (8.7k) | ~7k | Thin. A desktop edit costs ≈ this crate |
| `icebreak` (root) | unchanged: `main`, `update`, `icon`, `desktop`, … | 2.7k–8k | |
| `icebreak-mobile` | unchanged; depends on `core`, `rune` | | |

**Cross-crate edges the window split must fix** (from `rlayers.ts`): about 80 inter-UI-crate
references remain after hoisting: `view/settings`, `view/server_settings`, `view/chrome`,
`view/call`, `view/header`, `view/picker`, `plugins/look → view/menu`. All are handled by moving
the symbol into the kit (a 1–5 symbol list per consumer), except the mutually-dependent groups
that stay together.

### 4.4 `pub(crate)` → `pub`, and keeping the surface tidy

- **How much.** `pub(crate|super|in …)`: 1,137 in core. Hot spots: `stream_audio/player.rs` 64,
  `discord_text/open_channel.rs` 63, `application/plugins/events.rs` 34, `rooms`/`messages`/
  `compose` 33 each, `discord_text/channels.rs` 28, `render.rs` 27, `places` 25, `profiles` 24,
  `discord_account` 24, `threads` 22. In rune: not measured; expect ~500.
- **How to find them.** Move the module, run `cargo check -p <crate>`, widen exactly what the
  compiler names (E0603/E0624). Do not sed-widen everything: unused-visible items hide dead code.
- **Tidy surface:**
  - Everything shared only between workspace crates is `pub` + `#[doc(hidden)]`, or lives in
    `pub mod internals`.
  - Each crate has `pub mod prelude` re-exporting what its *consumers* import (the extension
    traits, the main types). Consumers write `use icebreak_app_expressions::prelude::*;`.
  - Action-side traits are `#[doc(hidden)]`, query-side traits are documented.
  - `icebreak-core` stays the public facade (`pub use`s of the old module paths:
    `chat`, `application`, `voice`, …). This lets the window and mobile compile unchanged while
    the lanes land. A late mechanical step re-targets imports to the real crates, since the UI
    must not depend on `core` (§3.6).
  - The crates have `publish = false`, so a wide `pub` is not an API commitment. Add the workspace
    lint `unreachable_pub = "warn"` to the lower crates only if the owner wants it.

### 4.5 Services plug in through traits, once

In protocol:

```rust
pub trait Backend: Send {                       // text: one per service (Discord, Matrix, later Fluxer)
    fn start(&mut self, events: UnboundedSender<Event>) -> …;
    fn handle(&mut self, command: Command, …) -> Handled;   // Handled::{Yes, NotMine(Command)}
    fn stop(&mut self);
}
pub trait VoiceBackend { /* join, leave, devices, stats */ }
```

`icebreak-core::run(backends: Vec<Box<dyn Backend>>)` replaces the hard-wired `matrix_chat::open` +
`discord_text::Chat::start` of `chat::run`. One virtual call per command (human-rate); no cost.
The root crate builds the vector from Cargo features: `discord` → `icebreak_discord::backend()`,
`matrix` → `icebreak_matrix::backend()`, later `fluxer`. **Core's Cargo features disappear.** Today's
~900 `cfg(feature)` sites in core (`application.rs` 127, `discord.rs` 85, `chat.rs` 82) go with
them, except `test-fixtures`.

**Decision D1 for the owner: the Discord `Snapshot`.** `Application` holds
`Option<Arc<Snapshot>>` and `discord::Index`, and about 25 places read it (`servers` 25, `account`
12, `names` 7, `user_id`, `privacy`, `status`, `friends`, `favorites`, …). To reach "chat-service
independent":
- *Phase 1 (this plan):* core depends on `icebreak-discord-proto` (data only: no HTTP, no
  WebSocket, no keyring). Core stays free of every networking dependency.
- *Phase 2 (later, with the owner):* an `AccountDirectory` trait in `protocol` that the Discord and
  Matrix crates fill, then `app-state` stops naming `Snapshot`. About 30 read sites; its design
  needs the Fluxer shape to be known.

**Decision D2: the model re-exports Discord types.** `chat.rs` re-exports `Activity`, `ActivityButton`,
`FeedEntry`, `CommandIndex`, the connected-apps types (in cfg-gated `pub use yapfast_discord::…`) and
converts `collectibles::{Style, Nameplate}`, `profile_effect::Effect`, `profile::FrameLayer`. These
are data. Interim: `model → discord-proto`. Target step **M3** moves those type definitions (about
2.3k lines: `activity` 1.1k, `activity_feed`, `commands::CommandIndex`, `connected_apps`,
`collectibles`, `profile_effect`, `FrameLayer`) down into `model`, with `discord-proto` depending
on `model`. Until M3, a Discord payload edit rebuilds `model` and everything above it.

### 4.6 Generic-heavy code and monomorphisation

- Extension traits on one concrete type, no generics, so nothing is instantiated downstream.
  **Don't** make area crates generic over a `Host` (option D): all codegen would land in the
  assembler.
- `impl Fn`/`impl FnOnce` parameters in shared helpers (e.g. `update_sample(.., f: impl FnOnce(..))`)
  are instantiated in the caller's crate: fine and unavoidable, but in the *state* crate's hot
  accessors prefer `&mut dyn FnMut` where the call isn't per-frame, so state doesn't carry
  instantiations that every area re-instantiates.
- `#[inline]` across crates: `fast` has `lto = "off"`, so cross-crate inlining only happens for
  generics and `#[inline]` fns. Keep it off big functions; put it on tiny accessors in state/model.
- `serde` derives (`Serialize/Deserialize` expansions) are codegen-heavy; they stay in the crate
  that defines the type (model, discord-proto, plugin-api).
- Rune's `El`/`Cx<Window>` builder closures instantiate generics in the view crate that builds
  them. That is a reason to *split* the view crates, not to fear it.
- `matrix-sdk` encrypted-event futures need `recursion_limit = "256"`: confined to
  `icebreak-matrix`; the rest of the workspace compiles with the default limit.
- `fast` is opt-level 3, so `-Zshare-generics` is off by default; duplicate monomorphisations
  across crates are the price of splitting. Measure `rune` + 8 view crates before and after.

### 4.7 Build scripts and native code

`yapfast-core/build.rs` does three unrelated jobs, each moves with its owner: C shims
(`native/*.c`, `camera.cc`, libyuv/ffmpeg/webrtc headers) → `icebreak-media`; translations
(`build/translations.rs`, `i18n` catalogues) → `icebreak-text`; `theme_template` (OUT_DIR
`theme_template.rs`) → `icebreak-themes`. After the split, core has no build script, and a
`.po` or C edit no longer invalidates core.

### 4.8 Tests

- `application/tests/*` (about 20k lines) exercise the whole app on the preview. They stay in
  `icebreak-core`; each area's own inline `#[cfg(test)] mod tests` moves with its crate when it
  doesn't need `dispatch`, and joins `icebreak-core/src/tests/` when it does. The
  `test-fixtures` feature stays on `app-state`.
- Don't make a dev-dependency back from an area crate to `core`: a dev-dep cycle compiles the area
  crate twice with incompatible types.
- `yapfast-rune/src/tests/` (8.7k) stays in `icebreak-rune`, because they use the whole window. Each
  UI area crate has no headless tests of its own; the tests run `cargo test -p icebreak-rune`,
  which links everything. Its link time is the cost of testing a view.

---------------------------------------------------------------------------------------------------

## 5. Critical paths: crates that recompile on a typical edit

Notation: `X(size)` = crate X, lines in thousands (scan). *Green* = rustc runs but incremental
reuse finds almost nothing changed (cost ~ proportional to crate size for loading the dep-graph,
plus a floor). *Red* = the crate with the edit. `link` = the final binary link.

| Edit | Now | After |
|---|---|---|
| **Core app-area logic** (e.g. `application/polls.rs`, body change) | **red** `core(157k raw)` → green `rune(72k)` → green `root(8k)` → link. Also `yapfast-mobile` if built | **red** `app-expressions(1.5k)` → green `core(5k)` → green `icebreak(root)` → link. UI crates untouched; **`rune` untouched** unless the edit changes a signature the UI calls (then only that UI area crate + `rune`) |
| **Core app-area, new `pub` signature** the window calls | same chain as above | red `app-expressions` → green `core`; green the UI crate that imports it (`rune-composer`) → green `rune` → root → link |
| **New field in `AppState` or new `Action` variant** (the wide edit) | red core → green rune → root | red `app-state(18k)` → green × 5 area crates (parallel) → green `app-plugins` → `core`; **and** `rune-kit` → 8 UI crates (parallel) → `rune` → root. Wide: 15 crates, 5–6 serial hops, each hop small. **This edit may get no faster; it is the one to try to make rarer** (nested per-area `Action` enums, area-owned sub-states) |
| **Core chat protocol** (`Command`/`Event`) | red core → rune → root | red `protocol(3.5k)` → state/audio-free: `app-state` → …; `discord-text`, `matrix` (parallel) → UI as above. Wide like the previous row, but less than today's single 157k hop |
| **Model type** (`ChatMessage` field) | same | everything above `model`. Rare by design |
| **Discord service file** (`service/tracker.rs`) | red `discord(70k raw)` → green `core(157k)` → green `rune(72k)` → root → link: the three largest crates in series | red `discord-api(24.7k)` → green `discord-text(16.5k)` ‖ `discord-voice(3k)` → `icebreak-discord`(facade) → root → link. **No core, no window.** If the edit changes `discord-proto` (a payload struct): `proto(16.6k)` → `{voice-net, api}` → `{text, voice}` → facade, and, via `model → proto`/`app-state → proto` (interim), everything. M3 removes the `model` leg |
| **Discord voice transport** (`rtp/pace.rs`) | `discord` → core → rune → root | red `voice-net(9.3k)` → green `{discord-api, discord-voice}` → facade → root → link |
| **`discord_text/*.rs`** (the text glue, today in core) | red core(157k) → rune → root | red `discord-text(16.5k)` → facade → root → link |
| **Matrix** | red core → rune → root (with `--features matrix`) | red `matrix(5k)` → root → link |
| **Themes** (`themes/creator/*.rs`) | red core(157k) → green rune → root | red `themes(18k)` → green `rune-settings` (the only UI crate that should use it; keep `Look`/`theme_look` data in the kit so `kit` doesn't depend on `themes`) → green `rune` → root → link |
| **Audio engine** (`audio_io/pulse.rs`) | red core(157k) → green rune → root | red `audio(8.4k)` → green `{discord-voice, matrix, themes}` → `icebreak-discord`/root → link. App crates are untouched because the types they name live in `model` (§3.4) |
| **Window view** (`view/settings/voice/*.rs`) | red `rune(72k)` → green root → link | red `rune-settings(15k)` → green `rune(7k)` → green root → link |
| **Window kit** (`Window`, `Look`, `prefs`) | red rune | red `rune-kit(11–13k)` → 8 UI crates (parallel) → `rune` → root |
| **Desktop glue** (`tray.rs`) | red rune(72k) | red `rune(7k)` → root |
| **Plugin bridge** (`bridge/session_calls.rs`) | red `plugins(47k raw)` → green core → rune → root | red `icebreak-plugins(14k)` → green `app-plugins` → `core` → root. UI: none (it uses `plugins-ui`, not the bridge) |
| **Plugin UI** (`slots.rs`) | red plugins → core → rune → root | red `plugins-ui(12.7k)` → `{plugins, plugin-types?, app-plugins, rune-plugins-ui}` → … |

Honest caveats:
- Because the assembler and the root binary link in every path, the **floor** is `link + root`.
  The split only helps while the removed work was bigger than that. Measure the link time
  first (§7); with `strip = false` and `opt-level = 3` the final link is likely seconds
  (try `-C link-arg=-fuse-ld=mold` or lld in a separate experiment, it is orthogonal and
  applies to every row).
- *Green* rebuilds scale with crate size. A flat `rune` with 8 UI crates pays 8 small green re-checks
  after a kit edit, not one large one. The split wins on **red** work, not green work. If §7's
  baseline shows green re-checks dominate (cargo timing shows rustc for a large crate spending
  most of its time in incremental load), the answer is to keep crates smaller, not to merge them.
- The cold build is the other beneficiary: today the `yapfast-core` front-end is one serial
  stretch of the critical path while 27 other cores idle (build machine: 28 threads). After the
  split the graph is wide.

---------------------------------------------------------------------------------------------------

## 6. Migration order

### 6.0 Ground rules

- **Land the rename first** (PR #12 → `main`; it should merge after PR #10). New crates are
  `icebreak-*` from the start; do not create `yapfast-*` crates. Any branch started before the
  rename merges runs `scripts/rename-to-icebreak` again before merging (see
  `docs/legacy.md`), and the crates created by this plan already use the new names, so the script
  has nothing to rewrite in them.
- **Start every lane from `origin/main` after `git fetch`** and run `scripts/warm-worktree` in each
  worktree.
- **Moves keep history:** `git mv` first (rename detection needs ≥ 50 % similarity, so don't edit
  while moving), a second commit for the import and visibility fixes, a third for splitting files over
  600 lines. Never mix them.
- **Facades keep every step green:** the old crate/module path keeps resolving through a `pub use`
  until the consumers are re-targeted. The facade is deleted in the last step per lane.
- **Compiles are serial.** One compile-capable agent per machine at a time; wrap cargo in
  `flock /tmp/icebreak-cargo.lock …` for every agent. The last time compiles ran together the
  machine ran out of memory. Editing agents can work in parallel; they queue for `cargo check`.
- **Per-step checks:** `cargo check --locked --profile fast -p <touched crates>` and
  `cargo test --locked --profile fast -p <touched> <filter>` while working;
  `scripts/check-doc-links` (moved files break links; docs change in the same commit);
  `cargo machete` and `cargo audit` when a `Cargo.toml` changes (every new crate does);
  `scripts/crate-graph --check`; once before a lane's last commit `scripts/check --fast`
  (`--matrix` for steps that move Matrix or code Matrix shares).

### 6.1 Step table

Lanes D, P, T, C, R touch disjoint directories. Workspace `Cargo.toml` (`members`) and `Cargo.lock`
conflict trivially; rebase them mechanically.

| # | Step | Crates touched | Risk | Parallel with | Checks (in addition to the ground rules) |
|---|---|---|---|---|---|
| **0** | **Baseline + tooling.** Port the scanner to `scripts/crate-graph` (`--check`, `--long`, `--symbols`). Run §7 and commit the baseline numbers in `docs/measurements/`. No code change | none | none | all | the script on the current tree |
| **T1** | `icebreak-themes` out of core. `theme.rs`, `themes/`, the `theme_template` build step. Depends on core (for now) | core, themes (new), rune | **Low** (core doesn't use it) | everything | `cargo test -p icebreak-themes`, `scripts/ui-session` smoke of Settings → Theme |
| **D1** | Split the Discord crate into `proto` / `voice-net` / `api` (+ `text`, `voice` later), with `icebreak-discord` as a facade that re-exports the old paths. Fix the 7 upward edges: `client`, `net`, `websocket` → proto; `Snapshot`/`SharedNames` out of `service` into proto; `voice→service::Discord` → trait or move | discord (→ 4 crates) | **Medium** (visibility churn; `service.rs` 5.4k, `message.rs` 4.4k, `api.rs` 3.9k, `ready.rs` 3.4k must be split to ≤ 600 as they move, see cap pass) | T1, P1, C-prep, R-prep | `scripts/test-fake-discord` (full suite, ~30 s), `cargo test -p icebreak-discord-*`, the `bin/` targets |
| **P1** | Split the plugin crates as in §4.3, with `icebreak-plugins` keeping its name and `pub use`ing the others. Cut the 5 side edges (`installing→page` …) | plugins (→ 4 crates) | **Medium** (large `bridge/tests`) | T1, D1, C-prep, R-prep | `scripts/check-plugin-fixtures`, plugin tests, `-p icebreak-plugin-host` |
| **C1** | *In core (one crate)*: `ids.rs` from `discord.rs`; fix `network`, `emoji`, `plugins/{world,dress}`, `chat::item_order` to use it | core | **Low** | D1, P1, R-prep | `cargo test -p icebreak-core ids network emoji` |
| **C2** | *In core*: `voice.rs` → `voice/{types, runner}.rs`; `list_devices` to `audio_io`; `audio_io`, `camera`, `call_details`, `stream_*` import the types only | core | **Low–medium** | C1 (no shared files) | `cargo test -p icebreak-core audio_io voice` |
| **C3** | *In core*: split `chat.rs` → `chat/{model, protocol, decode, runner}.rs` (+ more files for the 600 cap); `Backend`/`VoiceBackend` traits; `run` takes `Vec<Box<dyn Backend>>`; the four `From<yapfast_discord::…>` impls to `discord`; `MEMBERS_CHUNK` and the doc links fixed | core | **Medium–high** (the file everything imports; 48 referrers. Keep `pub use` of every old name in `chat/mod.rs`) | C1, C2 only on different files; do **not** run with C5 | `scripts/check --fast`; `scripts/test-fake-discord` |
| **C4** | *In core + plugins*: extract `icebreak-plugin-types` (`MoreCall`, `slots::Output`, `rates::Note`, `News`, `envelope`, `message_view`); `discord_text` and `chat` import from it | core, plugins, plugin-types (new) | **Medium** | C3 (touches `chat` imports; sequence after) | plugin tests |
| **C5** | *In core*: the small cuts: `sounds→plugins::audio::decoded`; `theme→plugins::ui::unreadable`; `soundboard→Hearing`; `meter`; `cli`; `experiment`; `emoji/card.rs` up to application | core | **Low** | C3 | unit tests of each |
| **C6** | *In core*: application state/logic separation inside `application/`: each area file's non-`impl` items → `application/state/<area>.rs`, `impl` → extension traits (`XActions`/`XQueries`, generated), `application.rs` split into `state/`, `action/`, `dispatch/` (each ≤ 600 lines); all fields `pub`. Still one crate | core | **Medium–high** (the 69k-line move; but mechanical and byte-for-byte) | C1–C5 (different files), but **not** with new feature work in `application/` | `scripts/check --fast`; full core tests; `scripts/test-fake-discord` |
| **C7** | Hook table (`Driver`, `PluginTaps`) replacing the 22 upward call sites (§3.4) | core | **Medium** | after C6 | core tests; preview smoke |
| **X1** | **Cut crates** (mechanical `git mv`, `Cargo.toml`, imports; facade in `icebreak-core`): `icebreak-text` → `icebreak-model` + `icebreak-protocol` + `icebreak-plugin-types` → `icebreak-audio` ‖ `icebreak-media` (C shims and `build.rs`) | core, 6 new crates | **Medium**. Order matters, each cut one commit | after C1–C5; X1a text, X1b model, X1c protocol, X1d audio ‖ X1e media | every cut: `cargo check` workspace, `scripts/check --fast` at the end of X1 |
| **X2** | Move services: `icebreak-matrix`, `icebreak-discord-text`, `icebreak-discord-voice` out of core. The Discord facade now also provides `backend()`; the root builds the backend list | core, matrix, discord-* | **High**: the `Backend` seam is exercised for real. Do it with the full test suite and a live-ish run on the fake | after X1 and D1 | `scripts/test-fake-discord`, `scripts/test-stack up` (Matrix + LiveKit), `scripts/check --fast --matrix` |
| **X3** | `icebreak-app-state` (types + accessors + `Driver`), then area crates in parallel: `app-conversation` first, then `{admin, account, expressions}` ‖, then `app-plugins`; `icebreak-core` keeps dispatch/apply | core → 7 crates | **High** (the biggest move) but mechanical after C6/C7 | after X1/X2 | after each cut: `cargo check`, the area's tests (via `icebreak-core`), `scripts/check --fast` at the end |
| **M3** | Move the neutral Discord data types into model (`Activity`, feed, `CommandIndex`, `connected_apps`, `collectibles` types, `profile_effect`, `FrameLayer`), invert `model → discord-proto` to `discord-proto → model` | model, discord-proto | **Medium** (parse impls stay in proto as `From`/`TryFrom`) | after X2 | `scripts/test-fake-discord` |
| **R1** | *In rune (one crate)*: hoist the shared helpers (§2.3) out of the view modules into `kit/`; move each `XUi` state struct into `kit/ui/<area>.rs`; `area/` hooks become free fns | rune | **Medium** | everything outside rune | `cargo test -p icebreak-rune` (headless), `scripts/ui-session` screenshots of Settings, server settings, calls, composer |
| **R2** | Cut `icebreak-rune-kit` (Window, state structs, Client, Pump, Prefs, Look, widgets) with `icebreak-rune` re-exporting | rune, rune-kit | **Medium** | after R1 | headless tests |
| **R3** | Cut the area crates in parallel: `settings`, `server-admin`, `composer`, `timeline`, `calls`, `people`, `nav`, `plugins-ui`. One agent per crate; they touch disjoint directories | rune → 9 crates | **Medium** (each: `cargo check` for the crate; shared `pub(crate)` → `pub`) | after R2; within R3 all parallel (queue compiles) | per crate: `cargo check -p`, headless tests; at the end `scripts/check --fast`, `scripts/ui-session` smoke |
| **F1** | Re-target imports: the window and mobile import from `model`, `protocol`, `app-state` and the area crates instead of `icebreak-core`; delete the `core` facade. Same for `icebreak-discord`'s old paths | rune*, mobile, root | **Low** (mechanical sed by path map) | after X3, R3 | `cargo check --workspace`; confirm `scripts/crate-graph --check` (no UI → core edge) |
| **F2** | **600-line cap pass**, one agent per crate (the moves above keep long files whole to preserve history). Start with the ones whose split changes the design anyway: `chat.rs`, `application.rs`, `discord_text.rs`, `service.rs`, `message.rs`, `api.rs`, `ready.rs` (done in D1/C3/C6). Then the rest: 189 files over 600 on 2026-12-19 (core 98, discord 40, plugin crates 42, `testing/fake_discord.ts` 10.8k) | all | **Low** each (split by responsibility; no behaviour change) | all crates in parallel | `scripts/crate-graph --long` empty; crate tests |
| **F3** | Docs: `docs/architecture.md`, `docs/client/structure.md`, `docs/building.md`, `AGENTS.md` crate list, per-area docs; the README last (owner's rule) | docs | **Low** | after each lane | `scripts/check-doc-links` |
| **F4** | Final measurement: §7, same commands; put the table in `docs/measurements/` and quote it in the PR | none | none | | |

### 6.2 What to do first

By benefit per risk: **0 (baseline) → T1 (themes, −18k from core in an afternoon) → D1 and P1 (the
two crates already separate from core, in parallel) → C1, C2, C5 (low risk, cut 19 of the 31
edges)** → C3/C4 (the keystone) → C6/C7 → X1…X3 → M3 → R1…R3 → F-steps. Lane R can start right
after step 0, since it does not depend on core.

### 6.3 Risks, in order

1. **C3 (`chat.rs`)** is the highest-traffic file in the repo; every open branch touching `chat::`
   conflicts. Do it quickly, with the `pub use` facade so no other file changes, and tell the
   owner to pause feature branches that edit it (or rebase them with the path map).
2. **X3** is mostly mechanical but huge; it only goes well if C6 turned the area files into a
   `types` / `traits + impls` shape first. Without C6 first, do not start X3.
3. **Hook-table timing:** code that calls `Application::dispatch` before `install()` panics. Tests
   and the preview path must call `icebreak_core::install()`; make `Application::default()` not
   usable without it only in debug builds.
4. **Feature flags:** `plugins` requires `discord` today (documented in core's Cargo.toml). After
   the split the plugin-integration crates depend on `discord-proto`, so the rule becomes a
   build-graph fact; keep a test that builds with `--no-default-features`.
5. **Rune's git dependency** is pinned in 3 crates and must be bumped together (see the comment in
   the Cargo.toml files); with 10 UI crates, put the `rune` dependency in
   `[workspace.dependencies]` first (prerequisite change, trivial, low risk).
6. **Android (`icebreak-mobile`)**: it links core with `default-features = false, features =
   ["discord"]`; after the split it must depend on `discord` and on the UI crates without
   `desktop`. Build it once before declaring X2 or R3 done.

---------------------------------------------------------------------------------------------------

## 7. Measurement (do not run now)

All commands run from the repo root of a clean worktree at the commit under test, in the nix dev
shell, with the `fast` profile, so `incremental = true` and codegen-units = 256 as everyday work
does. Do them on an otherwise idle machine; the box has 28 threads and 31 GB.

### 7.1 One script for before and after

Save as `scripts/measure-edit` (or run from the scratchpad). It makes **a body-only edit**
(typical) and **an interface edit** (adds a `pub fn`) to one file, builds, records wall time and
the `cargo --timings` report, then restores the file. Three runs per case; the first is discarded
(it also rebuilds the state left by the previous case).

```bash
#!/usr/bin/env bash
# usage: measure-edit LABEL FILE [body|pub] [RUNS]
set -euo pipefail
label=$1 file=$2 kind=${3:-body} runs=${4:-3}
out=${OUT:-/tmp/icebreak-timings}/$(git rev-parse --short HEAD)
mkdir -p "$out"
build=(cargo build --locked --profile fast --timings)
cp "$file" "$file.orig"
trap 'mv -f "$file.orig" "$file"' EXIT
probe_body='#[allow(dead_code)] fn __timing_probe_N() -> u32 { N }'
probe_pub='#[allow(dead_code)] pub fn __timing_probe_N() -> u32 { N }'
for n in $(seq 0 "$runs"); do
  cp "$file.orig" "$file"
  case $kind in
    body) printf '\n%s\n' "${probe_body//N/$n}" >>"$file" ;;
    pub)  printf '\n%s\n' "${probe_pub//N/$n}"  >>"$file" ;;
  esac
  start=$(date +%s%N)
  "${build[@]}" >"$out/$label.$kind.$n.log" 2>&1
  end=$(date +%s%N)
  cp target/cargo-timings/cargo-timing.html "$out/$label.$kind.$n.html"
  echo "$label $kind run=$n wall_s=$(( (end - start) / 1000000 ))e-3" | tee -a "$out/summary.txt"
done
```

Run it inside the shell, once per case, **before** (current layout) and **after** (new layout), with
the equivalent file in each:

```bash
cd path/to/icebreak               # a clean worktree at the commit under test
nix develop path:./nix --command bash -c '
  set -e
  cargo build --locked --profile fast --timings >/dev/null 2>&1      # warm, everything built
  # no-op rebuild: the floor (link, root, fingerprints)
  s=$(date +%s%N); cargo build --locked --profile fast --timings >/dev/null 2>&1; e=$(date +%s%N)
  echo "noop wall_ms=$(( (e-s)/1000000 ))" | tee -a "$OUT/summary.txt"
'
```

| Case | Before (file) | After (file) | Kinds |
|---|---|---|---|
| core app area | `crates/yapfast-core/src/application/polls.rs` | `crates/icebreak-app-expressions/src/polls.rs` | `body`, `pub` |
| core hub area | `crates/yapfast-core/src/application/rooms.rs` | `crates/icebreak-app-conversation/src/rooms.rs` | `body` |
| `AppState` (wide) | `crates/yapfast-core/src/application.rs` | `crates/icebreak-app-state/src/state/mod.rs` | `pub` |
| chat protocol | `crates/yapfast-core/src/chat.rs` | `crates/icebreak-protocol/src/event.rs` | `pub` |
| Discord service | `crates/yapfast-discord/src/service/tracker.rs` | `crates/icebreak-discord-api/src/service/tracker.rs` | `body`, `pub` |
| Discord payload | `crates/yapfast-discord/src/ready.rs` | `crates/icebreak-discord-proto/src/ready.rs` | `pub` |
| Discord voice | `crates/yapfast-discord/src/rtp/pace.rs` | `crates/icebreak-discord-voice-net/src/rtp/pace.rs` | `body` |
| Discord text glue | `crates/yapfast-core/src/discord_text/render.rs` | `crates/icebreak-discord-text/src/render.rs` | `body` |
| window view | `crates/yapfast-rune/src/view/settings/about.rs` | `crates/icebreak-rune-settings/src/settings/about.rs` | `body`, `pub` |
| window kit | `crates/yapfast-rune/src/look.rs` | `crates/icebreak-rune-kit/src/look.rs` | `body`, `pub` |
| desktop | `crates/yapfast-rune/src/tray.rs` | `crates/icebreak-rune/src/tray.rs` | `body` |
| plugins bridge | `crates/yapfast-plugins/src/bridge/session_calls.rs` | `crates/icebreak-plugins/src/bridge/session_calls.rs` | `body` |

(`rune/src/view/settings/about.rs` is a guess at a leaf file; use any leaf under the area that
exists. The paths for "after" depend on what the lanes name their files.)

Invocation example:

```bash
nix develop path:./nix --command scripts/measure-edit core-polls crates/yapfast-core/src/application/polls.rs body 3
nix develop path:./nix --command scripts/measure-edit core-polls crates/yapfast-core/src/application/polls.rs pub 3
```

Add `CARGO_INCREMENTAL=0` as a **second set** of runs for "what CI and the nightly build see". The
nightly CI builds on fresh checkouts with cache, and incremental off is the more faithful measure
of front-end cost.

### 7.2 Reading the result

- Each `cargo-timing.html` has the unit table; extract it with a one-liner (bun, outside the
  shell is fine):

  ```bash
  bun -e 'const h=require("fs").readFileSync(process.argv[1],"utf8");
    const m=h.match(/const UNIT_DATA = (\[.*?\]);\n/s); const u=JSON.parse(m[1]);
    u.sort((a,b)=>b.duration-a.duration).slice(0,15).forEach(x=>console.log(x.name.padEnd(30),x.duration.toFixed(1)+"s","start",x.start.toFixed(1)))' file.html
  ```

  and compare the **sum along the dependency chain** (the report's "Concurrency" and per-unit
  start times show it) against the wall time.
- Record for each case: wall seconds, the red crate's rustc seconds, the greens' seconds
  (sum), the final-link unit, and the number of units rebuilt.
- Accept the split for a lane when the **median of 3** red+green time drops for the cases in its
  rows (§5) and no case regresses by more than the noise (~5 %).

### 7.3 Extra baselines worth taking once

```bash
# cold build of the workspace crates only (what warm-worktree leaves): dependencies stay built
nix develop path:./nix --command bash -c '
  cargo clean --profile fast -p yapfast-core -p yapfast-discord -p yapfast-rune -p yapfast-plugins \
      -p yapfast-plugin-api -p yapfast-plugin-host -p yapfast
  cargo build --locked --profile fast --timings'
# link time alone: touch nothing, force a relink
nix develop path:./nix --command bash -c 'rm -f target/fast/yapfast && cargo build --locked --profile fast --timings'
# the three heavy test binaries, which a view edit also pays for
nix develop path:./nix --command cargo test --locked --profile fast -p yapfast-rune --no-run --timings
nix develop path:./nix --command cargo test --locked --profile fast -p yapfast-core --no-run --timings
```

---------------------------------------------------------------------------------------------------

## 8. Open decisions for the owner

1. **D1: `Snapshot` in core (§4.5).** Accept "core depends on `icebreak-discord-proto` (data only)"
   for phase 1?
2. **D2: model re-exports Discord types.** Accept the interim `model → discord-proto` (M3 later)?
3. **Window query dependency.** Should UI crates depend on the area crates for the ~80 queries
   (recommended), or should the queries move into `app-state` (UI depends on state only, but the state
   crate grows by about 2–3k and changes with each query body)?
4. **Nested `Action` enums** after the cuts, to make adding a feature stop touching one shared file
   (§3.7). About 900 call sites in the window change, mechanically.
5. **`icebreak-media` vs `icebreak-audio` naming.** The brief says one `icebreak-media`. I split off
   audio because its native deps (cpal, pulse, df, nnnoiseless) and the video/codec code
   (C shims, ffmpeg, x264) change for unrelated reasons, and the streaming report's `HwCodec` plan
   only touches the second. Merge them if two crates feel like too many; the cost is one 15k crate.
6. **~35 crates.** Cargo's per-crate overhead is small (fingerprinting, one rmeta each), but
   `Cargo.toml` maintenance grows. If the owner wants fewer, merge in this order: `app-account` +
   `app-expressions` into `app-admin`; `rune-nav` + `rune-plugins-ui` into `rune-people`;
   `discord-voice` into `discord-text`. Don't merge `kit`/`state`/`protocol`/`model`.
7. **Linker.** Orthogonal to this plan but in every critical path (§5): ask for an experiment with
   mold/lld on Linux.

---------------------------------------------------------------------------------------------------

## Appendix A. yapfast-core module dependency map

Columns: lines (scan, non-test), test lines, uses (references to other top-level modules, or
`application/<area>` for areas; top 8 by count; the odd capitalised names are items re-exported at
a module's root), and how many other modules reference it. `application/<name>` entries are the
areas; items defined directly in `application.rs` are listed as `application`.

| module | lines | test | uses (module:refs, top 8) | used by |
|---|---:|---:|---|---:|
| `application` | 7228 | 2 | chat:27 plugins:21 application/plugins:15 discord:5 mention:3 network:3 voice:3 emoji:3 | 44 |
| `application/activity_panel` | 167 | 138 | chat:2 application:1 clock:1 | 0 |
| `application/arrange` | 571 | 0 | chat:4 application:1 | 0 |
| `application/aside` | 385 | 0 | application:1 | 0 |
| `application/browse` | 254 | 0 | application:1 | 0 |
| `application/calls` | 418 | 0 | sounds:2 application:1 picture:1 | 0 |
| `application/channel_settings` | 1736 | 125 | chat:15 application:1 | 0 |
| `application/commands` | 470 | 0 | chat:3 application:1 | 0 |
| `application/compose` | 800 | 0 | application:2 clock:2 network:1 chat:1 links:1 | 1 |
| `application/connected_apps` | 218 | 0 | chat:4 application:1 | 0 |
| `application/cosmetics` | 98 | 51 | — | 0 |
| `application/discord_account` | 1195 | 0 | discord_link:3 chat:3 application:2 application/members:1 startup:1 | 0 |
| `application/ephemeral` | 31 | 0 | application:1 | 0 |
| `application/forum` | 494 | 0 | chat:5 application:1 | 0 |
| `application/gifs` | 609 | 0 | chat:4 application:1 | 0 |
| `application/gift` | 130 | 0 | chat:2 application:1 | 0 |
| `application/header` | 372 | 0 | application:1 | 0 |
| `application/interactions` | 1118 | 814 | chat:2 application:1 | 0 |
| `application/join` | 558 | 0 | chat:3 application:1 | 0 |
| `application/link_prompts` | 354 | 0 | application:2 clock:2 chat:1 links:1 | 0 |
| `application/members` | 885 | 614 | chat:7 clock:2 application:1 | 1 |
| `application/messages` | 1151 | 0 | application:1 chat:1 | 0 |
| `application/mfa` | 235 | 0 | chat:2 application:1 | 0 |
| `application/new_post` | 238 | 0 | chat:2 application:1 | 0 |
| `application/oauth` | 193 | 0 | chat:2 application:1 links:1 | 0 |
| `application/onboarding` | 470 | 0 | chat:7 clock:3 application:1 | 0 |
| `application/peek` | 61 | 0 | application:1 chat:1 | 0 |
| `application/place_search` | 578 | 63 | chat:6 application:4 discord:2 network:2 clock:1 | 1 |
| `application/places` | 1498 | 0 | chat:5 application:1 | 0 |
| `application/plugins` | 9838 | 3500 | plugins:149 application:94 chat:72 discord:27 voice:21 clock:10 volume:10 noise:9 | 5 |
| `application/polls` | 314 | 0 | chat:4 clock:2 application:1 | 0 |
| `application/preview` | 295 | 0 | application:1 | 0 |
| `application/profile_editor` | 799 | 0 | chat:12 application:1 | 1 |
| `application/profiles` | 715 | 0 | chat:11 discord:2 application:1 | 0 |
| `application/reactions` | 348 | 0 | chat:4 application:1 | 0 |
| `application/rooms` | 1300 | 0 | chat:2 application:1 clock:1 | 0 |
| `application/scheduled_event` | 123 | 0 | chat:2 application:1 | 0 |
| `application/server` | 455 | 0 | chat:11 application:1 clock:1 | 0 |
| `application/server_settings` | 7325 | 407 | chat:74 application:23 application/profile_editor:4 clock:2 | 1 |
| `application/session` | 160 | 0 | application:1 | 0 |
| `application/slash` | 1252 | 18 | chat:2 plugins:2 application:1 application/plugins:1 | 0 |
| `application/stickers` | 940 | 167 | chat:6 application/place_search:2 clock:2 application:1 | 0 |
| `application/threads` | 759 | 0 | chat:2 application:1 application/compose:1 | 0 |
| `application/unreads` | 102 | 0 | application:1 | 0 |
| `audio_io` | 3301 | 563 | voice:17 sounds:1 | 14 |
| `backend` | 49 | 23 | chat:4 runtime:2 | 0 |
| `blocks` | 363 | 201 | spoiler:2 | 1 |
| `call_details` | 210 | 84 | voice:4 | 0 |
| `calls` | 464 | 0 | session:2 | 2 |
| `camera` | 358 | 86 | picture:3 voice:2 | 8 |
| `chat` | 7115 | 364 | discord_text:10 lottie:4 video:3 plugins:3 matrix_chat:3 network:2 voice:2 mention:2 | 48 |
| `cli` | 187 | 0 | session:2 camera:1 default_directory:1 | 2 |
| `clip` | 325 | 70 | chat:2 | 1 |
| `clock` | 490 | 288 | clock_format:1 | 18 |
| `clock_format` | 163 | 45 | — | 1 |
| `data_directory` | 60 | 30 | — | 0 |
| `declick` | 281 | 76 | — | 1 |
| `decode` | 251 | 92 | picture:2 | 2 |
| `dereverb` | 186 | 81 | — | 1 |
| `desktop` | 269 | 0 | keybinds:3 chat:1 runtime:1 | 0 |
| `discord` | 2083 | 1250 | chat:10 network:1 clock:1 | 11 |
| `discord_audio` | 1333 | 434 | noise:18 push_to_talk:10 audio_io:9 volume:6 voice_modules:6 leveling:4 dereverb:2 | 2 |
| `discord_link` | 148 | 0 | runtime:3 | 2 |
| `discord_network` | 105 | 17 | — | 0 |
| `discord_text` | 14165 | 3401 | chat:213 discord:21 application/plugins:11 clock:10 playback:5 voice_message:5 plugins:4 voice_recorder:4 | 2 |
| `discord_video` | 336 | 83 | encode:3 picture:3 camera:2 decode:1 | 1 |
| `discord_voice` | 1474 | 502 | voice:19 soundboard:7 volume:6 discord_audio:4 stream_worker:3 camera:2 discord_video:2 ring:2 | 1 |
| `dominant_colour` | 206 | 49 | — | 0 |
| `emoji` | 2414 | 185 | chat:5 application:2 discord:2 | 1 |
| `encode` | 566 | 357 | picture:1 | 2 |
| `experiment` | 215 | 21 | calls:1 session:1 test_data_directory:1 | 0 |
| `frames` | 414 | 78 | — | 5 |
| `i18n` | 290 | 187 | clock:2 | 6 |
| `inline` | 290 | 0 | mention:2 blocks:1 links:1 spoiler:1 | 0 |
| `keybinds` | 458 | 174 | — | 1 |
| `layout_file` | 19 | 12 | — | 0 |
| `leveling` | 175 | 109 | volume:1 | 2 |
| `lib` | 206 | 0 | — | 0 |
| `link_host` | 211 | 184 | — | 1 |
| `links` | 423 | 118 | link_host:1 | 5 |
| `logging` | 361 | 121 | — | 2 |
| `lottie` | 180 | 54 | picture:1 | 1 |
| `matrix_chat` | 2182 | 1612 | chat:29 session:2 matrix_media:1 network:1 voice:1 clock:1 | 1 |
| `matrix_media` | 196 | 0 | — | 1 |
| `matrix_video` | 243 | 0 | camera:2 picture:2 | 1 |
| `matrix_voice` | 838 | 970 | voice:12 camera:4 volume:3 push_to_talk:3 matrix_video:2 calls:1 session:1 | 1 |
| `mention` | 399 | 283 | links:2 | 5 |
| `meter` | 110 | 12 | audio_io:3 | 0 |
| `network` | 75 | 23 | discord:1 | 10 |
| `new_tags` | 120 | 46 | — | 0 |
| `noise` | 563 | 426 | declick:3 lifting:1 set_lift:1 lift:1 | 2 |
| `paste_link` | 102 | 115 | — | 0 |
| `picture` | 510 | 174 | — | 11 |
| `playback` | 428 | 163 | stream_worker:5 chat:2 video_player:1 frames:1 | 1 |
| `plugins` | 5024 | 1778 | chat:23 audio_io:13 discord:9 mention:5 voice:4 network:3 application/plugins:3 safe_mode:2 | 7 |
| `push_to_talk` | 171 | 78 | — | 2 |
| `ring` | 204 | 22 | audio_io:3 | 1 |
| `runtime` | 76 | 46 | — | 4 |
| `search_words` | 344 | 97 | — | 0 |
| `session` | 582 | 65 | — | 7 |
| `soundboard` | 486 | 64 | voice:2 discord_audio:1 video:1 video_player:1 audio_io:1 | 4 |
| `sounds` | 588 | 66 | audio_io:4 plugins:1 | 6 |
| `spoiler` | 174 | 39 | — | 3 |
| `startup` | 51 | 0 | — | 2 |
| `stream_audio` | 1147 | 1574 | audio_io:8 voice:7 | 1 |
| `stream_worker` | 2284 | 908 | picture:8 frames:5 voice:5 encode:3 camera:3 decode:2 video_player:2 logging:2 | 4 |
| `theme` | 1709 | 288 | themes:2 token_index:1 plugins:1 | 1 |
| `themes` | 16542 | 5226 | theme:6 sounds:4 soundboard:1 audio_io:1 | 1 |
| `video` | 420 | 280 | chat:7 | 5 |
| `video_player` | 954 | 527 | video:4 stream_worker:2 audio_io:1 frames:1 | 4 |
| `voice` | 953 | 151 | session:2 frames:2 audio_io:2 matrix_voice:2 network:2 picture:1 discord:1 discord_voice:1 | 13 |
| `voice_demo` | 128 | 0 | session:2 test_data_directory:1 | 0 |
| `voice_message` | 537 | 278 | audio_io:2 chat:2 video:1 video_player:1 | 1 |
| `voice_modules` | 119 | 79 | — | 1 |
| `voice_recorder` | 227 | 0 | audio_io:2 chat:1 | 1 |
| `voice_roster` | 50 | 53 | chat:2 | 0 |
| `volume` | 186 | 119 | — | 6 |
| `zoom` | 125 | 55 | — | 0 |

(`application/<area>` rows: "used by" counts the modules that name it; most areas are named only
by `application` itself, i.e. by `dispatch_action`/`apply_event`. Rows whose "uses" column is only
`chat` and `application` are the leaf areas of §3.)

## Appendix B. yapfast-rune module dependency map

Same method; `view/`, `area/`, `window/`, `plugins/`, `desktop/`, `keybinds/`, `prefs/` split one
level. Test code excluded (1.9k lines in `src/`; `src/tests/` is 8.7k more).

| module | lines | test | uses (module:refs, top 8) | used by |
|---|---:|---:|---|---:|
| `activation` | 21 | 0 | — | 4 |
| `appearance` | 66 | 11 | — | 1 |
| `apply` | 321 | 26 | look:1 prefs:1 prefs/applied:1 pump:1 window:1 fonts:1 | 2 |
| `area` | 105 | 0 | window:2 | 14 |
| `area/calls` | 154 | 0 | view/call:7 area:2 window:1 | 0 |
| `area/chrome` | 116 | 0 | view/chrome:7 view/link_dialogs:3 area:2 window:2 view/friends_extra:2 | 0 |
| `area/display` | 257 | 0 | look:4 area:2 theme_run:2 zoom:2 placement:1 window:1 view:1 view/settings:1 | 0 |
| `area/menus` | 72 | 0 | area:2 view/info_cards:2 view/menu:1 window:1 | 0 |
| `area/messages` | 97 | 0 | area:2 view/header_popovers:1 view/media_menu:1 view/message_menu:1 view/reactions:1 window:1 | 0 |
| `area/profile` | 78 | 0 | view/settings:4 area:2 view/accounts:2 view/profile_editor:2 view/profile_full:2 view/status:2 view/device_menu:1 window:1 | 0 |
| `area/rail` | 73 | 0 | area:2 window:2 rail:1 | 0 |
| `area/search` | 157 | 22 | area:2 view/search_filters:1 window:1 | 0 |
| `area/server_admin` | 169 | 0 | area:2 window:2 view/boosts:1 | 0 |
| `area/servers` | 205 | 0 | area:2 view/server_dialogs:1 window:1 view/signin_matrix:1 view/signin:1 pump:1 dialogs:1 | 0 |
| `area/settings` | 74 | 0 | view/settings:5 area:2 window:1 | 0 |
| `area/themes` | 48 | 0 | view/settings:5 area:2 window:2 | 0 |
| `area/titlebar` | 22 | 0 | titlebar:1 | 0 |
| `autostart` | 246 | 86 | window:2 | 0 |
| `autostart_unsupported` | 18 | 0 | window:2 | 0 |
| `away` | 166 | 29 | idle:5 window:2 shell:1 | 2 |
| `client` | 318 | 0 | — | 2 |
| `clipboard` | 169 | 74 | pump:1 view/uploads:1 window:1 | 4 |
| `control_file` | 185 | 43 | look:1 window:1 | 1 |
| `crash_dialog` | 52 | 35 | — | 0 |
| `custom_sounds` | 102 | 20 | — | 4 |
| `desktop` | 557 | 0 | custom_sounds:6 view/settings:4 updates:2 notify:2 activation:1 window:1 appearance:1 tray:1 | 2 |
| `desktop/release` | 65 | 81 | desktop/scheme:4 | 0 |
| `desktop/scheme` | 168 | 15 | window:2 desktop:1 | 1 |
| `dialogs` | 322 | 14 | plugins/files:3 pump:2 view/settings:2 custom_sounds:2 staging:1 view/uploads:1 window:1 clipboard:1 | 10 |
| `fonts` | 95 | 34 | — | 3 |
| `idle` | 68 | 59 | — | 1 |
| `instance` | 69 | 20 | — | 0 |
| `keybinds` | 137 | 0 | pump:1 window:1 | 3 |
| `keybinds/heard` | 125 | 0 | window:2 plugins/keys:2 away:1 | 0 |
| `keybinds/record` | 177 | 31 | window:2 | 0 |
| `lib` | 247 | 12 | client:1 prefs:1 window:1 shell:1 | 0 |
| `links` | 117 | 42 | window:2 notify:1 | 2 |
| `lists` | 66 | 0 | sidebar_rows:1 | 4 |
| `look` | 139 | 21 | prefs/applied:2 | 87 |
| `native` | 134 | 83 | window:2 | 0 |
| `notify` | 173 | 68 | activation:2 | 2 |
| `pictures` | 348 | 25 | lists:1 window:1 view/profile_tabs:1 | 12 |
| `placement` | 125 | 116 | — | 1 |
| `plugins` | 377 | 0 | dialogs:3 window:2 view/settings:2 | 9 |
| `plugins/files` | 113 | 0 | dialogs:1 pump:1 window:1 | 1 |
| `plugins/keys` | 67 | 14 | window:2 | 1 |
| `plugins/look` | 644 | 0 | view/menu:4 plugins:3 window:3 look:1 | 9 |
| `plugins/overlay` | 64 | 0 | look:1 window:1 | 0 |
| `plugins/safe_mode` | 381 | 0 | look:2 view/kit:2 window:1 | 0 |
| `plugins/slots` | 200 | 0 | plugins/tree:2 view/kit:2 look:1 window:1 | 1 |
| `plugins/toasts` | 338 | 0 | view/kit:2 look:1 window:1 plugins/tree:1 | 0 |
| `plugins/tree` | 546 | 0 | look:4 view/kit:2 window:1 | 3 |
| `prefs` | 601 | 0 | custom_sounds:4 voice_prefs:3 see_through:2 | 9 |
| `prefs/applied` | 106 | 57 | prefs:2 see_through:1 | 3 |
| `prefs/more` | 43 | 0 | prefs:3 | 0 |
| `prefs/voice_set` | 114 | 0 | prefs:2 | 0 |
| `pump` | 334 | 16 | view/uploads:2 control_file:2 apply:1 view/settings:1 keybinds:1 | 9 |
| `rail` | 470 | 11 | — | 2 |
| `see_through` | 85 | 56 | window:2 | 2 |
| `shell` | 37 | 0 | — | 3 |
| `shortcuts` | 264 | 50 | view/account:1 view/header:1 view/picker:1 view/settings:1 window:1 view/uploads:1 view/call:1 | 0 |
| `sidebar_rows` | 170 | 0 | lists:2 | 1 |
| `staging` | 80 | 47 | — | 1 |
| `system_clock` | 150 | 0 | — | 2 |
| `theme_cli` | 402 | 102 | — | 0 |
| `theme_run` | 152 | 92 | view/settings:1 | 1 |
| `titlebar` | 106 | 23 | prefs:2 | 3 |
| `tray` | 189 | 60 | activation:2 | 1 |
| `tray_unsupported` | 23 | 0 | activation:2 | 0 |
| `updates` | 260 | 0 | window:2 | 3 |
| `view` | 290 | 0 | plugins/look:1 window:1 | 2 |
| `view/account` | 321 | 0 | view/status:5 view/kit:1 look:1 plugins/look:1 window:1 plugins:1 | 3 |
| `view/accounts` | 239 | 0 | view/kit:4 view/profile_kit:2 view/signin:1 look:1 window:1 | 1 |
| `view/actions` | 295 | 0 | view/kit:3 look:3 view/chrome:3 plugins/look:1 window:1 | 2 |
| `view/activity` | 269 | 0 | view/kit:3 look:1 window:1 | 1 |
| `view/aside` | 208 | 0 | view/kit:4 view/uploads:4 look:3 window:1 clipboard:1 | 0 |
| `view/attachment` | 139 | 0 | view/kit:3 look:2 view/media_menu:2 view/playback:2 pictures:1 window:1 | 2 |
| `view/boosts` | 242 | 15 | view/kit:3 look:3 window:1 | 2 |
| `view/browse` | 241 | 0 | view/kit:4 look:1 window:1 | 0 |
| `view/call` | 5402 | 28 | look:27 view/kit:26 window:20 plugins:2 view/settings:2 | 6 |
| `view/call_video` | 162 | 0 | window:2 | 2 |
| `view/channel_settings` | 1225 | 0 | look:10 view/kit:9 view/server_settings:6 window:4 view:2 view/sheet:1 view/mobile:1 | 1 |
| `view/channels` | 486 | 0 | view/kit:5 view/sidebar_top:3 look:2 lists:1 plugins/look:1 window:1 plugins:1 view/requests:1 | 1 |
| `view/chrome` | 3049 | 15 | view/kit:20 look:15 window:11 view/commands:3 view/picker:3 view/search_filters:2 view/uploads:2 view/inbox:1 | 11 |
| `view/commands` | 247 | 0 | view/kit:6 look:2 window:1 dialogs:1 | 1 |
| `view/composer_tools` | 534 | 0 | view/kit:6 view/picker:3 look:2 window:1 | 2 |
| `view/conversation` | 129 | 0 | view/kit:4 view/forum:2 view/timeline:1 look:1 plugins/look:1 window:1 view/header:1 view/signin_matrix:1 | 0 |
| `view/device_menu` | 114 | 0 | look:1 window:1 | 1 |
| `view/discover` | 265 | 0 | view/kit:5 look:1 window:1 | 1 |
| `view/embed` | 157 | 0 | look:2 view/link_tip:2 view/attachment:1 view/markdown:1 window:1 view/chrome:1 | 1 |
| `view/fold` | 60 | 0 | look:1 window:1 | 1 |
| `view/forum` | 1319 | 0 | view/kit:10 look:7 window:4 pictures:1 view/picker:1 view/leave_ask:1 view/markdown:1 view/server_settings:1 | 2 |
| `view/forward` | 266 | 0 | view/kit:4 look:1 window:1 | 0 |
| `view/friends` | 484 | 0 | view/kit:5 view/friends_extra:4 look:1 window:1 view/requests:1 | 1 |
| `view/friends_extra` | 255 | 0 | view/kit:4 view/chrome:3 look:2 view/settings:2 window:1 | 2 |
| `view/header` | 374 | 0 | view/mobile:2 look:1 window:1 view/chrome:1 | 4 |
| `view/header_popovers` | 348 | 0 | view/kit:6 look:2 window:1 | 1 |
| `view/inbox` | 353 | 0 | view/kit:5 view/chrome:5 look:1 window:1 view/requests:1 | 2 |
| `view/info_cards` | 288 | 0 | view/kit:2 look:2 window:1 | 1 |
| `view/interaction_modals` | 494 | 0 | view/kit:7 look:2 window:1 dialogs:1 | 0 |
| `view/interactions` | 331 | 0 | view/kit:2 look:2 window:1 | 2 |
| `view/kit` | 207 | 0 | look:3 window:1 | 69 |
| `view/leave_ask` | 70 | 0 | view/kit:3 look:2 window:1 | 2 |
| `view/link_dialogs` | 487 | 0 | view/kit:3 view/chrome:1 look:1 window:1 | 1 |
| `view/link_tip` | 177 | 47 | view/kit:3 look:1 window:1 | 3 |
| `view/markdown` | 358 | 38 | look:2 pictures:1 window:1 view/link_tip:1 links:1 | 6 |
| `view/media_menu` | 141 | 0 | look:1 window:1 | 2 |
| `view/members` | 376 | 0 | view/kit:6 look:2 window:1 view/activity:1 view/person_dialog:1 view/menu:1 | 1 |
| `view/menu` | 1849 | 15 | window:7 look:2 view/profile_look:1 view/settings:1 view/profile_actions:1 plugins/look:1 | 3 |
| `view/message_cards` | 312 | 0 | view/kit:3 look:1 window:1 | 1 |
| `view/message_extras` | 268 | 0 | view/kit:3 view/timeline:1 look:1 window:1 | 2 |
| `view/message_menu` | 446 | 0 | view/message_extras:2 view/picker:1 look:1 window:1 | 1 |
| `view/mfa` | 429 | 0 | view/kit:4 look:3 view/server_settings:1 window:1 | 2 |
| `view/mobile` | 264 | 0 | window:6 window/mobile:3 look:2 view/kit:1 view/rail:1 | 5 |
| `view/name_style` | 483 | 0 | look:3 view/kit:2 view/profile_kit:1 view/server_settings:1 fonts:1 window:1 | 1 |
| `view/new_dm` | 151 | 0 | view/kit:5 look:2 window:1 | 0 |
| `view/new_thread` | 193 | 0 | view/kit:4 view/uploads:2 view/leave_ask:1 view/server_settings:1 look:1 window:1 clipboard:1 | 0 |
| `view/onboarding` | 368 | 0 | view/kit:5 look:1 window:1 | 1 |
| `view/panels` | 365 | 0 | view/chrome:5 view/kit:4 view/poll:2 view/markdown:1 look:1 window:1 | 0 |
| `view/person_dialog` | 462 | 0 | view/kit:3 look:2 window:1 | 3 |
| `view/picker` | 1239 | 0 | look:9 view/kit:8 window:4 pictures:3 | 6 |
| `view/playback` | 570 | 0 | view/kit:3 look:3 pictures:1 window:1 | 2 |
| `view/poll` | 392 | 0 | view/kit:3 look:1 window:1 | 2 |
| `view/profile` | 431 | 0 | view/kit:5 view/profile_actions:4 view/profile_tabs:2 look:2 plugins:2 view/profile_look:1 window:1 | 1 |
| `view/profile_actions` | 311 | 0 | view/profile_look:7 view/kit:2 look:1 window:1 view/markdown:1 | 2 |
| `view/profile_editor` | 2257 | 0 | look:15 view/kit:9 window:7 view/name_style:5 view/profile_tabs:5 view/server_settings:4 view/profile_look:4 view/profile_kit:2 | 2 |
| `view/profile_full` | 515 | 0 | view/profile_look:7 view/kit:5 view/profile_tabs:5 look:2 view/profile:1 view/profile_kit:1 view/server_settings:1 window:1 | 1 |
| `view/profile_kit` | 220 | 0 | look:3 view/kit:1 view/server_settings:1 window:1 | 6 |
| `view/profile_look` | 246 | 18 | — | 6 |
| `view/profile_tabs` | 546 | 0 | view/kit:9 view/profile_look:6 look:3 window:1 pictures:1 | 4 |
| `view/qr` | 72 | 0 | — | 1 |
| `view/rail` | 468 | 0 | rail:9 view/kit:5 window:3 look:2 plugins/look:1 | 1 |
| `view/reaction_tip` | 48 | 0 | window:2 | 1 |
| `view/reactions` | 284 | 0 | view/kit:3 look:2 window:1 | 1 |
| `view/requests` | 304 | 0 | view/kit:5 look:1 window:1 | 3 |
| `view/search_filters` | 2199 | 55 | view/kit:9 window:8 look:4 view/chrome:1 view/header:1 | 2 |
| `view/server_dialogs` | 1346 | 0 | view/kit:22 look:9 window:8 view/server_settings:7 pictures:2 pump:2 | 2 |
| `view/server_settings` | 5752 | 0 | view/kit:52 look:39 window:19 dialogs:2 pictures:1 view/person_dialog:1 view/sheet:1 view/mobile:1 | 12 |
| `view/servers` | 242 | 0 | view/kit:2 look:2 window:1 | 1 |
| `view/settings` | 10260 | 0 | view/kit:51 look:36 window:34 prefs:6 view/profile_kit:5 prefs/applied:4 dialogs:3 updates:2 | 15 |
| `view/sheet` | 33 | 0 | look:1 window:1 | 2 |
| `view/sidebar_top` | 217 | 0 | look:2 view/boosts:1 view/channels:1 window:1 | 1 |
| `view/signin` | 326 | 0 | view/kit:4 look:2 window:1 view/signin_matrix:1 | 4 |
| `view/signin_matrix` | 252 | 0 | view/kit:3 look:2 window:1 view/signin:1 | 3 |
| `view/status` | 691 | 0 | view/kit:5 look:3 view/profile_kit:3 window:2 view/server_settings:1 | 3 |
| `view/switcher` | 276 | 0 | view/kit:4 look:1 window:1 | 1 |
| `view/threads` | 124 | 0 | window:2 | 1 |
| `view/timeline` | 341 | 0 | view/chrome:2 view/actions:2 view/embed:2 view/kit:1 view/message_cards:1 view/message_extras:1 view/timeline_edges:1 look:1 | 2 |
| `view/timeline_edges` | 464 | 0 | view/kit:4 look:1 plugins/look:1 window:1 | 1 |
| `view/times` | 32 | 0 | window:2 system_clock:1 | 0 |
| `view/title_bar` | 179 | 0 | view/call:1 view/header:1 look:1 titlebar:1 window:1 | 0 |
| `view/uploads` | 422 | 0 | view/kit:4 look:3 dialogs:2 pictures:1 window:1 | 9 |
| `view/viewer` | 123 | 0 | view/kit:4 look:1 pictures:1 window:1 | 0 |
| `view/voice` | 25 | 0 | view/call:3 window:2 | 2 |
| `view/voice_message` | 145 | 0 | view/kit:3 look:1 window:1 | 1 |
| `voice_prefs` | 182 | 29 | — | 1 |
| `window` | 416 | 0 | pump:4 view/settings:3 desktop:2 apply:2 pictures:2 client:1 lists:1 look:1 | 126 |
| `window/keys` | 247 | 0 | window:2 area:2 | 0 |
| `window/mobile` | 234 | 0 | view/mobile:4 window:2 | 1 |
| `zoom` | 145 | 110 | — | 1 |

## Appendix C. yapfast-discord module dependency map

(`service/`, `rtp/`, `cache/`, `api/`, `game_detection/`, `rpc/` split one level.)

| module | lines | test | uses (module:refs, top 8) | used by |
|---|---:|---:|---|---:|
| `activity` | 673 | 389 | client:1 ready:1 | 6 |
| `activity_feed` | 181 | 115 | message:2 activity:1 | 1 |
| `api` | 3483 | 399 | gifs:8 limits:4 soundboard:3 captcha:2 ready:2 message:2 client:1 mfa:1 | 12 |
| `api/plugin_rest` | 132 | 0 | api:1 | 0 |
| `bin` | 365 | 0 | — | 0 |
| `cache` | 1251 | 396 | gifs:4 message:3 stickers:3 ready:2 service:2 member_list:1 profile:1 unread:1 | 7 |
| `cache/sealed` | 278 | 84 | — | 0 |
| `call_connection` | 1406 | 740 | voice:16 voice_connection:6 call_video:4 call_stats:3 dave:1 opus:1 rtp:1 | 2 |
| `call_stats` | 121 | 41 | voice_connection:2 rtp:1 | 3 |
| `call_video` | 409 | 31 | rtp:5 stream_connection:3 voice_connection:2 | 2 |
| `captcha` | 421 | 185 | net:2 | 3 |
| `client` | 218 | 38 | — | 12 |
| `collectibles` | 153 | 56 | ready:2 | 3 |
| `commands` | 711 | 360 | ready:1 service:1 | 3 |
| `components` | 522 | 247 | message:11 embed:2 | 1 |
| `congestion` | 465 | 474 | rtp:2 | 1 |
| `connected_apps` | 215 | 67 | ready:1 oauth:1 message:1 | 1 |
| `cookies` | 108 | 61 | client:2 cache:1 | 1 |
| `dave` | 486 | 361 | rtp:2 | 2 |
| `embed` | 277 | 219 | message:9 | 2 |
| `event` | 170 | 155 | — | 10 |
| `favorites` | 234 | 107 | settings:8 | 2 |
| `forum` | 214 | 116 | message:1 ready:1 | 3 |
| `frecency` | 246 | 135 | settings:8 | 2 |
| `game_detection` | 681 | 361 | service:3 api:2 client:2 cache:1 | 1 |
| `game_detection/catalog` | 584 | 161 | api:3 | 1 |
| `game_detection/custom_games` | 113 | 16 | — | 0 |
| `game_detection/steam` | 232 | 92 | game_detection/catalog:4 | 0 |
| `gateway` | 1060 | 644 | voice_regions:3 limits:2 client:1 event:1 websocket:1 ready:1 | 5 |
| `gifs` | 264 | 73 | settings:6 | 4 |
| `gift` | 89 | 90 | — | 2 |
| `guild` | 132 | 100 | ready:2 | 1 |
| `interactions` | 350 | 203 | api:3 | 1 |
| `invite` | 176 | 100 | ready:2 | 2 |
| `lib` | 74 | 0 | — | 0 |
| `limits` | 374 | 239 | — | 4 |
| `link` | 219 | 216 | oauth:1 invite:1 gift:1 | 0 |
| `marked` | 210 | 71 | ready:3 notifications:1 | 5 |
| `member_list` | 591 | 275 | activity:4 message:4 collectibles:2 ready:1 | 5 |
| `message` | 2763 | 1641 | collectibles:4 components:2 embed:2 ready:2 stickers:2 marked:1 | 18 |
| `mfa` | 162 | 40 | — | 2 |
| `net` | 390 | 182 | — | 6 |
| `notifications` | 360 | 169 | message:2 | 5 |
| `oauth` | 326 | 123 | ready:2 | 3 |
| `ogg_opus` | 159 | 54 | — | 0 |
| `onboarding` | 292 | 88 | forum:2 | 2 |
| `opus` | 222 | 174 | — | 1 |
| `own_activity` | 147 | 53 | api:1 service:1 game_detection:1 rpc:1 | 3 |
| `plugin_activity` | 180 | 39 | api:2 | 1 |
| `pool` | 208 | 56 | voice_connection:2 | 1 |
| `presence_filter` | 45 | 48 | — | 3 |
| `profile` | 563 | 310 | message:3 widgets:2 wishlist:2 profile_effect:1 ready:1 activity:1 service:1 | 2 |
| `profile_effect` | 116 | 79 | ready:2 | 2 |
| `ready` | 2348 | 1029 | message:6 forum:4 stickers:4 notifications:2 marked:2 server_settings:2 client:1 | 32 |
| `remote_auth` | 265 | 31 | captcha:2 api:1 client:1 ready:1 websocket:1 | 0 |
| `rpc` | 667 | 401 | service:2 api:1 client:1 | 1 |
| `rpc/linux` | 169 | 17 | — | 0 |
| `rpc/windows` | 65 | 242 | — | 0 |
| `rtp` | 95 | 2 | — | 17 |
| `rtp/audio` | 36 | 0 | rtp:1 | 0 |
| `rtp/feedback` | 381 | 0 | rtp:1 | 0 |
| `rtp/pace` | 145 | 0 | rtp:1 | 0 |
| `rtp/packetize` | 513 | 0 | rtp:1 | 0 |
| `rtp/receive` | 404 | 0 | rtp:1 | 0 |
| `rtp/resend` | 271 | 0 | rtp:1 | 0 |
| `rtp/rtcp` | 376 | 0 | rtp:1 | 0 |
| `rtp/timing` | 272 | 0 | rtp:1 | 0 |
| `rtp/transport` | 132 | 0 | rtp:1 | 0 |
| `scheduled_event` | 94 | 57 | — | 2 |
| `search` | 626 | 261 | — | 2 |
| `server_settings` | 615 | 100 | message:3 ready:2 | 3 |
| `service` | 5448 | 0 | api:20 message:14 gifs:14 frecency:8 collectibles:7 onboarding:7 activity:6 notifications:6 | 15 |
| `service/live` | 337 | 108 | server_settings:5 soundboard:4 message:3 service:2 commands:2 frecency:2 event:1 ready:1 | 1 |
| `service/marks` | 139 | 28 | marked:3 ready:2 notifications:1 unread:1 | 1 |
| `service/member_lists` | 551 | 84 | member_list:4 service:2 gateway:2 service/tracker:1 cache:1 event:1 message:1 ready:1 | 2 |
| `service/member_search` | 142 | 0 | service/tracker:2 gateway:2 event:1 | 1 |
| `service/plugin_rest` | 87 | 0 | service:1 presence_filter:1 | 0 |
| `service/publisher` | 63 | 0 | service:1 service/member_lists:1 service/tracker:1 | 1 |
| `service/read_acks` | 84 | 44 | api:3 | 1 |
| `service/session` | 1088 | 133 | service:8 gateway:6 presence_filter:3 client:3 own_activity:3 service/tracker:2 cache:2 message:2 | 0 |
| `service/stream_openings` | 208 | 45 | stream:3 gateway:2 service:1 service/tracker:1 event:1 | 1 |
| `service/tracker` | 2482 | 2098 | service:19 message:6 activity:5 ready:4 member_list:3 onboarding:3 marked:2 settings:2 | 6 |
| `service/voice_join` | 199 | 110 | service:2 service/tracker:1 event:1 gateway:1 | 1 |
| `settings` | 884 | 479 | — | 7 |
| `soundboard` | 342 | 165 | settings:7 ready:1 | 4 |
| `spotify` | 1027 | 603 | api:3 client:1 websocket:1 net:1 | 2 |
| `stickers` | 99 | 66 | ready:1 | 5 |
| `stream` | 94 | 54 | event:1 ready:1 | 4 |
| `stream_connection` | 1588 | 287 | call_connection:6 rtp:5 voice_connection:5 congestion:2 stream:2 call_stats:1 pool:1 net:1 | 1 |
| `token` | 894 | 370 | cache:11 client:10 ready:2 | 2 |
| `unread` | 587 | 263 | message:4 ready:4 notifications:2 event:1 | 4 |
| `voice` | 440 | 71 | call_connection:3 call_video:3 voice_connection:2 call_stats:1 ready:1 rtp:1 service:1 | 3 |
| `voice_connection` | 705 | 211 | rtp:3 net:3 dave:2 voice_qos:2 voice:1 websocket:1 limits:1 | 6 |
| `voice_qos` | 141 | 0 | — | 1 |
| `voice_regions` | 220 | 27 | — | 1 |
| `websocket` | 58 | 0 | net:1 | 4 |
| `widgets` | 169 | 110 | ready:2 | 2 |
| `wishlist` | 157 | 136 | ready:2 | 2 |

## Appendix D. yapfast-plugins module dependency map

(`bridge/` split one level; `tests` excluded.)

| module | lines | test | uses (module:refs, top 8) | used by |
|---|---:|---:|---|---:|
| `bridge` | 192 | 2 | bridge/messages:4 spawn:4 bridge/tasks:3 registry:3 slots:3 store:3 bridge/world:2 settings:2 | 43 |
| `bridge/caps` | 190 | 0 | bridge:1 | 0 |
| `bridge/consts` | 126 | 0 | bridge:1 | 0 |
| `bridge/decorate_cache` | 209 | 83 | slots:2 | 0 |
| `bridge/helpers` | 72 | 0 | bridge:1 | 2 |
| `bridge/messages` | 495 | 0 | bridge/more_calls:2 installing:1 marketplace:1 slots:1 web_picture:1 ui:1 | 3 |
| `bridge/more_calls` | 1046 | 0 | ui:4 bridge/helpers:2 | 5 |
| `bridge/painting` | 132 | 0 | bridge:1 | 0 |
| `bridge/session_activation` | 293 | 0 | bridge:1 permissions:1 | 0 |
| `bridge/session_answer` | 882 | 0 | permissions:10 prefs:8 bridge/session_more:5 bridge/world:2 bridge:1 bridge/session_oauth:1 settings:1 media:1 | 0 |
| `bridge/session_calls` | 964 | 0 | bridge/more_calls:3 permissions:2 devtools:2 bridge/messages:2 bridge:1 ui:1 | 1 |
| `bridge/session_commands` | 176 | 0 | bridge:1 | 0 |
| `bridge/session_decorate` | 454 | 0 | slots:9 ui:2 bridge:1 | 1 |
| `bridge/session_dev` | 120 | 0 | bridge:1 installing:1 | 0 |
| `bridge/session_drain` | 173 | 17 | devtools:3 bridge:1 | 0 |
| `bridge/session_events` | 186 | 0 | bridge:1 | 0 |
| `bridge/session_fetch` | 319 | 0 | network:7 devtools:4 web_picture:4 permissions:2 bridge:1 | 0 |
| `bridge/session_frame` | 259 | 0 | bridge:1 slots:1 bridge/session_decorate:1 devtools:1 | 0 |
| `bridge/session_graph` | 263 | 0 | bridge:1 | 0 |
| `bridge/session_hooks` | 262 | 0 | bridge/more_calls:11 bridge:1 bridge/types_session:1 bridge/session_calls:1 | 0 |
| `bridge/session_lifecycle` | 350 | 97 | spawn:4 bridge:1 | 0 |
| `bridge/session_more` | 404 | 0 | prefs:15 places:3 ui:2 bridge:1 web_picture:1 permissions:1 | 1 |
| `bridge/session_oauth` | 189 | 0 | oauth:5 bridge:2 permissions:2 devtools:2 | 1 |
| `bridge/session_powerful` | 545 | 0 | files:6 powerful:4 listen:4 bridge:1 permissions:1 bridge/more_calls:1 | 0 |
| `bridge/session_slots` | 763 | 0 | ui:10 bridge:1 | 1 |
| `bridge/session_socket` | 149 | 0 | socket:6 bridge:1 | 0 |
| `bridge/session_swap` | 193 | 0 | bridge:1 | 0 |
| `bridge/session_timers` | 80 | 0 | bridge:1 | 0 |
| `bridge/shared` | 725 | 0 | slots:9 permissions:5 bridge/session_slots:3 powerful:2 listen:2 network:2 uploads:2 bridge:1 | 0 |
| `bridge/shared_events` | 115 | 0 | bridge:1 | 0 |
| `bridge/shared_held` | 145 | 0 | bridge:1 | 0 |
| `bridge/supervisor_account` | 372 | 0 | bridge:1 bridge/helpers:1 | 0 |
| `bridge/supervisor_decorate` | 294 | 55 | scopes:2 bridge:1 view:1 | 0 |
| `bridge/supervisor_dev` | 132 | 0 | bridge:1 installing:1 | 0 |
| `bridge/supervisor_hooks` | 308 | 0 | bridge/types_session:2 bridge:1 uploads:1 | 0 |
| `bridge/supervisor_install` | 202 | 0 | installing:3 bridge:1 network:1 media:1 marketplace:1 store:1 | 0 |
| `bridge/supervisor_more` | 120 | 0 | bridge:1 bridge/types_session:1 | 0 |
| `bridge/supervisor_powerful` | 195 | 0 | powerful:3 bridge:1 | 0 |
| `bridge/supervisor_queries` | 230 | 0 | permissions:2 scopes:2 bridge:1 budget:1 powerful:1 uploads:1 oauth:1 | 0 |
| `bridge/supervisor_run` | 71 | 0 | bridge:1 | 0 |
| `bridge/supervisor_start` | 31 | 0 | bridge:1 | 0 |
| `bridge/supervisor_state` | 594 | 25 | scopes:4 rates:2 bridge:1 budget:1 | 0 |
| `bridge/supervisor_teardown` | 192 | 0 | bridge:1 registry:1 | 0 |
| `bridge/tasks` | 67 | 54 | — | 1 |
| `bridge/types_dev` | 11 | 0 | bridge:1 | 0 |
| `bridge/types_request` | 119 | 0 | bridge:1 | 0 |
| `bridge/types_session` | 396 | 0 | bridge/more_calls:6 bridge:1 | 3 |
| `bridge/world` | 85 | 0 | — | 2 |
| `bring` | 1106 | 515 | — | 2 |
| `budget` | 108 | 63 | json_file:2 | 2 |
| `code_block` | 174 | 92 | store:1 | 0 |
| `devtools` | 276 | 40 | — | 5 |
| `fetch` | 455 | 310 | — | 0 |
| `files` | 283 | 134 | — | 1 |
| `grants` | 469 | 168 | json_file:1 | 2 |
| `installing` | 463 | 63 | page:3 spawn:2 store:2 | 5 |
| `json_file` | 37 | 0 | — | 5 |
| `lib` | 547 | 70 | ui:2 | 0 |
| `listen` | 328 | 86 | — | 2 |
| `marketplace` | 1032 | 629 | page:6 bring:5 installing:2 spawn:2 store:1 json_file:1 | 2 |
| `media` | 67 | 53 | — | 3 |
| `network` | 1299 | 0 | grants:3 permissions:3 | 5 |
| `oauth` | 626 | 189 | — | 3 |
| `page` | 1960 | 473 | settings:4 bring:4 usage:2 scopes:1 rates:1 ui:1 | 3 |
| `permissions` | 318 | 230 | — | 12 |
| `places` | 223 | 47 | slots:2 | 2 |
| `powerful` | 322 | 182 | json_file:2 | 4 |
| `prefs` | 891 | 44 | ui:3 | 3 |
| `rates` | 280 | 87 | — | 3 |
| `registry` | 707 | 343 | scopes:7 store:3 permissions:2 | 3 |
| `safe_mode` | 938 | 276 | bridge/messages:2 store:2 slots:2 | 0 |
| `scopes` | 328 | 88 | json_file:2 | 5 |
| `settings` | 1888 | 708 | ui:2 | 5 |
| `slots` | 1823 | 753 | ui:16 prefs:16 places:10 | 9 |
| `socket` | 282 | 97 | network:2 | 2 |
| `spawn` | 2819 | 541 | job_memory_limit:1 | 4 |
| `store` | 1131 | 532 | settings:1 | 8 |
| `transport` | 232 | 368 | network:5 | 0 |
| `tweaks` | 230 | 98 | — | 0 |
| `ui` | 2238 | 901 | slots:1 | 12 |
| `uploads` | 320 | 140 | — | 3 |
| `usage` | 129 | 54 | — | 2 |
| `view` | 365 | 0 | page:10 store:6 settings:5 bridge:3 grants:2 registry:2 | 2 |
| `web_picture` | 90 | 32 | ui:2 permissions:1 | 3 |

## Appendix E. Strongly-connected components found

Core (module graph, 3 SCCs): the 31-module SCC (§2.1), `clock ↔ i18n`, `theme ↔ themes`.

Core `application/` area-call graph (§3.2, name-based):
- All areas with the root: one SCC of 25 of the 41 areas:
  `activity_panel aside browse calls channel_settings commands compose discord_account forum gifs
  header interactions join members messages new_post places plugins preview rooms server
  server_settings slash stickers threads`.
- Without root and `plugins`: 21 areas.
- Without root, `plugins` and the hubs (`aside, rooms, server, compose, messages`): a 7-area SCC
  (`channel_settings commands interactions members places server_settings slash`) and
  `forum header threads`.
- Without `slash, commands` as well: `channel_settings members places server_settings`, and
  `forum header threads`.

Rune (module graph, 5 SCCs after treating `window`, `look`, `view/kit`, `prefs*`, `pump`, `client`,
`lists`, `pictures`, `dialogs`, `clipboard`, `plugins*`, `area`, `desktop*`, `keybinds*`, … as the
kit): `chrome ↔ header ↔ inbox ↔ search_filters` (6.0k), `signin ↔ signin_matrix`,
`profile_editor ↔ settings` (12.5k), `channels ↔ sidebar_top`, `message_extras ↔ timeline`.
Before removing the kit: one 69-module SCC.

Discord: 13-module service SCC (`api cache commands cookies game_detection interactions
own_activity plugin_activity profile rpc service spotify token`), 10-module payload SCC
(`collectibles components embed forum marked message notifications ready server_settings
stickers`), 7-module voice SCC (`call_connection call_stats call_video pool stream_connection
voice voice_connection`).

Plugins: `bridge ↔ bridge/{helpers, messages, more_calls} ↔ view` (5), `places ↔ prefs ↔ slots ↔ ui` (4).
