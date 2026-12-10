//! What a file is and what opens it: the MIME type of each file, guessed with the
//! shared-mime-info database when the folder is read, and the programs that open a type, from
//! their `MimeType=` and the `mimeapps.list` files, which are watched. See
//! `src/md/features/file-menu.md`.

use anti_webui::prelude::*;
use anti_webui::shell::prelude::*;
use std::cell::Cell;
use std::collections::{HashMap, VecDeque};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};

/// The type of a folder.
pub const FOLDER: &str = "inode/directory";
/// What a folder is called.
pub const FOLDER_DESCRIPTION: &str = "File folder";
/// How much of a file the guess reads: enough for the database's magic rules.
const HEAD: usize = 4096;

/// What the folder's reading learns of a file's type.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileType {
    /// The MIME type, never an alias: `text/plain`.
    pub mime: String,
    /// The type, then every type over it, then their aliases: what a program's `MimeType=` is
    /// matched with.
    pub types: Vec<String>,
    /// What the type is, as the database says: "Plain text document".
    pub description: String,
}

impl FileType {
    pub fn folder() -> Self {
        Self {
            mime: FOLDER.to_owned(),
            types: vec![FOLDER.to_owned()],
            description: FOLDER_DESCRIPTION.to_owned(),
        }
    }
}

// ----- the database (workers only) ---------------------------------------------------------------

struct Database {
    info: xdg_mime::SharedMimeInfo,
    /// Each type's parents, from the `subclasses` files.
    parents: HashMap<String, Vec<String>>,
    /// Each alias's type, from the `aliases` files.
    aliases: HashMap<String, String>,
    /// The `mime` folders, most important first: where the descriptions are.
    dirs: Vec<PathBuf>,
    descriptions: Mutex<HashMap<String, String>>,
}

static DATABASE: OnceLock<Database> = OnceLock::new();

fn env_dir(key: &str) -> Option<PathBuf> {
    std::env::var_os(key)
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
}

fn data_home() -> PathBuf {
    env_dir("XDG_DATA_HOME").unwrap_or_else(|| crate::apps::home_dir().join(".local/share"))
}

fn config_home() -> PathBuf {
    env_dir("XDG_CONFIG_HOME").unwrap_or_else(|| crate::apps::home_dir().join(".config"))
}

/// A `:` list of folders from the environment, else `fallback`.
fn dir_list(key: &str, fallback: &[&str]) -> Vec<PathBuf> {
    let dirs: Vec<PathBuf> = std::env::var(key)
        .unwrap_or_default()
        .split(':')
        .filter(|d| d.starts_with('/'))
        .map(PathBuf::from)
        .collect();
    if dirs.is_empty() {
        fallback.iter().map(PathBuf::from).collect()
    } else {
        dirs
    }
}

fn data_dirs() -> Vec<PathBuf> {
    dir_list("XDG_DATA_DIRS", &["/usr/local/share", "/usr/share"])
}

/// The database, read the first time. It reads the disk: on a worker only.
fn database() -> &'static Database {
    DATABASE.get_or_init(|| {
        let dirs: Vec<PathBuf> = std::iter::once(data_home())
            .chain(data_dirs())
            .map(|d| d.join("mime"))
            .collect();
        let mut parents: HashMap<String, Vec<String>> = HashMap::new();
        let mut aliases = HashMap::new();
        // The least important first, so that a more important folder's alias wins.
        for dir in dirs.iter().rev() {
            if let Ok(text) = std::fs::read_to_string(dir.join("subclasses")) {
                for (child, parent) in pairs(&text) {
                    let list = parents.entry(child.to_owned()).or_default();
                    if !list.iter().any(|p| p == parent) {
                        list.push(parent.to_owned());
                    }
                }
            }
            if let Ok(text) = std::fs::read_to_string(dir.join("aliases")) {
                for (alias, to) in pairs(&text) {
                    aliases.insert(alias.to_owned(), to.to_owned());
                }
            }
        }
        Database {
            info: xdg_mime::SharedMimeInfo::new(),
            parents,
            aliases,
            dirs,
            descriptions: Mutex::new(HashMap::new()),
        }
    })
}

/// The lines of a `subclasses` or `aliases` file: two words each.
fn pairs(text: &str) -> impl Iterator<Item = (&str, &str)> {
    text.lines().filter_map(|line| {
        let mut words = line.split_whitespace();
        let first = words.next().filter(|w| !w.starts_with('#'))?;
        Some((first, words.next()?))
    })
}

/// The type, every type over it (the `subclasses`, and `text/plain` over every `text/*`), then
/// the aliases of all of them, sorted.
fn lineage(
    mime: &str,
    parents: &HashMap<String, Vec<String>>,
    aliases: &HashMap<String, String>,
) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut queue = VecDeque::from([mime.to_owned()]);
    while let Some(t) = queue.pop_front() {
        if out.contains(&t) {
            continue;
        }
        if let Some(list) = parents.get(&t) {
            queue.extend(list.iter().cloned());
        }
        if t.starts_with("text/") && t != "text/plain" {
            queue.push_back("text/plain".to_owned());
        }
        out.push(t);
    }
    let mut extra: Vec<String> = aliases
        .iter()
        .filter(|(alias, to)| out.contains(to) && !out.contains(alias))
        .map(|(alias, _)| alias.clone())
        .collect();
    extra.sort();
    out.extend(extra);
    out
}

/// The first `<comment>` without a language of a type's XML file, as a sentence: "Plain text
/// document".
fn comment_of(xml: &str) -> Option<String> {
    let start = xml.find("<comment>")? + "<comment>".len();
    let end = start + xml[start..].find("</comment>")?;
    let text = xml[start..end]
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&");
    let mut chars = text.trim().chars();
    let first = chars.next()?;
    Some(first.to_uppercase().chain(chars).collect())
}

impl Database {
    fn canonical(&self, mime: &str) -> String {
        self.aliases
            .get(mime)
            .cloned()
            .unwrap_or_else(|| mime.to_owned())
    }

    fn description(&self, mime: &str, suffix: &str) -> String {
        if let Some(known) = self
            .descriptions
            .lock()
            .ok()
            .and_then(|d| d.get(mime).cloned())
        {
            return known;
        }
        let found = self.dirs.iter().find_map(|dir| {
            let xml = std::fs::read_to_string(dir.join(format!("{mime}.xml"))).ok()?;
            comment_of(&xml)
        });
        let description = match found {
            Some(d) => d,
            None if suffix.is_empty() => "File".to_owned(),
            None => format!("{} file", suffix.to_uppercase()),
        };
        if let Ok(mut d) = self.descriptions.lock() {
            d.insert(mime.to_owned(), description.clone());
        }
        description
    }
}

/// The type of the file at `path`, from its name and its first bytes; a folder's when `dir`.
/// It reads the disk: on a worker only.
pub fn of_file(path: &Path, dir: bool) -> FileType {
    if dir {
        return FileType::folder();
    }
    let db = database();
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    // The name and the bytes, not the metadata: an empty file would be `x-zerosize`, whatever
    // its name says.
    let mut head = Vec::new();
    if let Ok(file) = std::fs::File::open(path) {
        let _ = file.take(HEAD as u64).read_to_end(&mut head);
    }
    let mut guess = db.info.guess_mime_type();
    guess.file_name(&name);
    if !head.is_empty() {
        guess.data(&head);
    }
    let mime = db.canonical(guess.guess().mime_type().essence_str());
    let suffix = name
        .rfind('.')
        .filter(|&i| i > 0)
        .map_or("", |i| &name[i + 1..]);
    FileType {
        types: lineage(&mime, &db.parents, &db.aliases),
        description: db.description(&mime, suffix),
        mime,
    }
}

// ----- the associations (mimeapps.list) ----------------------------------------------------------

/// What the `mimeapps.list` files say, merged.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Associations {
    /// The programs to open a type with, best first, from the most important file that names
    /// the type.
    defaults: HashMap<String, Vec<String>>,
    /// Programs that open a type besides those that say so.
    added: HashMap<String, Vec<String>>,
    /// Programs that do not open a type, whatever they say.
    removed: HashMap<String, Vec<String>>,
}

/// The files, most important first, as the spec orders them.
fn mimeapps_paths() -> Vec<PathBuf> {
    let mut list = vec![config_home().join("mimeapps.list")];
    list.extend(
        dir_list("XDG_CONFIG_DIRS", &["/etc/xdg"])
            .into_iter()
            .map(|d| d.join("mimeapps.list")),
    );
    list.push(data_home().join("applications/mimeapps.list"));
    list.extend(
        data_dirs()
            .into_iter()
            .map(|d| d.join("applications/mimeapps.list")),
    );
    list
}

/// The files' texts merged, the most important first.
fn parse_associations(texts: &[String]) -> Associations {
    let mut a = Associations::default();
    for text in texts {
        let mut defaults_here: HashMap<String, Vec<String>> = HashMap::new();
        let mut section = "";
        for line in text.lines() {
            let line = line.trim();
            if line.starts_with('[') {
                section = line;
                continue;
            }
            let Some((mime, ids)) = line.split_once('=') else {
                continue;
            };
            let (mime, ids) = (mime.trim().to_owned(), ids.split(';'));
            let ids = ids
                .map(str::trim)
                .filter(|i| !i.is_empty())
                .map(String::from);
            let target = match section {
                "[Default Applications]" => defaults_here.entry(mime).or_default(),
                "[Added Associations]" => a.added.entry(mime).or_default(),
                "[Removed Associations]" => a.removed.entry(mime).or_default(),
                _ => continue,
            };
            for id in ids {
                if !target.contains(&id) {
                    target.push(id);
                }
            }
        }
        // A more important file's defaults for a type hide a less important one's.
        for (mime, ids) in defaults_here {
            a.defaults.entry(mime).or_insert(ids);
        }
    }
    a
}

/// Whether a program's `MimeType=` covers a file of `types`: a type of it, or a `type/*`.
fn covers(program: &[String], types: &[String]) -> bool {
    program.iter().any(|p| match p.strip_suffix("/*") {
        Some(group) => types.iter().any(|t| {
            t.split_once('/')
                .is_some_and(|(g, _)| g.eq_ignore_ascii_case(group))
        }),
        None => types.iter().any(|t| t.eq_ignore_ascii_case(p)),
    })
}

impl Associations {
    /// The default program of a file of `types`: the first `installed` one for the most exact
    /// type that names one.
    fn default_of(&self, types: &[String], installed: impl Fn(&str) -> bool) -> Option<String> {
        types.iter().find_map(|t| {
            self.defaults
                .get(t)?
                .iter()
                .find(|id| installed(id))
                .cloned()
        })
    }

    fn opens(&self, id: &str, program: &[String], types: &[String]) -> bool {
        let named = |map: &HashMap<String, Vec<String>>| {
            types
                .iter()
                .any(|t| map.get(t).is_some_and(|ids| ids.iter().any(|i| i == id)))
        };
        if named(&self.removed) {
            return false;
        }
        covers(program, types) || named(&self.added) || named(&self.defaults)
    }
}

// ----- the shared state (UI thread) --------------------------------------------------------------

struct State {
    associations: Signal<Associations>,
    /// `zip` is on `PATH`, for Send to's Compressed (zipped) folder.
    zip: Signal<bool>,
}

thread_local! {
    static STATE: Cell<Option<&'static State>> = const { Cell::new(None) };
}

fn state() -> &'static State {
    STATE.with(|cell| {
        cell.get().unwrap_or_else(|| {
            let (state, _) = create_root(|| {
                let state: &'static State = Box::leak(Box::new(State {
                    associations: signal(Associations::default()),
                    zip: signal(false),
                }));
                state
            });
            cell.set(Some(state));
            follow(state);
            state
        })
    })
}

/// Starts following the `mimeapps.list` files and looks for `zip`, for as long as the shell runs.
/// Call it from the shell's root; later calls do nothing.
pub fn install() {
    state();
}

fn follow(state: &'static State) {
    let to_ui = ui_channel(move |a: Associations| state.associations.set_if_changed(a));
    let _ = std::thread::Builder::new()
        .name("mimeapps watch".into())
        .spawn(move || {
            let paths = mimeapps_paths();
            // Set before the first read, so that a change during that read is not missed.
            let mut watch = crate::watch::Watch::files(&paths);
            loop {
                let texts: Vec<String> = paths
                    .iter()
                    .filter_map(|p| std::fs::read_to_string(p).ok())
                    .collect();
                to_ui.send(parse_associations(&texts));
                let Ok(watch) = watch.as_mut() else { return };
                if watch.wait(None).is_err() {
                    return;
                }
            }
        });
    // Under no owner: the screen that asked first may go, the answer is for all of them.
    crate::background::off_thread_in(
        None,
        || {
            std::env::var_os("PATH")
                .is_some_and(|path| std::env::split_paths(&path).any(|d| d.join("zip").is_file()))
        },
        move |found| state.zip.set(found),
    );
}

/// Whether `zip` is there to make a compressed folder.
pub fn zip_available() -> bool {
    state().zip.get_untracked()
}

/// The programs that open a file of `types`, its default one first, then by name; and the id
/// of that default. Reading it tracks the programs and the associations.
pub fn programs_for(types: &[String]) -> (Vec<Application>, Option<String>) {
    let all = apps().all();
    state().associations.with(|a| {
        let default = a.default_of(types, |id| all.iter().any(|p| p.id == id));
        let mut list: Vec<Application> = all
            .into_iter()
            .filter(|p| a.opens(&p.id, &p.mime_types, types))
            .collect();
        if let Some(i) = default
            .as_ref()
            .and_then(|d| list.iter().position(|p| p.id == *d))
        {
            let first = list.remove(i);
            list.insert(0, first);
        }
        (list, default)
    })
}

/// The programs that open every one of `files`, the default first when they share it.
pub fn common_programs(files: &[&FileType]) -> Vec<Application> {
    let Some((first, rest)) = files.split_first() else {
        return Vec::new();
    };
    let (mut list, default) = programs_for(&first.types);
    let mut same_default = true;
    for file in rest {
        let (others, theirs) = programs_for(&file.types);
        same_default &= theirs == default;
        list.retain(|p| others.iter().any(|o| o.id == p.id));
    }
    if !same_default && let Some(d) = &default {
        // Not the default of all of them: it goes back to its place by name.
        if let Some(i) = list.iter().position(|p| p.id == *d) {
            let program = list.remove(i);
            let at = list
                .iter()
                .position(|p| p.name.to_lowercase() > program.name.to_lowercase())
                .unwrap_or(list.len());
            list.insert(at, program);
        }
    }
    list
}

/// Makes the program `id` the default of each type, with `xdg-mime` on a worker. The watch sees
/// the file change, and the menus follow.
pub fn set_default(id: String, mimes: Vec<String>) {
    crate::background::off_thread(
        move || {
            for mime in mimes {
                let _ = std::process::Command::new("xdg-mime")
                    .args(["default", &id, &mime])
                    .stdin(std::process::Stdio::null())
                    .stdout(std::process::Stdio::null())
                    .stderr(std::process::Stdio::null())
                    .status();
            }
        },
        |()| {},
    );
}

/// Opens `paths` with `program`, in a scope of its own as every program the shell starts.
pub fn open_with(program: &Application, paths: Vec<PathBuf>) {
    let _ = program.open_files_in(paths, crate::spawn::scope_prefix(&program.name));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn a_type_reaches_its_parents_text_plain_and_aliases() {
        let parents: HashMap<String, Vec<String>> = [
            ("text/x-csrc", vec!["text/plain"]),
            (
                "application/x-shellscript",
                vec!["text/plain", "application/x-executable"],
            ),
        ]
        .into_iter()
        .map(|(k, v)| (k.to_owned(), strings(&v)))
        .collect();
        let aliases: HashMap<String, String> = [("text/x-c", "text/x-csrc")]
            .into_iter()
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .collect();
        assert_eq!(
            lineage("text/x-csrc", &parents, &aliases),
            ["text/x-csrc", "text/plain", "text/x-c"]
        );
        assert_eq!(
            lineage("text/markdown", &parents, &aliases),
            ["text/markdown", "text/plain"]
        );
        assert_eq!(
            lineage("application/x-shellscript", &parents, &aliases),
            [
                "application/x-shellscript",
                "text/plain",
                "application/x-executable"
            ]
        );
        assert_eq!(lineage("image/png", &parents, &aliases), ["image/png"]);
    }

    #[test]
    fn the_description_is_the_comment_without_a_language() {
        let xml = r#"<mime-type type="text/plain"><comment xml:lang="fr">document texte</comment><comment>plain text document</comment></mime-type>"#;
        // The first plain `<comment>`, not a translated one.
        assert_eq!(comment_of(xml).as_deref(), Some("Plain text document"));
        assert_eq!(
            comment_of("<comment>C &amp; C++ source</comment>").as_deref(),
            Some("C & C++ source")
        );
        assert_eq!(comment_of("<mime-type/>"), None);
    }

    #[test]
    fn the_most_important_file_decides_the_default() {
        let user = "[Default Applications]\ntext/plain=pad.desktop;\n[Added Associations]\ntext/plain=extra.desktop;\n[Removed Associations]\ntext/plain=gone.desktop;\n".to_owned();
        let system =
            "[Default Applications]\ntext/plain=edit.desktop\nimage/png=view.desktop;\n".to_owned();
        let a = parse_associations(&[user, system]);
        let types = strings(&["text/x-csrc", "text/plain"]);
        assert_eq!(
            a.default_of(&types, |_| true).as_deref(),
            Some("pad.desktop")
        );
        assert_eq!(
            a.default_of(&types, |id| id != "pad.desktop"),
            None,
            "a default that is not installed is skipped, and the system's is hidden"
        );
        assert_eq!(
            a.default_of(&strings(&["image/png"]), |_| true).as_deref(),
            Some("view.desktop")
        );
        let plain = strings(&["text/plain"]);
        assert!(a.opens("extra.desktop", &[], &plain));
        assert!(!a.opens("gone.desktop", &plain, &plain));
        assert!(a.opens("any.desktop", &strings(&["text/*"]), &types));
        assert!(!a.opens("any.desktop", &strings(&["image/*"]), &types));
    }
}
