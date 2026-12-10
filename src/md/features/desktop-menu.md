# The desktop's menu

Code: `crates/shell/src/desktop/mod.rs` (`open`, `menu_layer`, `menu_place`), the lines in
`desktop/icons.rs` (`Desk::menu_lines`) and `desktop/notes.rs` (a note's menu). What the lines of
files, folders and the empty desktop are: [file-menu.md](file-menu.md).

## Purpose

The right-click menu of the empty desktop, of an icon and of a sticky note, as Windows 7 shows
it: at the pointer, at once, never over the taskbar, closed by a press anywhere else or by
Escape.

## Design

- **One menu layer per screen, mapped from the start** (`Layer::Overlay`, the whole work area,
  no blur). While no menu is open its input region is empty and it takes no keyboard. Opening
  a menu only changes these two and the content: the window is already configured, so the menu
  is drawn in the next frame, not after a new surface's first configure.
- **The layer's window is the work area.** It keeps out of the bar's exclusive zone
  (`Exclusive::None`), so the menu and its submenus, placed inside the window, never cover the
  taskbar.
- **The shell places the menu itself.** The menu reports its size (`popup_menu_sized`). It
  goes below and to the right of the pointer; when it has no room on the right it opens to the
  left of the pointer, when it has no room below it opens above, and it is then kept inside the
  work area (`menu_place`). The pointer's point comes in the desktop's coordinates; the layer's
  origin is the work area's, so the bar's room above is taken off.
- **A press outside closes it.** In the work area the menu layer's backdrop takes it. On the
  bar the click-catcher takes it: the menu registers a claim (`Reach::Screen`) on its screen.
- **Escape closes it**: the layer takes the keyboard while a menu is open.
- **A submenu is a `PopupKind::Bubble`** like the menu: the layer has no press of its own to grab
  with, and a bubble flips to the left inside the window by itself.

## Subtleties

- **The menu is not a popup of the desktop's background layer**: ShojiWM hit-tests the windows
  before the popups of a background surface, so the popup would be drawn over a window and let
  the window take its clicks.
- **Until the menu has a size**, it is placed at the pointer as if it fitted. The size comes
  after its first layout, and the place changes in the frame after; the menu fades in from zero,
  so that frame does not show.

## Refused

- **A new full-screen layer per opening** (before): the menu waited for the new surface's first
  configure and, on ShojiWM, for another input event before it was drawn; and the layer covered
  the bar, so a menu opened low on the screen covered the taskbar.
- **Shrinking the layer to 1 by 1 while closed** (as the Start menu's): each opening would then
  wait for a configure of the new size.
