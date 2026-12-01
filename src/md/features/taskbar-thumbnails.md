# The taskbar's thumbnails

Code: `crates/shell/src/taskbar/thumbnails.rs`, `taskbar/buttons.rs`, `taskbar/mod.rs`; the tab
preview (`tab_preview.rs`) shares the live picture. Terminate: `taskbar/mod.rs` `terminate`,
`taskbar/jump_list.rs` and `src/terminate.ts`.

## Purpose

The pointer resting on a button with windows shows a card per window: its title, a close button
and a live picture. The pointer can cross from the button to the cards and click them.

## Design

- **A layer of their own**, not a popup of the bar: a popup takes a grab, and the cards must take
  clicks with no press on the button first.
- **The bar owns when they go.** `Bar` keeps two facts: the button with windows the pointer is on
  (`button_inside`) and whether the pointer is in the thumbnails (`preview_inside`). One effect in
  the bar's own layer arms a timer of `HIDE_THUMBNAILS` while both are off, and its next run
  cancels the timer. No polling.
- **Thumbnails already open go over to another button at once**; the first open waits
  `thumb_delay`.
- **One list of groups per bar** (`Bar::groups`) for the row of buttons and the thumbnails. A
  card finds its window by id in the few windows of its group.
- **A right press on a button cancels the delayed opening** (`thumb_delay`) and closes the
  thumbnails: the jump list opens alone.
- **A card has a menu on a right press**: "Close window" (as its close button) and "Terminate".
  The menu is a popup of the thumbnails' layer; its grab takes the pointer from them, so `Bar`
  keeps a third fact, `card_menu`, and the hide effect waits while it is set. The card that
  opened the menu clears it on close and on its own cleanup (its window can close with the menu
  open, and `on_close` is not called then); the layer closing clears it too.
- **Terminate ends a window's process**, from a card's menu or the jump list ("Terminate all
  windows" for a group). The shell does not know the processes: it sends the windows'
  identifiers to the compositor configuration (`terminate`), which finds each window's `pid`.
  Each distinct process gets SIGTERM; one that still owns an open window 3 s later gets SIGKILL.
  A window with no identifier is left out.
- **One live picture** (`thumbnails::live_picture`): the capture at the screen's scale, taken again
  every `LIVE_EVERY`, fitted in its box. The thumbnails and the tab preview each keep their own
  delay and placement.

## Subtleties

- **A timer lives in the window it was set in.** A timer set from the thumbnails' layer died when
  the layer closed, so the hide timer is set in the bar's layer only.
- **A layer that closes calls no hover handler**: `preview_inside` and the window highlight are
  reset when the layer closes.
- **A button only clears `button_inside` when it holds its own key**: the next button may have
  set its key first.
- **Terminate spares what would end more than one program**: a window with no pid (X11 through
  xwayland-satellite), pid 1 and below (kill(2) reads 0 and negatives as process groups), the
  compositor (the configuration runs inside it), the shell (the Control Panel's windows are its
  own; the shell sends its pid), and an X11 server (Xwayland gives an X11 window its own pid
  when the client wrote none, and ending it ends every X11 program).
- **The configuration has no call that sends a signal nor reads `/proc`**: ShojiWM's runtime
  installs no `Deno.kill` and no file system. So it spawns a short `sh` script that reads
  `/proc/<pid>/exe`, skips an Xwayland or xwayland-satellite executable, and runs `kill`.
- **SIGKILL only for a pid that still owns an open window**: the window's client is still
  connected, so the pid still names the same process, not one that reused the number. The wait
  is a wall-clock poll (no output), not a frame-driven one, which waits while the screens sleep.
  A configuration reload cancels it.
- **The tooltip of a button names a pinned program that is not running.** With an empty label
  `shell_tooltip` opens no popup: an empty one stood between the button and the thumbnails.

## Refused

- **Re-arming the timer while the pointer is in the thumbnails**: polling, and the timer was owned
  by whichever layer armed it.
- **Terminate in the shell**: the shell can send a signal and read `/proc`, but it knows no
  window's pid (`ext_foreign_toplevel_list` carries none), and the configuration must decide
  whether a pid still owns a window before SIGKILL.
- **A map of every window by id, kept for the session**: rebuilt on each window change with no
  thumbnails shown.
