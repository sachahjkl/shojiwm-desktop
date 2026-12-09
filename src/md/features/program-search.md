# The program search

Code: `crates/shell/src/start_menu/search.rs` (ranking, rows, tooltip), `crates/shell/src/ui/menu.rs`
(`menu_row`'s description), `crates/shell/src/ui/frame.rs` (`rich_tooltip`). The launcher
(`launcher.rs`) and the Start menu's search box show the same rows.

## Purpose

A program is found by what it does, not only by its name: "text editor" finds gedit. Each row
says what the program is, and resting on a row shows all that its `.desktop` file says, so the
user can tell two programs of the same kind apart before starting one.

## Design

- **Two passes, in the search's task.** Fuzzy matching (nucleo) on the names comes first, best
  first, as before. Then every other program whose words hold every typed word, by tier:
  1. the name (a typed word that starts one of its words);
  2. the generic name and the keywords;
  3. the comment and the categories;
  4. the command and the desktop file id.
     A program's tier is the worst tier one of the typed words needs: each word takes the best
     tier it matches in. Programs of one tier stay in the index's order (by name).
- **Every typed word must match somewhere (AND).** "text editor" finds an editor whose
  name has neither word, from its categories and comment. One word that matches nowhere drops
  the program.
- **A typed word matches the start of a word**, not any part of the text. The words of a field
  are split at each character that is not a letter or a digit, and a CamelCase word also gives
  its parts: `TextEditor` gives `texteditor`, `text` and `editor`. Matching any part would let
  "a" or "e" find nearly every comment.
- **The ranking and the marks read the same words** (`word_spans`: each word as written, with
  the place of its first character). A mark therefore shows exactly what found the program.
- **The command is the program's file name only** (`firefox` of `/nix/store/…/bin/firefox %u`,
  after an `env` and its `NAME=value` words). The whole command line holds `nix`, `store` and
  `bin`, which would find every program.
- **The id loses its `.desktop`**, which every id has.
- **The ranking is the shell's, not AntiWebUI's `Apps::search`.** That one does not look at the
  comment nor the categories, and has no AND over words. The shell's index already has every
  field (with `Exec` in `Program::exec`). Upstreaming to AntiWebUI is for later.

## The row

- **The name, then the description in the muted text colour**, 10 px after it, on one line.
  The description is the comment, else the generic name, else nothing; none when it is the
  name again (case ignored), as a row says each fact once.
- **The typed words are highlighted in the description** as the name's fuzzy letters are (the
  same yellow marks): each typed word where it starts a word or a CamelCase part, case ignored.
  The marks are indices in characters, not bytes ("Éditeur"). The search's task computes them
  with the ranking (`DetailMarks`: the description, each category, each keyword), and the row
  only draws them. The marks are part of the row's key, so a row is built again when they
  change.
- **The description gives way first.** The name keeps its width (it is clipped only when it
  alone is wider than the row). The description is clipped, and an ellipsis follows it when its
  width is more than its room. AntiWebUI has no `text-overflow`: the row compares the
  description's natural width with its room (`on_resized`, only on a change of size), so no
  text is measured each frame. The room is measured on a box that holds the ellipsis too, so
  that showing the ellipsis does not change what decides it. The width is that of the laid-out
  text, plain or with marks.

## The tooltip

- **Resting on a program row** for the tooltip delay shows a popup beside the row
  (`Placement::RightStart`): away from the list and the typed text. It goes on leave or press.
  It is a tooltip popup: it takes no keyboard, so Up, Down and Return still move in the list.
- **Its content**: the icon at 48 px, the name as its title, the whole description wrapped,
  then the categories and the keywords as chips (a keyword that is also a category once), the
  generic name when it is neither the description nor the name, "Runs in a terminal" for a
  terminal program, and the desktop file id in small muted text. An empty part is left out.
  The description and the chips show the row's marks.
  It is at most 360 px wide.
- **It is built only while the pointer rests**, as `shell_tooltip` builds its text: no work for
  the other rows. `rich_tooltip` and `shell_tooltip` share the timer and the popup in
  `frame.rs`.

## Refused

- **A fade instead of an ellipsis**: the menu's background is a gradient and the lit row a
  colour, so a fade would need a mask that AntiWebUI does not have either.
- **Measuring each description's text to cut it at a letter**: shaping text for every row of
  All Programs, on the UI thread, at each change of width.
