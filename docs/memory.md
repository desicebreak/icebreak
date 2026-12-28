# Memory pressure

While the machine is short of memory, Icebreak gives back what it can get
again without a wait anyone notices. `crates/icebreak-memory` says when; the
window (`crates/icebreak-rune/src/memory.rs`) and Discord's text service do
the giving back. There is no setting.

## Knowing

Nothing polls while there's enough.

- **Linux:** a [pressure stall](https://docs.kernel.org/accounting/psi.html)
  trigger, "some task stalled 200 ms in 2 s", on `/proc/pressure/memory` and
  on the app's own cgroup's `memory.pressure`, so a limit on the app alone
  counts. The triggers a user may set also wake with next to nothing
  stalled, so a wake is taken only when the stall time grows by as much over
  the next 2 s.
- **Windows:** the low-memory resource notification, and each graphics
  card's video memory budget (DXGI): short when the budget changes to less
  than the app holds.
- **What Rune hears** (`App::on_memory_warning`): Android's `onTrimMemory`,
  iOS's memory warning and macOS's pressure source. On Linux and Windows
  Rune also reads the system's figures itself, on turns of the window's
  event loop, and those warnings count too.

On Linux and Windows a stall, or Rune's own reading, counts only with less than
a tenth of memory available (of the app's own limit, where its cgroup has
one). With more, it's other programs being read back from swap: what Icebreak
could give back is no help to them, and it would only load it again.

Linux has no video memory figure here: Rune gives no access to
`VK_EXT_memory_budget`. The memory-pressure portal and low-memory-monitor
aren't asked; the kernel's trigger says the same without a service.

## Giving back

Once, each time memory turns short, in this order:

1. **Decoded pictures nothing shows** (avatars, icons, custom emoji,
   stickers): all but those on screen, a short scroll from it, or held by the
   window's view. Each is asked for again as it shows, and read from the disk
   cache. The emoji, stickers and favourite GIFs a desktop holds for its
   pickers ([the pickers](client/writing.md)) go too, unless the GIFs tab is
   open, and are held again once memory is no longer short, or a picker
   opens. Views that ask for their pictures only when what they list changes
   (forum posts, a peek, the profile editor) ask again.
2. **Spare previews:** the decoded attachment previews kept beside the rooms
   for switching back. What a row shows is the row's, and stays.
3. **Free heap**, two seconds later (glibc and Android): `malloc_trim`, or
   bionic's `M_PURGE`, on a thread of its own.

Nothing on screen changes, and drafts, sends, clicks and calls wait for none
of it.

The rest stays. The stream worker's memory is its decoder's or encoder's,
in use while it runs, with next to nothing free to give back. Plugin
sounds and video decoders' surfaces are in use.

## Back to normal

Memory stops being short ten seconds after the last warning, once 15% of
it is available (where the system says how much is); until then it's looked
at every five seconds. The pickers' pictures are then read from the disk
again (`icebreak_memory::on_enough`), before anyone opens one. Trouble that comes back within a minute doubles the
quiet it needs, up to 80 seconds, so that it doesn't flap.

## With enough of it

Five things keep the app small without memory being short:

- **The pickers' pictures are held packed.** A desktop holds every custom
  emoji, sticker and favourite GIF's first frame so that nothing is seen
  loading. `decoders::pack` packs each with QOI, which loses nothing, as it's
  decoded. The window unpacks one as it draws it, in 12 µs for an emoji and
  70 µs for a GIF's tile (`crates/icebreak-rune-kit/src/pictures/shared.rs`),
  and lets go of the unpacked pixels once nothing draws them, but for the last
  4 MB, which scrolling back finds. On an account with 4,800 emoji, 1,100
  stickers and 1,100 GIFs, they take 136 MB of the files below and next to no
  memory. A phone holds none, and packs none.
- **Packed pictures wait in a file.** On Linux and macOS they're written to
  nameless files in the data folder and read through a mapping
  (`crates/icebreak-media/src/decoders/shelf.rs`), so the system can drop them
  as it needs the room, where it would have to swap out memory of the app's own.
  The files go with the process. Without room on the disk, and on Windows, the
  pictures stay in memory.
- **The database's writes go to disk.** `fjall` holds up to 64 MiB of what was
  written to each keyspace, and reads it back from its journal at the next
  start, while the saved account is written every 20 seconds as it changes.
  `DiscordDb::settle` moves the writes to the tables once there are 2 MiB of
  them, after each save and as the app starts. What's saved is compressed with
  LZ4 before it's encrypted.
- **What decoding leaves goes back.** Decoders work in buffers larger than the
  picture they make, and the allocator keeps what they free. Once 8 MB of
  pictures were decoded or unpacked and none has been for three seconds,
  `icebreak_memory::used` has the window let go of the unpacked pixels nothing
  draws and gives the free heap back, on a thread of its own. Any thread that
  allocates meanwhile waits, 2 to 30 ms by how large the heap is, so it goes
  back only while nobody would notice (`icebreak_memory::in_use`): the window
  isn't focused, or the computer hasn't been used for 15 seconds, and there's
  no call.
- **Nobody using it, it rests.** Once nobody has used the app for ten seconds,
  by the same measure, the free heap goes back however little was decoded,
  and on Linux so do the mapped pages of the program and its libraries
  (`crates/icebreak-memory/src/{rest,mapped}.rs`), most of its resident
  memory with a GPU's driver loaded. They stay in the system's file cache, so
  what runs next is mapped again without a read. Only pages nothing wrote to
  go, which excludes code a driver patched. Pictures, previews and rooms
  stay: coming back waits for none of them.

## Seeing it

The log says once, each time memory turns short, what said so and what was
given back. `ICEBREAK_LOG=icebreak_memory` adds when it's over, and what goes
back otherwise. Voice details' [Stream tab and "Copy diagnostics"](client/calls.md)
have the same.

To force it, set `ICEBREAK_TEST_MEMORY_SHORT` to a number of seconds: the app
then ignores what the system says and acts as warned after that long. Any
other value only ignores the system. Under the test display,
`scripts/ui-session do 'window memory short'` does the same at once,
`window memory pictures`, `window memory previews` and `window memory rest`
run one release each,
and `window memory status` logs the state.
