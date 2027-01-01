//! Looks for updates, offers them in every window, and installs them while Term quits.

use std::fs;
#[cfg(target_os = "macos")]
use std::path::Path;
use std::path::PathBuf;
use std::process::Command;
use std::time::{Duration, SystemTime};

use rune::{AppHandle, Tx};
use rune_update::transport::UreqTransport;

use crate::app::Term;
use crate::release::{Release, Result, Source};
use crate::system;

const PAGE: &str = "https://github.com/mattmiranda55/term/releases/latest";
const DAY: Duration = Duration::from_secs(24 * 60 * 60);

#[derive(Default)]
pub struct Updates {
    pub found: Option<Release>,
    /// From the user's yes until Term quits.
    pub is_installing: bool,
    /// What is left to do once Term may quit.
    ready: Option<Ready>,
}

struct Ready {
    /// The copy of Term to replace. The installer on Windows knows where it is.
    #[cfg(target_os = "macos")]
    app: PathBuf,
    /// The unpacked app, or the installer on Windows.
    new: PathBuf,
}

/// Looks for updates now and once a day, when the user wants that.
pub fn watch(app: AppHandle<Term>) {
    std::thread::spawn(move || {
        loop {
            app.update(|term, _| {
                if term.preferences.checks_for_updates {
                    term.check_for_updates(false);
                }
            });
            // A thread does not count the time that the computer sleeps, so this looks at the clock.
            let last = SystemTime::now();
            while last.elapsed().is_ok_and(|passed| passed < DAY) {
                std::thread::sleep(DAY / 24);
            }
        }
    });
}

fn download_folder() -> PathBuf {
    std::env::temp_dir().join("term-update")
}

impl Term {
    /// Says what came out of it only when the user asked.
    fn check_for_updates(&mut self, asked: bool) {
        if self.updates.is_installing {
            return;
        }
        let app = self.app.clone();
        std::thread::spawn(move || {
            let found = Source::official().find(&UreqTransport::new(), env!("CARGO_PKG_VERSION"));
            app.update(move |term, tx| term.checked(found, asked, tx));
        });
    }

    pub fn checked(&mut self, found: Result<Option<Release>>, asked: bool, tx: &mut Tx) {
        match found {
            Ok(found) => {
                let is_new = found.is_some();
                self.updates.found = found;
                self.update_tray();
                if asked && is_new {
                    self.offer_update(tx);
                } else if asked {
                    system::tell("Term is up to date", &format!("{} is the newest version.", env!("CARGO_PKG_VERSION")));
                }
            }
            Err(error) if asked => system::tell("Term could not look for updates", &error.to_string()),
            // Most likely there is no connection. The next time is soon enough.
            Err(_) => {}
        }
    }

    /// What the menu does: offers the update that was found, or else looks for one.
    pub fn show_update(&mut self, tx: &mut Tx) {
        if self.updates.found.is_some() { self.offer_update(tx) } else { self.check_for_updates(true) }
    }

    /// Asks before it installs anything.
    pub fn offer_update(&mut self, tx: &mut Tx) {
        let Some(release) = self.updates.found.clone().filter(|_| !self.updates.is_installing) else { return };
        let Some(program) = installed() else {
            let question = format!("Term {} is out", release.version);
            let detail = "This copy of Term cannot update itself. You can download the new one from GitHub.";
            if system::ask(&question, detail, "Open Download Page", "Not Now") && tx.open_url(PAGE).is_err() {
                system::beep();
            }
            return;
        };
        let question = format!("Install Term {}?", release.version);
        let detail = "Term closes and opens again with the same windows and tabs. Programs that are running end.";
        if !system::ask(&question, detail, "Install", "Not Now") {
            return;
        }
        self.updates.is_installing = true;
        self.update_tray();
        let handle = self.app.clone();
        std::thread::spawn(move || {
            let ready = prepare(&release, program);
            handle.update(move |term, tx| match ready {
                Ok(ready) => {
                    term.updates.ready = Some(ready);
                    tx.request_quit();
                }
                Err(error) => {
                    term.cancel_update();
                    system::tell("The update was not installed", &error.to_string());
                }
            });
        });
    }

    /// The button offers the update again.
    fn cancel_update(&mut self) {
        self.updates.is_installing = false;
        self.update_tray();
    }

    /// Runs when the user does not want to quit. An update that is still downloading goes on.
    pub fn postpone_update(&mut self) {
        if let Some(ready) = self.updates.ready.take() {
            ready.discard();
            self.cancel_update();
        }
    }

    /// Runs when nothing keeps Term from quitting. Returns whether it still may.
    pub fn finish_update(&mut self) -> bool {
        let Some(ready) = self.updates.ready.take() else { return true };
        let Err(error) = ready.install() else { return true };
        self.cancel_update();
        system::tell("The update was not installed", &error.to_string());
        false
    }
}

/// Downloads the release and does everything that can be done before Term quits.
#[cfg(target_os = "macos")]
fn prepare(release: &Release, app: PathBuf) -> Result<Ready> {
    let download = release.download(&UreqTransport::new(), &download_folder())?;
    let new = unpack(&download, &app);
    let _ = fs::remove_dir_all(download_folder());
    Ok(Ready { new: new?, app })
}

#[cfg(windows)]
fn prepare(release: &Release, _: PathBuf) -> Result<Ready> {
    Ok(Ready { new: release.download(&UreqTransport::new(), &download_folder())? })
}

impl Ready {
    #[cfg(target_os = "macos")]
    fn install(&self) -> Result<()> {
        replace(&self.app, &self.new)?;
        Ok(crate::move_app::open_after_quitting(&self.app)?)
    }

    /// The installer waits until Term has quit, and opens it again.
    #[cfg(windows)]
    fn install(&self) -> Result<()> {
        let wait = format!("/UPDATE={}", std::process::id());
        Command::new(&self.new).args(["/VERYSILENT", "/SUPPRESSMSGBOXES", "/NORESTART", &wait]).spawn()?;
        Ok(())
    }

    /// Both are alone in a folder that was made for them.
    fn discard(&self) {
        let _ = fs::remove_dir_all(self.new.parent().unwrap());
    }
}

/// The installed copy of Term that is running. None when it cannot replace itself: then it does not run as an app, or
/// was not installed, or is in a folder that it may not change.
fn installed() -> Option<PathBuf> {
    if system::IS_DEV {
        return None;
    }
    let program = std::env::current_exe().ok()?;
    #[cfg(target_os = "macos")]
    {
        let app = program.ancestors().nth(3).filter(|app| app.extension().is_some_and(|end| end == "app"))?;
        (crate::mac::original_place(app).is_none() && crate::mac::can_write(app.parent()?)).then(|| app.to_path_buf())
    }
    #[cfg(windows)]
    program.with_file_name("unins000.exe").exists().then_some(program)
}

/// Unpacks the download next to the app, so that nothing of the app changes before all of it is there.
#[cfg(target_os = "macos")]
pub fn unpack(download: &Path, app: &Path) -> Result<PathBuf> {
    let folder = app.with_file_name(".Term-update");
    if folder.exists() {
        fs::remove_dir_all(&folder)?;
    }
    let new = folder.join("Term.app");
    let unpacked = run(Command::new("/usr/bin/ditto").args(["-x", "-k"]).arg(download).arg(&folder))
        .and_then(|()| run(Command::new("/usr/bin/codesign").args(["--verify", "--strict"]).arg(&new)));
    if let Err(error) = unpacked {
        let _ = fs::remove_dir_all(&folder);
        return Err(error);
    }
    Ok(new)
}

/// Puts the unpacked app in the place of the old one, which stays when that fails.
#[cfg(target_os = "macos")]
pub fn replace(app: &Path, new: &Path) -> Result<()> {
    let old = new.with_file_name("Old.app");
    let replaced = fs::rename(app, &old).and_then(|()| {
        fs::rename(new, app).inspect_err(|_| {
            let _ = fs::rename(&old, app);
        })
    });
    // The old app is only still here when the new one could not take its place, and neither could the old one again.
    if app.exists() {
        let _ = fs::remove_dir_all(new.parent().unwrap());
    }
    Ok(replaced?)
}

#[cfg(target_os = "macos")]
fn run(command: &mut Command) -> Result<()> {
    let output = command.output()?;
    if output.status.success() { Ok(()) } else { Err(String::from_utf8_lossy(&output.stderr).trim().into()) }
}
