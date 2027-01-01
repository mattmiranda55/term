//! Opening the files that a terminal names.

use std::path::PathBuf;

use super::desk::COMMAND;
use super::input::Screen;
use crate::files::tests::opened;
use crate::files::{Editor, Folders, from_address, local, split_place};
use crate::session::Kind;
use crate::ssh::Target;

const CODE: &str = "/Applications/Visual Studio Code.app/Contents/Resources/app/bin/code --goto";

/// A repository with a few files, removed at the end.
struct Repository(PathBuf);

impl Repository {
    fn new(name: &str) -> Repository {
        let top = std::env::temp_dir().join(format!("term-files-{name}-{}", std::process::id()));
        for folder in [".git", "src/[id]", "Evil.app/Contents"] {
            std::fs::create_dir_all(top.join(folder)).unwrap();
        }
        for file in ["src/app.rs", "src/[id]/page.tsx", "Makefile", "run.command"] {
            std::fs::write(top.join(file), "").unwrap();
        }
        Repository(top)
    }

    fn folder(&self, name: &str) -> String {
        self.0.join(name).to_str().unwrap().to_string()
    }
}

impl Drop for Repository {
    fn drop(&mut self) {
        std::fs::remove_dir_all(&self.0).unwrap();
    }
}

/// The part of the text that is a file name at the first `^`, with its path and place.
fn found(repository: &Repository, folder: &str, text: &str) -> Option<(String, String, Option<u32>, Option<u32>)> {
    let index = text.find('^').unwrap();
    let text: Vec<char> = text.replacen('^', "", 1).chars().collect();
    let (start, end, place) = Folders::new(&repository.folder(folder)).at(&text, index)?;
    let path = place.path.strip_prefix(&repository.0).unwrap().to_str().unwrap().to_string();
    Some((text[start..end].iter().collect(), path, place.line, place.column))
}

#[test]
fn file_names_are_found_in_the_output_of_tools() {
    let repository = Repository::new("names");
    let app = |word: &str, line, column| Some((word.to_string(), "src/app.rs".to_string(), line, column));
    let at = |text: &str| found(&repository, "", text);
    assert_eq!(at("  --> src/^app.rs:42:7"), app("src/app.rs:42:7", Some(42), Some(7)));
    assert_eq!(at("src/^app.rs:42:fn main() {"), app("src/app.rs:42:fn", Some(42), None));
    assert_eq!(at("src/a^pp.rs(4,9): error"), app("src/app.rs(4,9)", Some(4), Some(9)));
    assert_eq!(at("see (src/a^pp.rs)."), app("src/app.rs", None, None));
    assert_eq!(at("--file=src/a^pp.rs,"), app("src/app.rs", None, None));
    assert_eq!(at("+++ b/src/a^pp.rs"), app("b/src/app.rs", None, None));
    assert_eq!(at("src/[id]/pa^ge.tsx:3").unwrap().1, "src/[id]/page.tsx");
    assert_eq!(at("src/g^one.rs"), None);
    assert_eq!(at("a ^. b"), None);
    assert_eq!(at("src/app.rs ^ x"), None);
    // Git names files from the top of the repository, whatever folder the shell is in.
    assert_eq!(found(&repository, "src", "src/a^pp.rs"), app("src/app.rs", None, None));
    assert_eq!(found(&repository, "src", "a^pp.rs"), app("app.rs", None, None));
}

/// Runs on every system, because only the names count.
#[test]
fn names_on_windows_stay_on_this_machine() {
    let on_windows = |name| local(name, true);
    for elsewhere in [r"\\web1\share\a", "//web1/share/a", r"/\web1\a", r"\\?\UNC\web1\a", r"\??\UNC\web1\a", r"\\.\pipe\a"] {
        assert_eq!(on_windows(elsewhere), None, "{elsewhere}");
    }
    assert_eq!(on_windows("/c/dev/shop/a.rs").unwrap(), "c:/dev/shop/a.rs");
    assert_eq!(on_windows(r"src\a.rs").unwrap(), r"src\a.rs");
    assert_eq!(on_windows("/").unwrap(), "/");
    assert_eq!(local("//a", false).unwrap(), "//a");
    assert_eq!(split_place(r"C:\dev\a.rs:42:7"), Some((r"C:\dev\a.rs", "42:7")));
    assert_eq!(split_place(r"C:\dev\a.rs(4,9)"), Some((r"C:\dev\a.rs", "4,9)")));
    assert_eq!(split_place(r"C:\dev\a.rs"), None);
    assert_eq!(split_place("a:42"), Some(("a", "42")));
}

#[test]
fn a_link_to_a_file_must_be_on_this_machine() {
    let repository = Repository::new("address");
    let spaced = repository.0.join("two words");
    std::fs::write(&spaced, "").unwrap();
    let path = |address: String| from_address(&address).map(|place| place.path);
    assert_eq!(path(format!("file://{}", repository.folder("two%20words"))), Some(spaced.clone()));
    assert_eq!(path(format!("file://localhost{}", repository.folder("two%20words"))), Some(spaced));
    assert_eq!(path(format!("file://elsewhere{}", repository.folder("Makefile"))), None);
    assert_eq!(path("file:///100%".to_string()), None);
}

#[test]
#[cfg(target_os = "macos")]
fn command_click_opens_files_in_the_editor() {
    let repository = Repository::new("click");
    let mut screen = Screen::showing("src/app.rs:42:7 Evil.app run.command");
    screen.pane().session.location = repository.folder("");
    let top = repository.folder("");
    screen.click(3, 0);
    assert!(opened().is_empty(), "a plain click opens nothing");
    screen.hold(COMMAND);
    screen.click(3, 0);
    assert_eq!(opened(), [format!("{CODE} {top}src/app.rs:42:7")]);
    // An app is only shown in Finder, and a script opens as text.
    screen.click(18, 0);
    screen.desk.runtime.state.preferences.editor = Editor::Standard;
    screen.click(28, 0);
    assert_eq!(opened(), [format!("/usr/bin/open -R {top}Evil.app"), format!("/usr/bin/open -t {top}run.command")]);
}

#[test]
fn files_on_another_machine_do_not_open() {
    let repository = Repository::new("remote");
    let mut screen = Screen::showing("Makefile");
    let session = &mut screen.pane().session;
    session.location = repository.folder("");
    (session.kind, session.target) = (Kind::Remote, Some(Target { host: "web1".to_string(), ..Target::default() }));
    screen.hold(COMMAND);
    screen.click(3, 0);
    assert!(opened().is_empty());
}
