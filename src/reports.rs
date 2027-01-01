//! Knows when commands start and end, for the alerts about long ones. Some shells tell it (OSC 133), and zsh and bash do
//! after a few lines in their setup. In the others, Term watches the programs that run.

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use rune::{El, ScrollSpec, Tx, col, el, row, text};
use rune_kit_core::{Button, ButtonVariant, Dialog, Kit};

use crate::app::Term;
use crate::jump::THIS_MACHINE;
use crate::pane;
use crate::process::Watched;
use crate::shell::{Finished, LONG_COMMAND, Shell};
use crate::shells;
use crate::system;

const FIRST: &str = "# >>> Term >>>";
const LAST: &str = "# <<< Term <<<";

const ZSH: &str = include_str!("setup/term.zsh");
const BASH: &str = include_str!("setup/term.bash");

/// The file that a shell reads when it starts, and the lines that Term adds to it.
#[derive(Clone, Debug, PartialEq)]
pub struct Setup {
    pub file: PathBuf,
    pub lines: &'static str,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Support {
    /// Nothing. The shell tells about its commands on its own, or Term watches its programs.
    Nothing,
    Lines(Setup),
}

/// The question before Term changes the user's file.
pub struct Question {
    setup: Setup,
    shows_lines: bool,
}

/// The program in a shell that does not tell about its commands.
pub struct Watch {
    process: i32,
    program: Watched,
    command: Vec<String>,
    since: Instant,
}

impl Watch {
    /// Call this often. Returns the program that was there the last time, when it took long and has ended.
    pub fn look(watch: &mut Option<Watch>, shell: &Shell) -> Option<Finished> {
        let now = shell.program().filter(|_| !shell.tells_commands());
        if watch.as_ref().map(|watch| watch.process) == now {
            // A program starts as a copy of the shell, and turns into the program a moment later.
            if let Some(watch) = watch
                && shell.command().as_ref() == Some(&watch.command)
                && let Some(command) = shell.running_command()
            {
                watch.command = command;
            }
            return None;
        }
        let start = |process| {
            let (program, command) = (Watched::new(process)?, shell.running_command()?);
            Some(Watch { process, program, command, since: Instant::now() })
        };
        let old = std::mem::replace(watch, now.and_then(start))?;
        let took = old.since.elapsed();
        // One that was stopped or went to the background is still there.
        let has_failed = old.program.has_failed()?;
        (took >= LONG_COMMAND).then_some(Finished { command: old.command.join(" "), has_failed, took })
    }
}

/// What a shell needs to tell about its commands.
pub fn support(shell: &str, home: &Path) -> Support {
    let name = Path::new(shell).file_stem().map(|name| name.to_string_lossy().to_lowercase()).unwrap_or_default();
    match name.as_str() {
        "zsh" => {
            // The user can keep zsh's files somewhere else.
            let folder = ask(shell, "print -rn -- $ZDOTDIR", home).filter(|folder| !folder.is_empty());
            let folder = folder.map_or_else(|| home.to_path_buf(), PathBuf::from);
            Support::Lines(Setup { file: folder.join(".zshrc"), lines: ZSH })
        }
        "bash" => {
            let version = ask(shell, "echo $((BASH_VERSINFO[0] * 100 + BASH_VERSINFO[1]))", home);
            // An older one, such as the one that comes with macOS, cannot tell.
            if version.and_then(|version| version.trim().parse::<u32>().ok()).is_none_or(|version| version < 404) {
                return Support::Nothing;
            }
            // Term starts bash as a login shell, which reads only the first of these.
            let files = [".bash_profile", ".bash_login", ".profile"].map(|name| home.join(name));
            let file = files.iter().find(|file| file.exists()).unwrap_or(&files[0]).clone();
            Support::Lines(Setup { file, lines: BASH })
        }
        // Fish tells on its own since version 4.
        _ => Support::Nothing,
    }
}

fn ask(shell: &str, question: &str, home: &Path) -> Option<String> {
    let output = Command::new(shell).args(["-c", question]).env("HOME", home).output().ok()?;
    output.status.success().then(|| String::from_utf8_lossy(&output.stdout).into_owned())
}

impl Setup {
    fn read(&self) -> Result<String, String> {
        match fs::read_to_string(&self.file) {
            Ok(text) => Ok(text),
            Err(error) if error.kind() == ErrorKind::NotFound => Ok(String::new()),
            Err(error) => Err(format!("{} could not be read: {error}", self.file.display())),
        }
    }

    /// Whether the file has the lines, also those of another version of Term.
    pub fn is_done(&self) -> Result<bool, String> {
        Ok(self.read()?.contains(FIRST))
    }

    /// The file as the user would write it.
    fn name(&self) -> String {
        let inside = std::env::home_dir().and_then(|home| self.file.strip_prefix(home).ok().map(Path::to_path_buf));
        inside.map_or_else(|| self.file.display().to_string(), |inside| format!("~/{}", inside.display()))
    }

    /// Adds to the end of the file, and leaves the rest of it as it is.
    pub fn add(&self) -> Result<(), String> {
        let text = self.read()?;
        let gap = if text.is_empty() { "" } else if text.ends_with('\n') { "\n" } else { "\n\n" };
        let write = || -> std::io::Result<()> {
            let mut file = fs::OpenOptions::new().create(true).append(true).open(&self.file)?;
            file.write_all(format!("{gap}{}", self.lines).as_bytes())
        };
        write().map_err(|error| format!("{} could not be changed: {error}", self.file.display()))
    }

    /// Takes out Term's lines, and the empty line before them.
    pub fn remove(&self) -> Result<(), String> {
        let text = self.read()?;
        let Some(start) = text.find(FIRST) else { return Ok(()) };
        let Some(length) = text[start..].find(LAST) else {
            return Err(format!("{} was changed by hand. Remove Term's lines from it yourself.", self.file.display()));
        };
        let after = text[start + length + LAST.len()..].trim_start_matches('\n');
        let before = text[..start].trim_end_matches('\n');
        let kept = match (before.is_empty(), after.is_empty()) {
            (true, _) => after.to_string(),
            (false, true) => format!("{before}\n"),
            (false, false) => format!("{before}\n\n{after}"),
        };
        // Not through a new file, because the user's can be a link to one in a repository.
        fs::write(&self.file, kept).map_err(|error| format!("{} could not be changed: {error}", self.file.display()))
    }
}

impl Term {
    /// Asks before it changes the user's file. Without that change, the alerts stay off.
    pub fn toggle_command_alerts(&mut self) {
        let home = std::env::home_dir().unwrap();
        let shell = shells::path(self.preferences.shell.as_deref());
        self.page.reports_error = self.change_command_alerts(support(&shell, &home)).err();
        self.preferences.save();
    }

    pub fn change_command_alerts(&mut self, support: Support) -> Result<(), String> {
        let turns_on = !self.preferences.alerts_for_commands;
        match support {
            Support::Lines(setup) if turns_on && !setup.is_done()? => {
                self.page.reports_question = Some(Question { setup, shows_lines: false });
                return Ok(());
            }
            Support::Lines(setup) if !turns_on && setup.is_done()? => {
                let question = format!("Remove Term's lines from {}?", setup.name());
                if system::confirm(&question, "The alerts are off either way.", "Remove") {
                    self.preferences.alerts_for_commands = false;
                    return setup.remove();
                }
            }
            _ => {}
        }
        self.preferences.alerts_for_commands = turns_on;
        self.alerts.ask_for_permission(&self.preferences);
        Ok(())
    }

    fn add_lines(&mut self) {
        let Some(Question { setup, .. }) = self.page.reports_question.take() else { return };
        match setup.add() {
            Ok(()) => {
                self.preferences.alerts_for_commands = true;
                self.preferences.save();
                self.alerts.ask_for_permission(&self.preferences);
            }
            Err(error) => self.page.reports_error = Some(error),
        }
    }
}

/// Asks whether Term can add its lines, over the settings.
pub fn question(term: &Term, k: &Kit, layer: &mut Vec<El>) {
    let Some(Question { setup, shows_lines }) = &term.page.reports_question else { return };
    let shell = if setup.lines == ZSH { "zsh" } else { "bash" };
    let why = format!("{shell} doesn't tell Term when a command ends. These lines do that, and only inside Term.");
    let promises = [
        format!("Nothing you type leaves {}.", THIS_MACHINE.replace("This", "this")),
        "The rest of the file stays as it is.".to_string(),
        "Turning this off takes them out.".to_string(),
    ];
    let words = |words: &str| text(words).font(k.ty.ui).color(k.c.text_base).wrap();
    let promises = promises.iter().map(|promise| {
        row().w_full().gap(8.0).child(words("\u{2022}").a11y_hidden()).child(words(promise).grow(1.0).min_w(0.0))
    });
    let mut body = col()
        .w_full()
        .px(16.0)
        .pb(16.0)
        .gap(12.0)
        .child(words(&why).w_full())
        .child(col().w_full().gap(4.0).children(promises));
    if *shows_lines {
        let lines = text(setup.lines.trim_end()).font(pane::fixed_font(&term.preferences.look, 10.5)).color(k.c.text_base);
        let lines = el().w_full().padding(10.0).child(lines.wrap().w_full());
        let lines = col().key("lines").w_full().max_h(250.0).radius(8.0).fill(k.c.page).scroll(ScrollSpec::default()).child(lines);
        body = body.child(lines);
    }
    let show = Button::new(if *shows_lines { "Hide Lines" } else { "Show Lines" }).on_press(|term: &mut Term, _: &mut Tx| {
        if let Some(question) = &mut term.page.reports_question {
            question.shows_lines ^= true;
        }
    });
    let cancel = Button::new("Cancel")
        .variant(ButtonVariant::Ghost)
        .on_press(|term: &mut Term, _: &mut Tx| term.page.reports_question = None);
    let add = Button::new("Add Lines").on_press(|term: &mut Term, _: &mut Tx| term.add_lines());
    let buttons = row()
        .w_full()
        .px(16.0)
        .pb(16.0)
        .gap(8.0)
        .child(show.build(k).key("show-lines"))
        .child(el().grow(1.0))
        .child(cancel.build(k).key("cancel"))
        .child(add.build(k).key("add-lines"));
    Dialog::new("reports", format!("Let Term add {} lines to {}?", setup.lines.lines().count(), setup.name()))
        .width(440.0)
        .fit()
        .open(true)
        .on_close(|term: &mut Term| term.page.reports_question = None)
        .child(body)
        .child(buttons)
        .build(k, layer);
}

#[cfg(debug_assertions)]
impl Question {
    pub fn sample(shows_lines: bool) -> Question {
        let file = std::env::home_dir().unwrap().join(".zshrc");
        Question { setup: Setup { file, lines: ZSH }, shows_lines }
    }
}
