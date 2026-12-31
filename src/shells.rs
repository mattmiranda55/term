//! Which shell a new terminal starts.

use std::path::Path;

use portable_pty::CommandBuilder;

/// The shells on this machine, as a name and a path.
pub fn installed() -> Vec<(String, String)> {
    #[cfg(unix)]
    let shells = std::fs::read_to_string("/etc/shells").unwrap_or_default();
    #[cfg(unix)]
    let shells = shells.lines().filter(|line| line.starts_with('/')).map(|path| (path.to_string(), path.to_string()));
    #[cfg(windows)]
    let shells = [
        ("Git Bash", "ProgramFiles", r"Git\bin\bash.exe"),
        ("Git Bash", "LOCALAPPDATA", r"Programs\Git\bin\bash.exe"),
        ("PowerShell", "ProgramFiles", r"PowerShell\7\pwsh.exe"),
        ("Windows PowerShell", "SystemRoot", r"System32\WindowsPowerShell\v1.0\powershell.exe"),
        ("Command Prompt", "SystemRoot", r"System32\cmd.exe"),
    ]
    .into_iter()
    .filter_map(|(name, folder, inside)| Some((name.to_string(), format!(r"{}\{inside}", std::env::var(folder).ok()?))));
    shells.filter(|(_, path)| can_start(path)).collect()
}

/// A short name for a shell that the user picked.
pub fn name(path: &str) -> String {
    let known = installed().into_iter().find(|(_, known)| cfg!(windows) && known == path);
    known.map_or_else(|| Path::new(path).file_name().unwrap().to_string_lossy().into_owned(), |(name, _)| name)
}

pub fn can_start(path: &str) -> bool {
    let Ok(file) = std::fs::metadata(path) else { return false };
    #[cfg(unix)]
    let is_program = std::os::unix::fs::PermissionsExt::mode(&file.permissions()) & 0o111 != 0;
    #[cfg(windows)]
    let is_program = path.to_ascii_lowercase().ends_with(".exe");
    file.is_file() && is_program
}

#[cfg(windows)]
fn is_bash(shell: &str) -> bool {
    Path::new(shell).file_stem().is_some_and(|name| name.eq_ignore_ascii_case("bash"))
}

/// Starts the user's shell, or the system's when there is none or it is gone.
pub fn command(shell: Option<&str>) -> CommandBuilder {
    let shell = shell.filter(|shell| can_start(shell));
    #[cfg(unix)]
    {
        // The default program is a login shell, and it is the one that SHELL names.
        let mut command = CommandBuilder::new_default_prog();
        if let Some(shell) = shell {
            command.env("SHELL", shell);
        }
        command
    }
    #[cfg(windows)]
    {
        let Some(shell) = shell else { return CommandBuilder::new_default_prog() };
        let mut command = CommandBuilder::new(shell);
        if is_bash(shell) {
            command.args(["--login", "-i"]);
            // Without this, a login bash can go to the home folder first.
            command.env("CHERE_INVOKING", "1");
        }
        command
    }
}

/// The program that `command` starts.
pub fn path(shell: Option<&str>) -> String {
    match shell.filter(|shell| can_start(shell)) {
        Some(shell) => shell.to_string(),
        None => CommandBuilder::new_default_prog().get_shell(),
    }
}

/// The keys that remove what is typed at the prompt.
pub fn clear_prompt(shell: Option<&str>) -> &'static str {
    #[cfg(windows)]
    if !shell.is_some_and(|shell| can_start(shell) && is_bash(shell)) {
        return "\x1b";
    }
    let _ = shell;
    "\x15"
}
