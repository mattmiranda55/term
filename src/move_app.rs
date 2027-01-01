//! Offers to move a downloaded copy of Term to Applications, on macOS.

use std::io::{Error, Result};
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::app::Term;
use crate::{mac, system};

/// How the app is called there, even when the download got a name such as "Term 2".
const NAME: &str = "Term.app";
const QUARANTINE: &str = "com.apple.quarantine";

/// Where this copy of Term is. macOS runs many downloads from a hidden, read-only place.
#[derive(Clone, Debug, PartialEq)]
pub struct Copy {
    pub running: PathBuf,
    pub original: PathBuf,
}

impl Copy {
    /// None when Term does not run as an app, or was not downloaded.
    pub fn downloaded(program: &Path) -> Option<Copy> {
        let running = program.ancestors().nth(3).filter(|app| app.extension().is_some_and(|end| end == "app"))?;
        let original = mac::original_place(running);
        if original.is_none() && !mac::has_attribute(running, QUARANTINE) {
            return None;
        }
        Some(Copy { running: running.to_path_buf(), original: original.unwrap_or_else(|| running.to_path_buf()) })
    }

    /// The first of the folders that Term can write to. None when it is in one of them already.
    pub fn place_in(&self, folders: &[PathBuf]) -> Option<PathBuf> {
        if folders.iter().any(|folder| self.original.starts_with(folder)) {
            return None;
        }
        Some(folders.iter().find(|folder| mac::can_write(folder))?.join(NAME))
    }

    /// `discard` gets what is no longer needed: the app that was there, and then the download.
    pub fn move_to(&self, place: &Path, discard: impl Fn(&Path) -> Result<()>) -> Result<()> {
        // Next to where it goes, so that nothing there changes before the whole copy is done.
        let copy = place.with_file_name(format!(".Term-{}.app", std::process::id()));
        let moved = self.copy_to(&copy).and_then(|()| {
            if place.exists() {
                discard(place)?;
            }
            std::fs::rename(&copy, place)
        });
        if moved.is_err() {
            let _ = std::fs::remove_dir_all(&copy);
        } else {
            // Term may not be allowed to touch that folder. The download then stays, which does no harm.
            let _ = discard(&self.original);
        }
        moved
    }

    fn copy_to(&self, copy: &Path) -> Result<()> {
        run(Command::new("/usr/bin/ditto").arg(&self.running).arg(copy))?;
        // The user has allowed this app to open already. With the mark, macOS would ask again.
        run(Command::new("/usr/bin/xattr").args(["-dr", QUARANTINE]).arg(copy))
    }
}

fn run(command: &mut Command) -> Result<()> {
    let output = command.output()?;
    if output.status.success() { Ok(()) } else { Err(Error::other(String::from_utf8_lossy(&output.stderr).trim())) }
}

/// Asks once. Returns whether Term has moved, and has to quit so that the new copy can open.
pub fn offer(term: &mut Term) -> bool {
    if system::IS_DEV || system::is_offscreen() || !term.preferences.offers_to_move || mac::has_other_copies() {
        return false;
    }
    let Some(copy) = std::env::current_exe().ok().and_then(|program| Copy::downloaded(&program)) else { return false };
    let Some(home) = std::env::home_dir() else { return false };
    let Some(place) = copy.place_in(&["/Applications".into(), home.join("Applications")]) else { return false };
    let replaced = if place.exists() { " It replaces the copy of Term that is there." } else { "" };
    let detail = format!("Term moves out of {} and opens again.{replaced}", folder_name(&copy.original));
    if !system::ask("Move Term to Applications?", &detail, "Move", "Don't Move") {
        term.preferences.offers_to_move = false;
        term.preferences.save();
        return false;
    }
    match copy.move_to(&place, mac::trash).and_then(|()| open_after_quitting(&place)) {
        Ok(()) => true,
        Err(error) => {
            system::tell("Term could not move to Applications", &format!("{error}\n\nYou can drag it there in Finder."));
            false
        }
    }
}

fn folder_name(app: &Path) -> String {
    let name = app.parent().and_then(Path::file_name).map(|name| name.to_string_lossy().into_owned());
    name.unwrap_or_else(|| "its folder".to_string())
}

pub fn open_after_quitting(app: &Path) -> Result<()> {
    const SCRIPT: &str = r#"while kill -0 "$1" 2>/dev/null; do sleep 0.1; done; exec /usr/bin/open "$2""#;
    let process = std::process::id().to_string();
    Command::new("/bin/sh").args(["-c", SCRIPT, "sh", &process]).arg(app).spawn().map(|_| ())
}
