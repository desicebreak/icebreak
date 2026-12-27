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

## Seeing it

The log says when memory turns short, what was given back and when it's over,
once each. Voice details' [Stream tab and "Copy diagnostics"](client/calls.md)
have the same.

To force it, set `ICEBREAK_TEST_MEMORY_SHORT` to a number of seconds: the app
then ignores what the system says and acts as warned after that long. Any
other value only ignores the system. Under the test display,
`scripts/ui-session do 'window memory short'` does the same at once,
`window memory pictures` and `window memory previews` run one release each,
and `window memory status` logs the state.
