//! The commands that the user ran before, from the files that shells keep.

use std::collections::HashSet;
use std::path::PathBuf;

use crate::system;

/// Newest first, each one once.
#[derive(Default)]
pub struct History {
    files: Vec<PathBuf>,
    pub commands: Vec<String>,
}

impl History {
    /// Tests and pictures never read the user's own.
    pub fn new() -> History {
        let Some(home) = std::env::home_dir().filter(|_| !system::is_offscreen()) else { return History::default() };
        let mut files = Vec::new();
        #[cfg(windows)]
        if let Ok(data) = std::env::var("APPDATA") {
            let folder = PathBuf::from(data).join(r"Microsoft\Windows\PowerShell\PSReadLine");
            files.push(folder.join("ConsoleHost_history.txt"));
        }
        files.extend([home.join(".zsh_history"), home.join(".bash_history")]);
        History { files, commands: Vec::new() }
    }

    /// Reads the files again, because shells add to them all the time.
    pub fn refresh(&mut self) {
        if !self.files.is_empty() {
            let files = self.files.iter().filter_map(|file| {
                let bytes = std::fs::read(file).ok()?;
                let text = if file.ends_with(".zsh_history") { unescape(&bytes) } else { bytes };
                Some(read(&String::from_utf8_lossy(&text)))
            });
            self.commands = merge(files);
        }
    }
}

/// A command, and when it ran in seconds if the file tells.
type Past = (Option<u64>, String);

/// Commands without a time come after the ones with one.
pub fn merge(files: impl Iterator<Item = Vec<Past>>) -> Vec<String> {
    let mut all: Vec<Past> = files.flat_map(|file| file.into_iter().rev()).collect();
    all.sort_by_key(|(time, _)| std::cmp::Reverse(*time));
    let mut known = HashSet::new();
    all.into_iter().map(|(_, command)| command).filter(|command| known.insert(command.clone())).collect()
}

/// Reads a file of zsh, bash or PowerShell, oldest command first.
pub fn read(text: &str) -> Vec<Past> {
    let mut commands = Vec::new();
    let mut lines = text.lines();
    let mut time = None;
    while let Some(line) = lines.next() {
        // bash writes the time in a line of its own.
        if let Some(seconds) = line.strip_prefix('#').and_then(|seconds| seconds.parse().ok()) {
            time = Some(seconds);
            continue;
        }
        let (at, line) = zsh_time(line).map_or((time.take(), line), |(seconds, line)| (Some(seconds), line));
        let mut command = line.to_string();
        // zsh ends a line with a backslash when the command goes on.
        while command.ends_with('\\') {
            let Some(next) = lines.next() else { break };
            command.pop();
            command.push('\n');
            command.push_str(next);
        }
        let command = command.trim();
        if !command.is_empty() {
            commands.push((at, command.to_string()));
        }
    }
    commands
}

/// Splits ": 1700000000:0;ls" into the time and the command.
fn zsh_time(line: &str) -> Option<(u64, &str)> {
    let (times, command) = line.strip_prefix(": ")?.split_once(';')?;
    let (start, length) = times.split_once(':')?;
    length.parse::<u64>().ok()?;
    Some((start.trim().parse().ok()?, command))
}

/// zsh writes some bytes as 0x83 and then the byte with one bit flipped.
pub fn unescape(file: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(file.len());
    let mut rest = file.iter();
    while let Some(byte) = rest.next() {
        match byte {
            0x83 => bytes.extend(rest.next().map(|byte| byte ^ 32)),
            byte => bytes.push(*byte),
        }
    }
    bytes
}
