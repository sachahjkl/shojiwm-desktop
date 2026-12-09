# The program search

Code: `crates/shell/src/start_menu/search.rs` (ranking, rows, tooltip), `crates/shell/src/ui/menu.rs`
(`menu_row`'s description), `crates/shell/src/ui/frame.rs` (`rich_tooltip`). The launcher
(`launcher.rs`) and the Start menu's search box show the same rows.

## Purpose

A program is found by what it does, not only by its name: "text editor" finds gedit. Each row
says what the program is, and resting on a row shows all that its `.desktop` file says, so the
user can tell two programs of the same kind apart before starting one.

## Design

- **The fields, by tier**, best first:
  1. the name (a typed word that starts one of its words);
  2. the generic name and the keywords;
  3. the comment and the categories;
  4. the command and the desktop file id.

  A program's tier is the worst tier one of the typed words needs: each word takes the best
  tier it matches in.

- **One order, as a user expects it** (`Place`, computed for each program in the search's
  task, then one sort). "Query" is the trimmed typed text, "words" the typed words; case and
  accents are ignored, as the marks ignore them. Best first:
  1. the name is the query;
  2. the name starts with the query;
  3. every word starts a word of the name, and one word is a whole word of the name;
  4. every word starts a word of the name;
  5. the other fuzzy matches of the name (nucleo), by score;
  6. the other tiers (generic name and keywords, then comment and categories, then command and
     id); in a tier, a program where a typed word is a whole word of that tier's fields comes
     before one where the words only start words.

  Ties: the shorter name, then the program started more often from the shell, then the name.
  "foot" gives Foot, then Foot Client and Foot Server; "code" gives Code, Codec, then VS Code.

- **Nucleo's score only orders the fuzzy matches.** Alone it put "VS Code" or "Codec" before
  "Code" when their letters scored higher, and it put every name match, however weak, before
  a keyword that is the query exactly.
- **The launch counts are those the shell already holds** (`apps::launch_counts`, a copy taken
  when the query changes, passed to the task). Until the file is read they are empty, and the
  order falls through to the name. The search never reads the file.
- **Every typed word must match somewhere (AND).** "text editor" finds an editor whose
  name has neither word, from its categories and comment. One word that matches nowhere drops
  the program.
- **A typed word matches the start of a word**, not any part of the text. The words of a field
  are split at each character that is not a letter or a digit, and a CamelCase word also gives
  its parts: `TextEditor` gives `texteditor`, `text` and `editor`. Matching any part would let
  "a" or "e" find nearly every comment.
- **Case and accents are folded letter by letter** (`fold_char`): lower case, nucleo's table
  of accented letters (`chars::normalize`), and a combining accent dropped. "edi" finds and
  marks "Éditeur", and "é" typed matches "e". Each letter of the text folds on its own, so a
  match counts the letters as written and a mark keeps its place: the table maps one letter to
  one, a ligature ("œ", "ß") stays one letter, and "İ" folds to two letters but is still one
  character. A combining accent belongs to the word of its letter and is marked with it.
  Refused: the `unicode-normalization` crate (NFD). The shell does not depend on it, and NFD
  of a whole text would then need a map back to the letters as written.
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
  same yellow marks): each typed word where it starts a word or a CamelCase part, case and accents ignored.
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
