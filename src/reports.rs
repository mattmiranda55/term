//! Knows when commands start and end, for the alerts about long ones. Some shells tell it (OSC 133), and zsh and bash do
//! after a few lines in their setup. In the others, Term watches the programs that run.

use std::fs;
use std::io::{ErrorKind, Write};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Instant;

use crate::app::Term;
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
                let question = format!("Add a few lines to {}?", setup.file.display());
                let detail = "They tell Term when a command starts and ends. Nothing else in the file changes, and \
                              turning this off removes them. It works in terminals that you open from now on.";
                if !system::confirm(&question, detail, "Add") {
                    return Ok(());
                }
                setup.add()?;
            }
            Support::Lines(setup) if !turns_on && setup.is_done()? => {
                let question = format!("Remove Term's lines from {}?", setup.file.display());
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
}
