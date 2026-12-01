# Sticky notes

Code: `crates/shell/src/desktop/notes.rs`, drawn by each screen's desktop layer
(`desktop/mod.rs`); the note's menu goes through the desktop's menu layer (`desktop/icons.rs`,
`MenuAt::note`).

## Purpose

Windows 7's Sticky Notes on the desktop: paper sheets the user types on, which stay where they
were put, on the screen they were put on, through a restart of the shell or of the session.

## Design

- **One store for every screen** (`Store`, a root of its own): the list of notes, in z-order
  (the last is on top), read from and written to `$XDG_STATE_HOME/shojiwm-desktop/notes.json` on
  a worker (`off_thread_in`). Each desktop layer shows the notes whose home screen is its own.
- **The home screen** of a note is its saved screen when that screen is connected, else the
  main screen (`primary_output_name`). A note of an unplugged monitor or a renamed connector
  shows on the main screen and keeps its saved screen until the user moves it. It is shown inside
  the screen it is on, without a change to what is saved.
- **Typed text lives in the store, not in the view** (`Store::drafts`). Each change of the text
  goes into the drafts at once; a writing folds the drafts into the notes first. The writing comes
  600 ms after the last change, on a timer of the store's own, or at once when the editor loses
  the keyboard, on Escape, and with any other change of the notes (move, size, colour, order,
  removal, new note).
- **A drag takes a note to another screen.** While the band is dragged, the note follows the
  pointer, kept inside the box round all the screens, not inside its own. On release it goes to
  the screen that holds the most of it (if none holds any, the nearest), its place turned into
  that screen's coordinates through the outputs' logical positions, then kept inside that screen.
  The menu's "Move to screen" does the same at once, at the same place on the other screen.
- **The menu of a note** opens in the desktop's menu layer, as the desktop's own menu: Cut,
  Copy, Paste, Select all, the six colours of Windows 7 (Blue, Green, Pink, Purple, White,
  Yellow; Yellow for a new note and for a note saved without one), "Move to screen", "New note",
  "Delete note". The store keeps a handle per note to reach its editor (`EditorRef` and the
  owner of its view): the menu's layer is another window, and an edit must run in the editor's
  window.
- **Delete** removes an empty note at once. For a note with text it asks first ("Are you sure
  you want to delete this note?", Yes / No) on the note itself, as Windows 7 does.
- **A press on a note brings it to the front**: it moves to the end of the list, which is saved.
- **Ctrl+N** in a note makes a new note beside it.

## Subtleties

- **A drag cannot hand the note to the other screen's layer while it goes on.** The pointer stays
  with the layer it was pressed on (the implicit grab), and a note that changed layer would lose
  its drag. So past the edge of its screen a dragged note is cut off until release.
- **The editor is `text_editor`, not `text_area`.** `text_area` keeps its selection to itself,
  so a menu could not cut or copy. `text_editor` gives the selection and edits as steps of undo
  through `EditorRef`.
- **The desktop clipboard** (`clipboard()`, wlr data control) gives the text to paste. Its first
  use waits for a Wayland round trip, so the store starts it on a worker. Until it is there, or
  when the compositor has no data control, Paste is greyed out, and Cut and Copy use the
  window's clipboard.
- **The file is not written before it was read** (`loaded`): a writing asked for earlier waits
  (`changed_early`), and the notes made meanwhile come after those of the file (`merge`).
- **A file that cannot be read as notes is kept aside** (`notes.json.unreadable`) before the
  first writing replaces it: a broken file must not turn into an empty list of notes in silence.
  A note without an id in the file gets one, so it is not dropped.
- **A writing that comes after a newer one is dropped** (`WRITTEN`): writings run on workers, in
  any order.
- **No writing at exit.** The shell has no exit hook, and the compositor ends it with a signal.
  At most the last 600 ms of typing in a note that still has the keyboard can be lost.

## Refused

- **The save timer in the note's view:** a timer is cancelled with the owner it was set in, so
  the text typed in the last moment before the view went (a move to another screen, a screen
  unplugged, a rebuilt layer) was lost.
- **Writing at each key:** a whole file per key, for nothing the user sees.
- **Rich text:** `text_editor` styles text through decorations that are not kept with the text;
  the notes stay plain text.
