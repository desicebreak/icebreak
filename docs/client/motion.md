# Motion

How dialogs, menus, panels and controls move. Each kind of surface has one
motion, a function in `crates/icebreak-rune-kit/src/motion.rs` that takes the
element and gives it back moving; a view picks the one for what it draws
rather than writing springs of its own. Rune runs them on its springs, with no
view built while one plays.

| What | Arrives | `motion::` |
| --- | --- | --- |
| The dimmed window, or the clear layer under a menu | Fades in | `layer` |
| A dialog's card, Settings, the picture viewer's picture | Grows from 95% in the middle | `dialog` |
| A menu at the pointer, a hover card | Grows from the corner at the pointer | `menu` |
| A menu, popover or profile beside a control | Grows from the corner nearest the control | `popover` |
| A phone's bottom sheet | Slides up from the window's foot | `sheet` |
| A phone's full page | Rises 40 px, fading in | `page` |
| A panel beside the conversation (search, a thread, the inbox) | Comes in 24 px from the right, fading in | `side_panel` |
| Another section in a settings window | Rises 10 px; the last one goes at once | `section` |
| The unsaved changes bar | Rises 20 px, fading in | `bar` |
| A plugin's toast | Comes in from the right | `toast` |
| A ringing call's card | Comes down from the top | `drop` |
| A reaction, a checkbox's tick, a radio's dot | Pops up from 60% | `pop` |

They leave faster than they arrive. A dialog, menu or sheet leaves with its
layer, which fades as a whole.

Controls answer a press: a switch's knob slides, a button gives a little while
it's held (`PRESSED`, `PRESSED_ICON`), a chevron turns as what it folds opens
(`chevron`), and a server's pill in the rail stretches from its unread dot as
the server opens.

What holds for all of them:

- **Nothing waits for motion.** What arrives takes the pointer and the keys
  from its first frame, and what leaves takes neither.
- **Rooms, messages and lists show at once.** Another conversation, server or
  sidebar takes the last one's place with no motion
  ([Rail and sidebar](navigation.md)), and rows scrolled into view are simply
  there. The conversation takes its new width at once as a panel opens, as
  laying its messages out on every frame would cost.
- **A reply moves as a press does.** Rune plays an entrance only for what an
  input in the window brought. Many surfaces come with Discord's answer to one
  (a profile, a bot's form, a ringing call), so `Window::poll` asks for motion
  (`Tx::animated`) on a frame where one came or went:
  `crates/icebreak-rune/src/window/surfaces.rs` lists them. A new surface that
  opens or closes with the core's state is added there.
- **Reduced motion** ([Settings](settings.md)) turns each into a short fade,
  or none: Rune does that itself.
