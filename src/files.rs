//! Finds file names in terminal text and opens the files in an editor.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use crate::system;

/// A file or folder on this machine, and the place in it.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub path: PathBuf,
    pub line: Option<u32>,
    pub column: Option<u32>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Editor {
    VsCode,
    Cursor,
    Zed,
    /// The app that the system uses for plain text.
    Standard,
}

impl Editor {
    pub const ALL: [Editor; 4] = [Editor::VsCode, Editor::Cursor, Editor::Zed, Editor::Standard];

    pub fn name(self) -> &'static str {
        match self {
            Editor::VsCode => "VS Code",
            Editor::Cursor => "Cursor",
            Editor::Zed => "Zed",
            Editor::Standard => "Text editor",
        }
    }

    /// Saved in the settings, so it must not change.
    pub fn id(self) -> &'static str {
        match self {
            Editor::VsCode => "vscode",
            Editor::Cursor => "cursor",
            Editor::Zed => "zed",
            Editor::Standard => "standard",
        }
    }

    /// The program inside the app that opens a file at a line.
    #[cfg(target_os = "macos")]
    fn program(self) -> Option<PathBuf> {
        let inside = match self {
            Editor::VsCode => "Visual Studio Code.app/Contents/Resources/app/bin/code",
            Editor::Cursor => "Cursor.app/Contents/Resources/app/bin/cursor",
            Editor::Zed => "Zed.app/Contents/MacOS/cli",
            Editor::Standard => return Some(PathBuf::from("/usr/bin/open")),
        };
        // What is installed here must not change the tests or the pictures.
        if system::is_offscreen() {
            return Some(Path::new("/Applications").join(inside));
        }
        let folders = [PathBuf::from("/Applications"), std::env::home_dir().unwrap().join("Applications")];
        folders.into_iter().map(|folder| folder.join(inside)).find(|program| program.is_file())
    }

    #[cfg(windows)]
    fn program(self) -> Option<PathBuf> {
        let places: &[(&str, &str)] = match self {
            Editor::VsCode => &[
                ("LOCALAPPDATA", r"Programs\Microsoft VS Code\Code.exe"),
                ("ProgramFiles", r"Microsoft VS Code\Code.exe"),
            ],
            Editor::Cursor => &[("LOCALAPPDATA", r"Programs\cursor\Cursor.exe")],
            Editor::Zed => &[("LOCALAPPDATA", r"Programs\Zed\bin\zed.exe")],
            Editor::Standard => &[("SystemRoot", r"System32\notepad.exe")],
        };
        let mut places = places.iter().filter_map(|(folder, inside)| Some(Path::new(&std::env::var(folder).ok()?).join(inside)));
        places.find(|program| program.is_file())
    }

    pub fn installed() -> Vec<Editor> {
        Editor::ALL.into_iter().filter(|editor| editor.program().is_some()).collect()
    }
}

/// Explorer reads what follows in its own way, so these words must reach it as they are.
const SELECT: &str = "/select,";

/// The words that open a place. Terminal output picks the place, so a file is only ever shown in an editor and never
/// started, and a folder is only selected in Finder or Explorer because an app is a folder too.
fn command(place: &Place, editor: Editor) -> Option<Vec<String>> {
    let path = place.path.to_str()?.to_string();
    if place.path.is_dir() {
        return if cfg!(windows) {
            Some(vec![format!(r"{}\explorer.exe", std::env::var("SystemRoot").ok()?), format!("{SELECT}\"{path}\"")])
        } else {
            Some(vec!["/usr/bin/open".to_string(), "-R".to_string(), path])
        };
    }
    if !place.path.is_file() {
        return None;
    }
    let program = editor.program()?.to_str()?.to_string();
    let place = [Some(path.clone()), place.line.map(|line| line.to_string()), place.column.map(|column| column.to_string())];
    let place = place.into_iter().flatten().collect::<Vec<_>>().join(":");
    Some(match editor {
        Editor::Standard if cfg!(windows) => vec![program, path],
        Editor::Standard => vec![program, "-t".to_string(), path],
        Editor::VsCode | Editor::Cursor => vec![program, "--goto".to_string(), place],
        Editor::Zed => vec![program, place],
    })
}

/// Returns whether the place can be opened.
pub fn open(place: &Place, editor: Editor) -> bool {
    let Some(words) = command(place, editor) else { return false };
    #[cfg(test)]
    tests::OPENED.with_borrow_mut(|opened| opened.push(words.clone()));
    if system::is_offscreen() {
        return true;
    }
    let mut command = Command::new(&words[0]);
    for word in &words[1..] {
        #[cfg(windows)]
        if word.starts_with(SELECT) {
            std::os::windows::process::CommandExt::raw_arg(&mut command, word);
            continue;
        }
        command.arg(word);
    }
    let quiet = || Stdio::null();
    let Ok(mut child) = command.stdin(quiet()).stdout(quiet()).stderr(quiet()).spawn() else { return false };
    std::thread::spawn(move || child.wait());
    true
}

/// A name as this system writes it. On Windows, looking for a file on another machine would already send it the user's
/// name and a form of the password, and any program can print such a name. So those are never looked for.
pub fn local(name: &str, is_windows: bool) -> Option<String> {
    if !is_windows {
        return Some(name.to_string());
    }
    let is_slash = |letter: char| letter == '/' || letter == '\\';
    if name.contains('?') || name.starts_with(is_slash) && name[1..].starts_with(is_slash) {
        return None;
    }
    // Git Bash writes C:\Users as /c/Users.
    let mut letters = name.chars();
    match (letters.next(), letters.next(), letters.next()) {
        (Some('/'), Some(drive), Some('/')) if drive.is_ascii_alphabetic() => Some(format!("{drive}:{}", &name[2..])),
        _ => Some(name.to_string()),
    }
}

/// Whether a name starts as C:\ or C:/ does.
fn has_drive(name: &str) -> bool {
    matches!(name.as_bytes(), [drive, b':', b'/' | b'\\', ..] if drive.is_ascii_alphabetic())
}

/// The name and the numbers in `src/app.rs:42:7` and `src/app.rs(42,7)`.
pub fn split_place(word: &str) -> Option<(&str, &str)> {
    let skipped = if has_drive(word) { 2 } else { 0 };
    let end = skipped + word[skipped..].find(':').or_else(|| word[skipped..].find('('))?;
    Some((&word[..end], &word[end + 1..]))
}

/// Where the names in a terminal's text start from.
pub struct Folders {
    all: Vec<PathBuf>,
}

impl Folders {
    pub fn new(current: &str) -> Folders {
        let current = PathBuf::from(current);
        // Git and most build tools print names from the top of the repository.
        let top = current.ancestors().skip(1).find(|folder| folder.join(".git").exists()).map(Path::to_path_buf);
        Folders { all: [Some(current), top].into_iter().flatten().collect() }
    }

    fn find(&self, name: &str) -> Option<PathBuf> {
        if !name.chars().any(char::is_alphanumeric) {
            return None;
        }
        let exists = |path: PathBuf| path.exists().then_some(path);
        if let Some(rest) = name.strip_prefix("~/") {
            return exists(std::env::home_dir().unwrap().join(local(rest, cfg!(windows))?));
        }
        // A diff names both sides, as a/src/main.rs and b/src/main.rs.
        let side = name.strip_prefix("a/").or(name.strip_prefix("b/"));
        let names = [Some(name), side].into_iter().flatten().filter_map(|name| local(name, cfg!(windows)));
        names.flat_map(|name| self.all.iter().map(move |folder| folder.join(&name))).find_map(exists)
    }

    /// The file that a word names, with or without a line.
    fn place(&self, word: &str) -> Option<Place> {
        if let Some(path) = self.find(word) {
            return Some(Place { path, line: None, column: None });
        }
        let (name, rest) = split_place(word)?;
        let mut numbers = rest.split([':', ',', ')']).map_while(|number| number.parse().ok());
        Some(Place { path: self.find(name)?, line: numbers.next(), column: numbers.next() })
    }

    /// The start and end of the file name around `index`.
    pub fn at(&self, text: &[char], index: usize) -> Option<(usize, usize, Place)> {
        // From the longest word to the shortest, because names can have any of these letters.
        let ends: [fn(char) -> bool; 3] = [
            |letter| "\"`<>|".contains(letter),
            |letter| "\"`<>|'=,;".contains(letter),
            |letter| "\"`<>|'=,;()[]{}".contains(letter),
        ];
        ends.into_iter().find_map(|is_end| {
            let is_part = |letter: &&char| !letter.is_whitespace() && !letter.is_control() && !is_end(**letter);
            let mut start = index - text[..index].iter().rev().take_while(is_part).count();
            let mut end = index + text[index..].iter().take_while(is_part).count();
            loop {
                if !(start..end).contains(&index) {
                    return None;
                }
                let word: String = text[start..end].iter().collect();
                if let Some(place) = self.place(&word) {
                    return Some((start, end, place));
                }
                if ".,;:!?')*]}".contains(text[end - 1]) {
                    end -= 1;
                } else if "('*[{".contains(text[start]) {
                    start += 1;
                } else {
                    return None;
                }
            }
        })
    }
}

/// The file that a `file://` link names, when it is on this machine.
pub fn from_address(address: &str) -> Option<Place> {
    let (host, path) = address.strip_prefix("file://")?.split_once('/')?;
    if !host.is_empty() && host != "localhost" && !host.eq_ignore_ascii_case(&system::host_name()) {
        return None;
    }
    let path = decoded(path)?;
    let path = if cfg!(windows) && has_drive(&path) { path } else { format!("/{path}") };
    let path = PathBuf::from(local(&path, cfg!(windows))?);
    path.exists().then_some(Place { path, line: None, column: None })
}

/// Replaces codes such as %20.
fn decoded(text: &str) -> Option<String> {
    let mut parts = text.split('%');
    let mut bytes = parts.next()?.as_bytes().to_vec();
    for part in parts {
        bytes.push(u8::from_str_radix(part.get(..2)?, 16).ok()?);
        bytes.extend(part[2..].bytes());
    }
    String::from_utf8(bytes).ok()
}

/// Remembers what would open during tests.
#[cfg(test)]
pub mod tests {
    use std::cell::RefCell;

    thread_local! {
        pub static OPENED: RefCell<Vec<Vec<String>>> = const { RefCell::new(Vec::new()) };
    }

    /// Every command since the last call.
    pub fn opened() -> Vec<String> {
        OPENED.take().iter().map(|words| words.join(" ")).collect()
    }
}
