# Memory pressure

`crates/icebreak-memory` says when the machine is short of memory, to whoever
asks to be told. There is no setting.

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

Linux has no video memory figure here: Rune gives no access to
`VK_EXT_memory_budget`. The memory-pressure portal and low-memory-monitor
aren't asked; the kernel's trigger says the same without a service.

## Back to normal

Memory stops being short ten seconds after the last warning, once a fifth of
it is available (where the system says how much is); until then it's looked
at every five seconds. Trouble that comes back within a minute doubles the
quiet it needs, up to 80 seconds, so that it doesn't flap.

## Seeing it

The log says when memory turns short and when it's over, once each.

To force it, set `ICEBREAK_TEST_MEMORY_SHORT` to a number of seconds: the app
then ignores what the system says and acts as warned after that long. Any
other value only ignores the system.
