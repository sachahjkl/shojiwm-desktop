//! The sticky notes of the desktop, as Windows 7's Sticky Notes: each has its screen, its place,
//! its size, its colour and its text, kept in `$XDG_STATE_HOME/shojiwm-desktop/notes.json`, in
//! z-order. See `src/md/features/sticky-notes.md`.
//!
//! A note is a paper sheet with a band at the top. Drag the band to move it, to another screen
//! too, and its corner to size it. The band's + adds another note beside it and its × removes
//! this one (after a question when it has text). A right click opens its menu: the clipboard,
//! the colours, the screens, a new note, delete.

use super::icons::Desk;
use super::primary_output_name;
use crate::background::off_thread_in;
use crate::paths::state_dir;
use crate::theme::corner;
use crate::ui::{MenuLine, cp_button, font, vertical_gradient};
use anti_webui::prelude::*;
use anti_webui::shell::prelude::*;
use serde_json::{Value, json};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Mutex;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The size of a new note.
const NEW_WIDTH: f32 = 220.0;
const NEW_HEIGHT: f32 = 200.0;
/// The smallest a note can be made.
const MIN_WIDTH: f32 = 140.0;
const MIN_HEIGHT: f32 = 100.0;
/// The band at the top, the handle to move the note.
const BAND: f32 = 22.0;
/// How far from its note a new note made beside it goes.
const BESIDE: f32 = 24.0;
/// How long after the last key the text is written.
const SAVE_AFTER: Duration = Duration::from_millis(600);

/// The colours every sheet shares: a note is paper, not the theme.
const SHADOW: Color = rgba(0x00000040);
const INK: Color = rgb(0x2a2200);
/// The × under the pointer: red, as a close button.
const CLOSE_HOT: Color = rgb(0xc42b1c);
/// The question before a delete stands on the sheet, a little veiled.
const QUESTION_VEIL: Color = rgba(0xffffffb0);

/// The colour of a note: Windows 7's six.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NoteColor {
    Blue,
    Green,
    Pink,
    Purple,
    White,
    #[default]
    Yellow,
}

/// What a colour paints: the sheet's gradient and border, the band's gradient, the + and × at
/// rest, the corner's grip.
struct Palette {
    sheet_top: Color,
    sheet_bottom: Color,
    border: Color,
    band_top: Color,
    band_bottom: Color,
    band_ink: Color,
    grip: Color,
}

impl NoteColor {
    /// In the order of Windows 7's menu.
    const ALL: [NoteColor; 6] = [
        NoteColor::Blue,
        NoteColor::Green,
        NoteColor::Pink,
        NoteColor::Purple,
        NoteColor::White,
        NoteColor::Yellow,
    ];

    /// The name in the file.
    fn name(self) -> &'static str {
        match self {
            NoteColor::Blue => "blue",
            NoteColor::Green => "green",
            NoteColor::Pink => "pink",
            NoteColor::Purple => "purple",
            NoteColor::White => "white",
            NoteColor::Yellow => "yellow",
        }
    }

    fn from_name(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.name() == name)
    }

    /// The name in the menu.
    fn label(self) -> &'static str {
        match self {
            NoteColor::Blue => "Blue",
            NoteColor::Green => "Green",
            NoteColor::Pink => "Pink",
            NoteColor::Purple => "Purple",
            NoteColor::White => "White",
            NoteColor::Yellow => "Yellow",
        }
    }

    fn palette(self) -> Palette {
        let p =
            |sheet: (u32, u32), border: u32, band: (u32, u32), band_ink: u32, grip: u32| Palette {
                sheet_top: rgb(sheet.0),
                sheet_bottom: rgb(sheet.1),
                border: rgb(border),
                band_top: rgb(band.0),
                band_bottom: rgb(band.1),
                band_ink: rgb(band_ink),
                grip: rgb(grip),
            };
        match self {
            NoteColor::Blue => p(
                (0xd7f0fb, 0xbfe6f7),
                0x6fa3bf,
                (0xc9ebf9, 0xaedcf1),
                0x2c5f78,
                0x86bcd6,
            ),
            NoteColor::Green => p(
                (0xd6f8cd, 0xbdeeb0),
                0x7aac62,
                (0xc7f2ba, 0xaae39a),
                0x3c6a2a,
                0x8fc47a,
            ),
            NoteColor::Pink => p(
                (0xfadcf4, 0xf3c4ea),
                0xc07ab3,
                (0xf6cdef, 0xebb2df),
                0x7a3a6c,
                0xd598c9,
            ),
            NoteColor::Purple => p(
                (0xe6defc, 0xd2c6f6),
                0x8f7cc6,
                (0xdcd2fa, 0xc6b8f0),
                0x4f3f86,
                0xa898d9,
            ),
            NoteColor::White => p(
                (0xffffff, 0xf2f2f2),
                0xa9a9a9,
                (0xf8f8f8, 0xe8e8e8),
                0x555555,
                0xc0c0c0,
            ),
            NoteColor::Yellow => p(
                (0xfdf8b4, 0xf8ef8e),
                0xb8a24a,
                (0xf8f09a, 0xefe27a),
                0x7a6a20,
                0xc9b85a,
            ),
        }
    }
}

/// One note.
#[derive(Clone, Debug, PartialEq)]
pub struct Note {
    pub id: String,
    /// The connector name of its screen.
    pub screen: String,
    /// The top left, in the logical pixels of its screen.
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub color: NoteColor,
    pub text: String,
}

impl Note {
    /// A note of the file. `fallback_id` names a note the file has without an id, so that it is
    /// not dropped.
    fn from_json(v: &Value, fallback_id: &str) -> Option<Self> {
        let f = |k: &str| v.get(k).and_then(Value::as_f64).map(|n| n as f32);
        let s = |k: &str| v.get(k).and_then(Value::as_str).map(String::from);
        v.as_object()?;
        Some(Self {
            id: s("id")
                .filter(|id| !id.is_empty())
                .unwrap_or_else(|| fallback_id.to_owned()),
            screen: s("screen").unwrap_or_default(),
            x: f("x").unwrap_or(0.0),
            y: f("y").unwrap_or(0.0),
            width: f("width").unwrap_or(NEW_WIDTH).max(MIN_WIDTH),
            height: f("height").unwrap_or(NEW_HEIGHT).max(MIN_HEIGHT),
            color: s("color")
                .and_then(|c| NoteColor::from_name(&c))
                .unwrap_or_default(),
            text: s("text").unwrap_or_default(),
        })
    }

    fn to_json(&self) -> Value {
        json!({
            "id": self.id,
            "screen": self.screen,
            "x": self.x.round(),
            "y": self.y.round(),
            "width": self.width.round(),
            "height": self.height.round(),
            "color": self.color.name(),
            "text": self.text,
        })
    }
}

/// The notes of a file's text, or none when the text is not a list of notes.
fn parse(text: &str) -> Option<Vec<Note>> {
    let value = serde_json::from_str::<Value>(text).ok()?;
    Some(
        value
            .as_array()?
            .iter()
            .enumerate()
            .filter_map(|(i, v)| Note::from_json(v, &format!("restored-{i}")))
            .collect(),
    )
}

/// What reaches a note's editor from another window (the menu's layer): the editor, and the
/// owner of the note's view, whose window an edit must run in.
#[derive(Clone, Copy)]
struct Handle {
    editor: EditorRef,
    owner: Owner,
    /// Which view registered it: a view that goes removes its own handle, not a newer one.
    serial: u64,
}

struct Store {
    /// The root the store lives in, and the results of its reading and writing.
    owner: Owner,
    /// In z-order: the last is drawn on top.
    notes: Signal<Vec<Note>>,
    /// The file has been read: until then, nothing is written, so as not to lose it.
    loaded: Cell<bool>,
    /// A note changed before the file was read: it is written once it is.
    changed_early: Cell<bool>,
    /// The number of the last writing asked for (see [`WRITTEN`]).
    saves: Cell<u64>,
    /// The text typed in each note since it was last written, by id. Here and not in the view:
    /// a view can go (a move to another screen, a layer rebuilt) before its text is written.
    drafts: RefCell<HashMap<String, String>>,
    /// The root of the timer that writes the drafts, while one is pending.
    timer: Cell<Option<Owner>>,
    /// The id of the note added last, which takes the keyboard when it shows.
    last_added: Signal<String>,
    /// The id of the note being typed in, or "". The desktop layer holds the keyboard
    /// meanwhile.
    editing: Signal<String>,
    /// The id of the note that asks whether to delete it, or "".
    confirming: Signal<String>,
    /// The editor of each note shown, by id.
    editors: RefCell<HashMap<String, Handle>>,
    serials: Cell<u64>,
    /// The note's text had a selection when its menu opened.
    menu_selection: Cell<bool>,
    /// The desktop clipboard is watched (its first use waits, so it starts on a worker).
    clipboard_ready: Cell<bool>,
}

thread_local! {
    static STORE: Cell<Option<&'static Store>> = const { Cell::new(None) };
}

fn store() -> &'static Store {
    STORE.with(|cell| {
        cell.get().unwrap_or_else(|| {
            let (store, _) = create_root(|| -> &'static Store {
                Box::leak(Box::new(Store {
                    owner: Owner::current().expect("a root"),
                    notes: signal(Vec::new()),
                    loaded: Cell::new(false),
                    changed_early: Cell::new(false),
                    saves: Cell::new(0),
                    drafts: RefCell::default(),
                    timer: Cell::new(None),
                    last_added: signal(String::new()),
                    editing: signal(String::new()),
                    confirming: signal(String::new()),
                    editors: RefCell::default(),
                    serials: Cell::new(0),
                    menu_selection: Cell::new(false),
                    clipboard_ready: Cell::new(false),
                }))
            });
            cell.set(Some(store));
            off_thread_in(Some(store.owner), load, move |read| {
                // Notes made meanwhile stay, after those of the file.
                store
                    .notes
                    .update(|notes| *notes = merge(read, std::mem::take(notes)));
                store.loaded.set(true);
                if store.changed_early.take() {
                    save();
                }
            });
            off_thread_in(
                Some(store.owner),
                || clipboard().available(),
                move |available| store.clipboard_ready.set(available),
            );
            store
        })
    })
}

/// Reads the notes, from the shell's root: call it before the first desktop opens.
pub fn install() {
    store();
}

fn path() -> std::path::PathBuf {
    state_dir().join("notes.json")
}

/// The notes of the file, then those made before it was read that it does not have.
fn merge(read: Vec<Note>, made: Vec<Note>) -> Vec<Note> {
    let mut list = read;
    for note in made {
        if !list.iter().any(|n| n.id == note.id) {
            list.push(note);
        }
    }
    list
}

/// Reads the file. On a worker only. A file that is there but cannot be read as notes is copied
/// aside first, since the next writing replaces it.
fn load() -> Vec<Note> {
    let text = match std::fs::read_to_string(path()) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Vec::new(),
        Err(_) => {
            keep_aside();
            return Vec::new();
        }
    };
    parse(&text).unwrap_or_else(|| {
        keep_aside();
        Vec::new()
    })
}

/// Copies the file to `notes.json.unreadable`. On a worker only.
fn keep_aside() {
    let _ = std::fs::copy(path(), path().with_extension("json.unreadable"));
}

/// The number of the last writing that reached the file: a writing that comes after a newer one
/// is dropped, so the file always ends with the notes as they were last.
static WRITTEN: Mutex<u64> = Mutex::new(0);

/// Whether writing `number` is still worth it, after `written`.
fn newer(number: u64, written: u64) -> bool {
    number > written
}

/// The typed texts put into their notes. A draft of a note that is gone is dropped.
fn apply_drafts(notes: &mut [Note], drafts: HashMap<String, String>) {
    for (id, text) in drafts {
        if let Some(note) = notes.iter_mut().find(|n| n.id == id) {
            note.text = text;
        }
    }
}

/// Moves a note to the end of the list, on top of the others. Whether it moved.
fn to_front(notes: &mut Vec<Note>, id: &str) -> bool {
    match notes.iter().position(|n| n.id == id) {
        Some(i) if i + 1 < notes.len() => {
            let note = notes.remove(i);
            notes.push(note);
            true
        }
        _ => false,
    }
}

/// Changes the notes, with what was typed so far, then writes them.
fn change_notes(f: impl FnOnce(&mut Vec<Note>)) {
    let s = store();
    let drafts = std::mem::take(&mut *s.drafts.borrow_mut());
    s.notes.update(|notes| {
        apply_drafts(notes, drafts);
        f(notes);
    });
    save();
}

/// Changes one note, then writes them all. The note's view keeps its own state, so this rebuilds
/// nothing: the note being typed in keeps its cursor.
fn change_note(id: &str, f: impl FnOnce(&mut Note)) {
    change_notes(|notes| {
        if let Some(note) = notes.iter_mut().find(|n| n.id == id) {
            f(note);
        }
    });
}

/// Writes what was typed and not written yet, now.
fn flush() {
    if store().drafts.borrow().is_empty() {
        return;
    }
    change_notes(|_| {});
}

/// A note's text changed: it is kept in the store at once, and written a moment after the last
/// change.
fn typed(id: &str, text: &str) {
    let s = store();
    s.drafts.borrow_mut().insert(id.to_owned(), text.to_owned());
    if let Some(timer) = s.timer.take() {
        timer.dispose();
    }
    // A root of its own in the store's window, so that the timer lives as long as the store and
    // not as the view, and a newer key ends it with its root.
    let ((), root) = s.owner.with(|| {
        create_root(|| {
            let _ = set_timeout(SAVE_AFTER, flush);
        })
    });
    s.timer.set(Some(root));
}

/// Writes the notes, on a worker: the text is made here, the file there.
fn save() {
    let s = store();
    if let Some(timer) = s.timer.take() {
        timer.dispose();
    }
    if !s.loaded.get() {
        s.changed_early.set(true);
        return;
    }
    let list: Vec<Value> = s
        .notes
        .with_untracked(|n| n.iter().map(Note::to_json).collect());
    let text = serde_json::to_string(&Value::Array(list)).unwrap_or_default() + "\n";
    let number = s.saves.get() + 1;
    s.saves.set(number);
    off_thread_in(Some(s.owner), move || write(number, &text), |()| {});
}

/// Writes the file whole (a partial file, synced, then renamed over it), unless a newer writing
/// did. On a worker only.
fn write(number: u64, text: &str) {
    use std::io::Write;
    let mut written = WRITTEN.lock().unwrap_or_else(|e| e.into_inner());
    if !newer(number, *written) {
        return;
    }
    let _ = std::fs::create_dir_all(state_dir());
    let partial = path().with_extension("json.partial");
    let wrote = std::fs::File::create(&partial)
        .and_then(|mut file| {
            file.write_all(text.as_bytes())?;
            file.sync_all()
        })
        .is_ok();
    if wrote {
        let _ = std::fs::rename(&partial, path());
    }
    *written = number;
}

// ----- screens ---------------------------------------------------------------------------------

/// A screen where the desktop sees it: its place among the others and its size, in logical
/// pixels.
#[derive(Clone, Debug, PartialEq)]
struct Screen {
    name: String,
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

/// The screens now. Reading it tracks the outputs.
fn screens() -> Vec<Screen> {
    outputs()
        .into_iter()
        .map(|o| Screen {
            name: o.name,
            x: o.position.x as f32,
            y: o.position.y as f32,
            width: o.logical_size.width as f32,
            height: o.logical_size.height as f32,
        })
        .collect()
}

/// The screen a note shows on: its own when it is connected, else the main screen.
fn home<'a>(saved: &'a str, connected: &[String], primary: &'a str) -> &'a str {
    if connected.iter().any(|c| c == saved) {
        saved
    } else {
        primary
    }
}

/// A place that keeps a box inside an area, its top left first when it is bigger.
fn keep_inside(x: f32, y: f32, width: f32, height: f32, area: (f32, f32)) -> (f32, f32) {
    (
        x.min(area.0 - width).max(0.0),
        y.min(area.1 - height).max(0.0),
    )
}

/// The box round all the screens: left, top, right, bottom.
fn bounds(screens: &[Screen]) -> Option<(f32, f32, f32, f32)> {
    screens.iter().fold(None, |acc, s| {
        let (l, t, r, b) = (s.x, s.y, s.x + s.width, s.y + s.height);
        Some(match acc {
            None => (l, t, r, b),
            Some((al, at, ar, ab)) => (al.min(l), at.min(t), ar.max(r), ab.max(b)),
        })
    })
}

/// Where a note dropped at `x`, `y` (the desktop's logical pixels, across the screens) goes:
/// the screen that holds the most of it, else the nearest to its centre, and its place in that
/// screen, kept inside it.
fn landing(
    screens: &[Screen],
    x: f32,
    y: f32,
    width: f32,
    height: f32,
) -> Option<(String, f32, f32)> {
    let overlap = |s: &Screen| {
        let w = (x + width).min(s.x + s.width) - x.max(s.x);
        let h = (y + height).min(s.y + s.height) - y.max(s.y);
        w.max(0.0) * h.max(0.0)
    };
    let (cx, cy) = (x + width / 2.0, y + height / 2.0);
    let distance = |s: &Screen| {
        let dx = (s.x - cx).max(cx - (s.x + s.width)).max(0.0);
        let dy = (s.y - cy).max(cy - (s.y + s.height)).max(0.0);
        dx * dx + dy * dy
    };
    let best = screens
        .iter()
        .filter(|s| overlap(s) > 0.0)
        .max_by(|a, b| overlap(a).total_cmp(&overlap(b)))
        .or_else(|| {
            screens
                .iter()
                .min_by(|a, b| distance(a).total_cmp(&distance(b)))
        })?;
    let (lx, ly) = keep_inside(
        x - best.x,
        y - best.y,
        width,
        height,
        (best.width, best.height),
    );
    Some((best.name.clone(), lx, ly))
}

/// The screen a note shows on now, and that screen. Untracked.
fn shown_on(note: &Note) -> (String, Option<Screen>) {
    untrack(|| {
        let all = screens();
        let names: Vec<String> = all.iter().map(|s| s.name.clone()).collect();
        let primary = primary_output_name();
        let on = home(&note.screen, &names, &primary).to_owned();
        let screen = all.into_iter().find(|s| s.name == on);
        (on, screen)
    })
}

// ----- what a note does ------------------------------------------------------------------------

fn find(id: &str) -> Option<Note> {
    store()
        .notes
        .with_untracked(|n| n.iter().find(|n| n.id == id).cloned())
}

/// A new empty note at a point of a screen, which takes the keyboard.
pub fn add(screen: &str, x: f32, y: f32) {
    let stamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let id = format!("{stamp:x}");
    let note = Note {
        id: id.clone(),
        screen: screen.to_owned(),
        x: x.max(0.0).round(),
        y: y.max(0.0).round(),
        width: NEW_WIDTH,
        height: NEW_HEIGHT,
        color: NoteColor::default(),
        text: String::new(),
    };
    let s = store();
    change_notes(|notes| notes.push(note));
    s.last_added.set(id.clone());
    s.editing.set(id);
}

/// A new note beside one, on the screen it shows on, in its colour.
fn add_beside(id: &str) {
    let Some(note) = find(id) else { return };
    let (on, screen) = shown_on(&note);
    let (x, y) = match screen {
        Some(s) => keep_inside(
            note.x + BESIDE,
            note.y + BESIDE,
            NEW_WIDTH,
            NEW_HEIGHT,
            (s.width, s.height),
        ),
        None => (note.x + BESIDE, note.y + BESIDE),
    };
    add(&on, x, y);
    let new = store().last_added.get_untracked();
    change_note(&new, |n| n.color = note.color);
}

fn remove(id: &str) {
    let s = store();
    s.drafts.borrow_mut().remove(id);
    change_notes(|notes| notes.retain(|n| n.id != id));
    if s.editing.get_untracked() == id {
        s.editing.set(String::new());
    }
    if s.confirming.get_untracked() == id {
        s.confirming.set(String::new());
    }
}

/// Delete: at once for an empty note, after a question for one with text.
fn ask_delete(id: &str) {
    let s = store();
    let typed = s.drafts.borrow().get(id).cloned();
    let text = typed
        .or_else(|| find(id).map(|n| n.text))
        .unwrap_or_default();
    if text.trim().is_empty() {
        remove(id);
    } else {
        s.confirming.set(id.to_owned());
    }
}

/// Puts a note on top of the others.
fn raise(id: &str) {
    let s = store();
    let last = s
        .notes
        .with_untracked(|n| n.last().is_some_and(|n| n.id == id));
    if !last {
        change_notes(|notes| {
            to_front(notes, id);
        });
    }
}

/// Puts a note on another screen, at the same place, kept inside it.
fn move_to_screen(id: &str, target: &Screen) {
    change_note(id, |n| {
        let (x, y) = keep_inside(n.x, n.y, n.width, n.height, (target.width, target.height));
        n.screen = target.name.clone();
        n.x = x.round();
        n.y = y.round();
    });
}

/// A note is being typed in. Reading it tracks it.
pub fn editing() -> bool {
    store().editing.with(|e| !e.is_empty())
}

/// The pointer left the desktop: no note keeps the keyboard, and what was typed is written.
pub fn stop_editing() {
    store().editing.set_if_changed(String::new());
    flush();
}

// ----- the clipboard ---------------------------------------------------------------------------

fn handle(id: &str) -> Option<Handle> {
    store().editors.borrow().get(id).copied()
}

/// Puts text on the clipboard: the desktop's when it is watched, else the window's.
fn copy_text(h: Handle, text: String) {
    if store().clipboard_ready.get() {
        clipboard().set_text(text);
    } else {
        h.owner
            .with(|| set_clipboard(ClipboardKind::Clipboard, text));
    }
}

/// The text to paste, if the desktop's clipboard has some.
fn clipboard_text() -> Option<String> {
    if !store().clipboard_ready.get() {
        return None;
    }
    untrack(|| clipboard().text()).filter(|t| !t.is_empty())
}

/// Runs `f` on a note's editor, in its window, then gives it the keyboard back.
fn with_editor(id: &str, f: impl FnOnce(Handle)) {
    let Some(h) = handle(id) else { return };
    h.owner.with(|| {
        f(h);
        h.editor.focus();
    });
    store().editing.set_if_changed(id.to_owned());
}

fn cut(id: &str) {
    with_editor(id, |h| {
        let picked = h
            .editor
            .with(|e| (e.selection_range(), e.selected_text().to_owned()));
        if let Some(((a, b), text)) = picked.filter(|(_, t)| !t.is_empty()) {
            copy_text(h, text);
            h.editor.replace(a..b, "");
        }
    });
}

fn copy(id: &str) {
    with_editor(id, |h| {
        let text = h.editor.with(|e| e.selected_text().to_owned());
        if let Some(text) = text.filter(|t| !t.is_empty()) {
            copy_text(h, text);
        }
    });
}

fn paste(id: &str) {
    let Some(text) = clipboard_text() else { return };
    with_editor(id, |h| {
        if let Some((a, b)) = h.editor.with(|e| e.selection_range()) {
            let end = a + text.len();
            h.editor.replace_and_select(a..b, &text, end, end);
        }
    });
}

fn select_all(id: &str) {
    with_editor(id, |h| {
        let length = h.editor.text().len();
        h.editor.select(0, length);
    });
}

// ----- the menu ----------------------------------------------------------------------------------

/// The lines of a note's menu, as things are now.
pub fn menu_lines(id: &str) -> Vec<MenuLine> {
    let Some(note) = find(id) else {
        return Vec::new();
    };
    let s = store();
    let selected = s.menu_selection.get();
    let can_paste = clipboard_text().is_some();
    let all = untrack(screens);
    let (on, _) = shown_on(&note);
    let id: Rc<str> = id.into();
    let run = |f: fn(&str)| {
        let id = id.clone();
        move || f(&id)
    };
    let colours = NoteColor::ALL.into_iter().map(|c| {
        let id = id.clone();
        MenuLine::item(c.label(), move || change_note(&id, |n| n.color = c)).radio(note.color == c)
    });
    let several = all.len() > 1;
    let targets: Vec<MenuLine> = all
        .into_iter()
        .map(|screen| {
            let here = screen.name == on;
            let label = screen.name.clone();
            let id = id.clone();
            MenuLine::item(label, move || move_to_screen(&id, &screen)).radio(here)
        })
        .collect();
    let mut lines = vec![
        MenuLine::item("Cut", run(cut))
            .keys("Ctrl+X")
            .enabled(selected),
        MenuLine::item("Copy", run(copy))
            .keys("Ctrl+C")
            .enabled(selected),
        MenuLine::item("Paste", run(paste))
            .keys("Ctrl+V")
            .enabled(can_paste),
        MenuLine::separator(),
        MenuLine::item("Select all", run(select_all)).keys("Ctrl+A"),
        MenuLine::separator(),
    ];
    lines.extend(colours);
    lines.extend([
        MenuLine::separator(),
        MenuLine::submenu("Move to screen", targets).enabled(several),
        MenuLine::separator(),
        MenuLine::item("New note", run(add_beside)).keys("Ctrl+N"),
        MenuLine::item("Delete note", run(ask_delete)).keys("Ctrl+D"),
    ]);
    lines
}

// ----- the view ----------------------------------------------------------------------------------

/// The notes shown on one desktop: those of its screen, and those of a screen not connected
/// when it is the main screen.
pub fn view(desk: Desk) -> impl IntoView {
    let s = store();
    let me = desk.screen.get_untracked();
    let primary = memo(primary_output_name);
    let connected = memo(|| {
        outputs()
            .into_iter()
            .map(|o| o.name)
            .collect::<Vec<String>>()
    });
    for_each(
        move || {
            let primary = primary.get();
            connected.with(|connected| {
                s.notes.with(|n| {
                    n.iter()
                        .filter(|n| home(&n.screen, connected, &primary) == me)
                        .cloned()
                        .collect()
                })
            })
        },
        |note: &Note| note.id.clone(),
        move |note| note_view(note, desk),
    )
}

/// What a drag of the band started from: the note's place, the top left of its screen among the
/// others, and the box round all the screens.
#[derive(Clone, Copy, Default)]
struct Drag {
    from: (f32, f32),
    origin: (f32, f32),
    bounds: (f32, f32, f32, f32),
}

fn note_view(note: Note, desk: Desk) -> Div {
    let s = store();
    let id: Rc<str> = note.id.clone().into();
    let me = desk.screen.get_untracked();
    let area = desk.area;
    let place = signal((note.x, note.y));
    let size = signal((note.width, note.height));
    let dragging = signal(false);
    let colour = {
        let id = id.clone();
        memo(move || {
            s.notes.with(|n| {
                n.iter()
                    .find(|n| *n.id == *id)
                    .map_or(NoteColor::default(), |n| n.color)
            })
        })
    };
    let editor = editor_ref();
    let field_ref = node_ref();

    // The menu's layer reaches the editor through this, in this view's window.
    let serial = s.serials.get() + 1;
    s.serials.set(serial);
    if let Some(owner) = Owner::current() {
        s.editors.borrow_mut().insert(
            note.id.clone(),
            Handle {
                editor,
                owner,
                serial,
            },
        );
    }
    {
        let id = id.clone();
        on_cleanup(move || {
            let mut editors = store().editors.borrow_mut();
            if editors.get(&*id).is_some_and(|h| h.serial == serial) {
                editors.remove(&*id);
            }
        });
    }
    // The text typed before this view came (on another screen) and not written yet.
    let start = s
        .drafts
        .borrow()
        .get(&note.id)
        .cloned()
        .unwrap_or_else(|| note.text.clone());
    // A new note takes the keyboard once it shows.
    if untrack(|| s.last_added.get()) == note.id {
        set_timeout(Duration::ZERO, move || editor.focus());
    }

    // Where it shows: inside its screen, unless it is being dragged (it follows the pointer, past
    // the edge too). A note of an unplugged screen shows inside this one without moving.
    let shown_at = move || {
        let (x, y) = place.get();
        if dragging.get() {
            return (x, y);
        }
        let (w, h) = size.get();
        let (aw, ah) = area.get();
        if aw <= 0.0 || ah <= 0.0 {
            (x, y)
        } else {
            keep_inside(x, y, w, h, (aw, ah))
        }
    };

    let drag = Rc::new(Cell::new(Drag::default()));
    let band_id = id.clone();
    let band_me = me.clone();
    let band = div()
        .absolute()
        .left(1.0)
        .top(1.0)
        .right(1.0)
        .h(BAND)
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .px(6.0)
        .select_none()
        .cursor(CursorIcon::Move)
        .fill(move || {
            let p = colour.get().palette();
            vertical_gradient(&[(0.0, p.band_top), (1.0, p.band_bottom)])
        })
        .on_grab(move |g| match g.phase {
            GrabPhase::Start => {
                let from = untrack(shown_at);
                let all = untrack(screens);
                let origin = all
                    .iter()
                    .find(|s| s.name == band_me)
                    .map_or((0.0, 0.0), |s| (s.x, s.y));
                let (aw, ah) = area.get_untracked();
                let bounds =
                    bounds(&all).unwrap_or((origin.0, origin.1, origin.0 + aw, origin.1 + ah));
                drag.set(Drag {
                    from,
                    origin,
                    bounds,
                });
                batch(|| {
                    place.set(from);
                    dragging.set(true);
                });
            }
            GrabPhase::Move => {
                let d = drag.get();
                let (w, h) = size.get_untracked();
                let (left, top, right, bottom) = d.bounds;
                let x = (d.origin.0 + d.from.0 + g.total.x).min(right - w).max(left);
                let y = (d.origin.1 + d.from.1 + g.total.y).min(bottom - h).max(top);
                place.set((x - d.origin.0, y - d.origin.1));
            }
            GrabPhase::End => {
                dragging.set(false);
                if g.total.x == 0.0 && g.total.y == 0.0 {
                    return;
                }
                let d = drag.get();
                let (x, y) = place.get_untracked();
                let (w, h) = size.get_untracked();
                let all = untrack(screens);
                let (screen, x, y) = landing(&all, d.origin.0 + x, d.origin.1 + y, w, h)
                    .unwrap_or_else(|| (band_me.clone(), x, y));
                if screen == band_me {
                    place.set((x, y));
                }
                change_note(&band_id, |n| {
                    n.screen = screen;
                    n.x = x.round();
                    n.y = y.round();
                });
            }
            GrabPhase::Cancel => {
                dragging.set(false);
                place.set(drag.get().from);
            }
        })
        .child(band_button("+", colour, false, {
            let id = id.clone();
            move || add_beside(&id)
        }))
        .child(band_button("\u{00D7}", colour, true, {
            let id = id.clone();
            move || ask_delete(&id)
        }));

    let field = text_editor()
        .text(start)
        .editor_ref(editor)
        .node_ref(field_ref)
        .w_full()
        .h_full()
        .overflow_y_scroll()
        .bg(Color::TRANSPARENT)
        .border(0.0)
        .p(0.0)
        .text_size(14.0)
        .text_color(INK)
        .dyn_style(|s| {
            let face = format!("Segoe Print, Comic Neue, {}", font().0);
            s.font_family(FontFamily(face.into()))
        })
        .on_change({
            let id = id.clone();
            move |now: &str| typed(&id, now)
        })
        .on_focus_change({
            let id = id.clone();
            move |focused| {
                if focused {
                    store().editing.set_if_changed(id.to_string());
                } else {
                    // Whatever takes the keyboard next, what was typed is written now.
                    flush();
                }
            }
        })
        .on_key_down({
            let id = id.clone();
            move |e| {
                let ctrl = e.modifiers.primary();
                match &e.key {
                    Key::Named(NamedKey::Escape) => {
                        let s = store();
                        if s.confirming.get_untracked() == *id {
                            s.confirming.set(String::new());
                        } else {
                            field_ref.blur();
                            stop_editing();
                        }
                    }
                    key if ctrl && key.is_char('n') => add_beside(&id),
                    key if ctrl && key.is_char('d') => ask_delete(&id),
                    _ => return,
                }
                e.prevent_default();
            }
        });

    let sized_from = Rc::new(Cell::new((0.0f32, 0.0f32)));
    let corner_id = id.clone();
    let grip = div()
        .absolute()
        .right(0.0)
        .bottom(0.0)
        .w(14.0)
        .h(14.0)
        .flex()
        .items_end()
        .justify_end()
        .p(1.0)
        .cursor(CursorIcon::Move)
        .text_size(9.0)
        .dyn_style(move |s| s.text_color(colour.get().palette().grip))
        .on_grab(move |g| match g.phase {
            GrabPhase::Start => sized_from.set(size.get_untracked()),
            GrabPhase::Move => {
                let (w, h) = sized_from.get();
                size.set((
                    (w + g.total.x).max(MIN_WIDTH),
                    (h + g.total.y).max(MIN_HEIGHT),
                ));
            }
            GrabPhase::End => {
                let (w, h) = size.get_untracked();
                change_note(&corner_id, |n| {
                    n.width = w.round();
                    n.height = h.round();
                });
            }
            GrabPhase::Cancel => size.set(sized_from.get()),
        })
        .child("\u{25E2}");

    let asking = {
        let id = id.clone();
        move || s.confirming.with(|c| *c == *id)
    };
    let question_id = id.clone();
    let press_id = id.clone();
    div()
        .absolute()
        .dyn_style(move |s| {
            let (x, y) = shown_at();
            let (w, h) = size.get();
            s.left(x).top(y).w(w).h(h)
        })
        // A press brings it to the front; the secondary button opens its menu.
        .on_pointer_down(move |e| {
            raise(&press_id);
            if e.button == Some(PointerButton::Secondary) {
                e.stop_propagation();
                let selected = editor.with(|e| e.has_selection()).unwrap_or(false);
                store().menu_selection.set(selected);
                desk.open_note_menu(e.position, press_id.to_string());
            }
        })
        // A soft shadow under the sheet.
        .child(
            div()
                .absolute()
                .left(3.0)
                .top(3.0)
                .right(-3.0)
                .bottom(-4.0)
                .bg(SHADOW)
                .dyn_style(|s| s.rounded(corner(2.0))),
        )
        .child(
            div()
                .absolute()
                .inset(0.0)
                .border(1.0)
                .fill(move || {
                    let p = colour.get().palette();
                    vertical_gradient(&[(0.0, p.sheet_top), (1.0, p.sheet_bottom)])
                })
                .dyn_style(move |s| {
                    s.rounded(corner(1.0))
                        .border_color(colour.get().palette().border)
                }),
        )
        .child(band)
        .child(
            div()
                .absolute()
                .left(8.0)
                .top(BAND + 4.0)
                .right(8.0)
                .bottom(10.0)
                .child(field),
        )
        .child(grip)
        .child(show(asking, move || question(&question_id)))
}

/// Windows 7's question before a note with text goes, on the note itself.
fn question(id: &str) -> Div {
    let yes: Rc<str> = id.into();
    div()
        .absolute()
        .left(1.0)
        .top(BAND + 1.0)
        .right(1.0)
        .bottom(1.0)
        .bg(QUESTION_VEIL)
        .flex()
        .flex_col()
        .items_center()
        .justify_center()
        .gap(10.0)
        .p(10.0)
        .child(
            div()
                .text_size(13.0)
                .text_color(INK)
                .dyn_style(|s| s.font_family(font()))
                .child("Are you sure you want to delete this note?"),
        )
        .child(
            div()
                .flex()
                .flex_row()
                .gap(8.0)
                .child(cp_button("Yes", move || remove(&yes)))
                .child(cp_button("No", || store().confirming.set(String::new()))),
        )
}

/// The + or × of the band: the colour's ink at rest; under the pointer, red for the × (`close`)
/// and the text's ink for the +.
fn band_button(
    label: &'static str,
    colour: Memo<NoteColor>,
    close: bool,
    run: impl Fn() + 'static,
) -> Div {
    let ui = Interaction::new();
    div()
        .flex_none()
        .px(4.0)
        .text_size(17.0)
        .cursor(CursorIcon::Pointer)
        .interaction(ui)
        .dyn_style(move |s| {
            s.text_color(match (ui.hovered(), close) {
                (true, true) => CLOSE_HOT,
                (true, false) => INK,
                (false, _) => colour.get().palette().band_ink,
            })
        })
        .on_click(move |e| {
            e.stop_propagation();
            run();
        })
        .child(label)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn note(id: &str, text: &str) -> Note {
        Note {
            id: id.to_owned(),
            screen: "DP-1".to_owned(),
            x: 1.0,
            y: 2.0,
            width: NEW_WIDTH,
            height: NEW_HEIGHT,
            color: NoteColor::Yellow,
            text: text.to_owned(),
        }
    }

    fn screen(name: &str, x: f32, y: f32, width: f32, height: f32) -> Screen {
        Screen {
            name: name.to_owned(),
            x,
            y,
            width,
            height,
        }
    }

    #[test]
    fn notes_made_before_the_file_is_read_come_after_its_own() {
        let read = vec![note("a", "file"), note("b", "file")];
        let made = vec![note("c", "new"), note("a", "made")];
        let merged = merge(read, made);
        let ids: Vec<&str> = merged.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, ["a", "b", "c"]);
        assert_eq!(merged[0].text, "file");
    }

    #[test]
    fn an_older_writing_is_dropped() {
        assert!(newer(2, 1));
        assert!(!newer(1, 2));
        assert!(!newer(2, 2));
    }

    #[test]
    fn a_note_is_written_and_read_back_with_its_colour() {
        let mut n = note("a", "hello\nworld");
        n.color = NoteColor::Purple;
        assert_eq!(Note::from_json(&n.to_json(), "x"), Some(n));
        for c in NoteColor::ALL {
            assert_eq!(NoteColor::from_name(c.name()), Some(c));
        }
    }

    #[test]
    fn an_old_file_reads_with_defaults() {
        // As the shell wrote it before the colours, with a few broken entries.
        let old = r#"[{"id":"a","screen":"DP-1","x":10,"y":20,"width":220,"height":200,"text":"hi"},
                      {"id":"b","color":"chartreuse"},
                      {"screen":"HDMI-A-1","text":"no id"},
                      "not a note"]"#;
        let notes = parse(old).expect("a list");
        assert_eq!(notes.len(), 3);
        assert_eq!(notes[0].color, NoteColor::Yellow);
        assert_eq!((notes[0].x, notes[0].y), (10.0, 20.0));
        assert_eq!(notes[0].text, "hi");
        assert_eq!(notes[1].color, NoteColor::Yellow);
        assert_eq!((notes[1].width, notes[1].height), (NEW_WIDTH, NEW_HEIGHT));
        assert_eq!(notes[2].id, "restored-2");
        assert_eq!(notes[2].text, "no id");
    }

    #[test]
    fn a_file_that_is_not_a_list_is_not_read_as_empty() {
        assert_eq!(parse(""), None);
        assert_eq!(parse("{\"id\":\"a\"}"), None);
        assert_eq!(parse("[{\"id\":"), None);
        assert_eq!(parse("[]"), Some(Vec::new()));
    }

    #[test]
    fn typed_text_goes_into_its_note_and_a_gone_note_takes_none() {
        let mut notes = vec![note("a", "old"), note("b", "kept")];
        let drafts = HashMap::from([
            ("a".to_owned(), "new".to_owned()),
            ("gone".to_owned(), "lost".to_owned()),
        ]);
        apply_drafts(&mut notes, drafts);
        assert_eq!(notes[0].text, "new");
        assert_eq!(notes[1].text, "kept");
        assert_eq!(notes.len(), 2);
    }

    #[test]
    fn a_pressed_note_goes_on_top() {
        let mut notes = vec![note("a", ""), note("b", ""), note("c", "")];
        assert!(to_front(&mut notes, "a"));
        let ids: Vec<&str> = notes.iter().map(|n| n.id.as_str()).collect();
        assert_eq!(ids, ["b", "c", "a"]);
        assert!(!to_front(&mut notes, "a"));
        assert!(!to_front(&mut notes, "missing"));
    }

    #[test]
    fn a_note_of_a_screen_not_connected_shows_on_the_main_screen() {
        let connected = ["DP-1".to_owned(), "HDMI-A-1".to_owned()];
        assert_eq!(home("HDMI-A-1", &connected, "DP-1"), "HDMI-A-1");
        assert_eq!(home("DP-3", &connected, "DP-1"), "DP-1");
        assert_eq!(home("", &connected, "DP-1"), "DP-1");
    }

    #[test]
    fn a_dropped_note_goes_to_the_screen_that_holds_the_most_of_it() {
        // Two screens side by side, the right one higher and smaller.
        let all = [
            screen("DP-1", 0.0, 0.0, 1920.0, 1080.0),
            screen("HDMI-A-1", 1920.0, -200.0, 1280.0, 1024.0),
        ];
        // Mostly on the right one: its coordinates there.
        assert_eq!(
            landing(&all, 1850.0, 100.0, 220.0, 200.0),
            Some(("HDMI-A-1".to_owned(), 0.0, 300.0))
        );
        // Mostly on the left one: kept inside it.
        assert_eq!(
            landing(&all, 1800.0, 100.0, 220.0, 200.0),
            Some(("DP-1".to_owned(), 1700.0, 100.0))
        );
        // Under the right one, where no screen is: the nearest, kept inside it.
        assert_eq!(
            landing(&all, 2500.0, 900.0, 220.0, 200.0),
            Some(("HDMI-A-1".to_owned(), 580.0, 824.0))
        );
        assert_eq!(landing(&[], 0.0, 0.0, 10.0, 10.0), None);
    }

    #[test]
    fn the_box_round_the_screens() {
        let all = [
            screen("DP-1", 0.0, 0.0, 1920.0, 1080.0),
            screen("HDMI-A-1", 1920.0, -200.0, 1280.0, 1024.0),
        ];
        assert_eq!(bounds(&all), Some((0.0, -200.0, 3200.0, 1080.0)));
        assert_eq!(bounds(&[]), None);
    }

    #[test]
    fn a_note_bigger_than_its_screen_keeps_its_top_left_inside() {
        assert_eq!(
            keep_inside(50.0, 50.0, 300.0, 300.0, (200.0, 200.0)),
            (0.0, 0.0)
        );
        assert_eq!(
            keep_inside(-5.0, 900.0, 100.0, 100.0, (800.0, 600.0)),
            (0.0, 500.0)
        );
    }
}
