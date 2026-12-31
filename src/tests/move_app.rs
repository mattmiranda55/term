//! Moving a download to Applications, in folders that are gone after the test.

use std::cell::RefCell;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::mac;
use crate::move_app::Copy;

struct Folders(PathBuf);

impl Folders {
    fn new(name: &str) -> Folders {
        let root = std::env::temp_dir().join(format!("term-move-{name}-{}", std::process::id()));
        fs::create_dir_all(root.join("Downloads")).unwrap();
        fs::create_dir_all(root.join("Applications")).unwrap();
        Folders(root.canonicalize().unwrap())
    }

    /// An app whose program says `word`, marked the way a browser marks a download.
    fn app(&self, place: &str, word: &str) -> PathBuf {
        let app = self.0.join(place);
        fs::create_dir_all(app.join("Contents/MacOS")).unwrap();
        fs::write(app.join("Contents/MacOS/Term"), word).unwrap();
        assert!(Command::new("xattr").args(["-wr", "com.apple.quarantine", "0081;0;Test;"]).arg(&app).status().unwrap().success());
        app
    }

    fn word(&self, place: &str) -> Option<String> {
        fs::read_to_string(self.0.join(place).join("Contents/MacOS/Term")).ok()
    }

    fn places(&self) -> Vec<PathBuf> {
        vec![self.0.join("no such folder"), self.0.join("Applications")]
    }
}

impl Drop for Folders {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

fn program(app: &Path) -> PathBuf {
    app.join("Contents/MacOS/Term")
}

#[test]
fn a_download_moves_and_replaces_the_old_app() {
    let folders = Folders::new("replace");
    let copy = Copy::downloaded(&program(&folders.app("Downloads/Term 2.app", "new"))).unwrap();
    folders.app("Applications/Term.app", "old");
    let place = copy.place_in(&folders.places()).unwrap();
    assert_eq!(place, folders.0.join("Applications/Term.app"));
    let discarded = RefCell::new(Vec::new());
    let discard = |app: &Path| {
        discarded.borrow_mut().push(fs::read_to_string(program(app)).unwrap());
        fs::remove_dir_all(app)
    };
    copy.move_to(&place, discard).unwrap();
    assert_eq!(discarded.into_inner(), ["old", "new"]);
    assert_eq!((folders.word("Applications/Term.app").as_deref(), folders.word("Downloads/Term 2.app")), (Some("new"), None));
    assert!(!mac::has_attribute(&place, "com.apple.quarantine"));
    assert!(!mac::has_attribute(&program(&place), "com.apple.quarantine"));
    assert_eq!(fs::read_dir(folders.0.join("Applications")).unwrap().count(), 1);
}

#[test]
fn nothing_changes_when_the_old_app_cannot_go() {
    let folders = Folders::new("fail");
    let copy = Copy::downloaded(&program(&folders.app("Downloads/Term.app", "new"))).unwrap();
    folders.app("Applications/Term.app", "old");
    let place = copy.place_in(&folders.places()).unwrap();
    assert!(copy.move_to(&place, |_| Err(std::io::ErrorKind::PermissionDenied.into())).is_err());
    let words = (folders.word("Applications/Term.app"), folders.word("Downloads/Term.app"));
    assert_eq!(words, (Some("old".to_string()), Some("new".to_string())));
    assert_eq!(fs::read_dir(folders.0.join("Applications")).unwrap().count(), 1);
}

#[test]
fn only_a_download_outside_applications_moves() {
    let folders = Folders::new("where");
    let app = folders.app("Applications/Tools/Term.app", "there");
    assert_eq!(Copy::downloaded(&program(&app)).unwrap().place_in(&folders.places()), None);
    let app = folders.app("Downloads/Term.app", "built here");
    assert_eq!(Copy::downloaded(&program(&app)).unwrap().place_in(&[folders.0.join("no such folder")]), None);
    assert!(Command::new("xattr").args(["-cr"]).arg(&app).status().unwrap().success());
    assert_eq!(Copy::downloaded(&program(&app)), None);
    assert_eq!(Copy::downloaded(Path::new("/usr/local/bin/term")), None);
}
