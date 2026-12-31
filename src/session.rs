//! What a terminal is doing, as the tabs, the sidebar and the jump box show it.

use std::path::Path;
use std::sync::LazyLock;

use rune::Color;

use crate::shell::{ProgramStatus, State};
use crate::ssh::Target;
use crate::theme::{Colors, MachineColor};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Kind {
    #[default]
    Ready,
    Running,
    Remote,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Session {
    /// The folder, or the machine when its folder is not known.
    pub name: String,
    /// The running program or the git branch. Empty when there is neither.
    pub detail: String,
    /// The whole path or address.
    pub location: String,
    pub kind: Kind,
    pub status: Option<ProgramStatus>,
    pub target: Option<Target>,
    /// The color of the machine it is connected to.
    pub machine_color: Option<MachineColor>,
    remote_folder: Option<String>,
}

/// What is known about a terminal right now.
pub struct Facts<'a> {
    pub title: &'a str,
    pub program: Option<String>,
    pub folder: Option<String>,
    pub status: Option<ProgramStatus>,
    pub target: Option<Target>,
}

impl Session {
    /// A shell that is starting at home.
    #[cfg(test)]
    pub fn starting() -> Session {
        Session::starting_in(&std::env::home_dir().unwrap().to_string_lossy())
    }

    pub fn starting_in(folder: &str) -> Session {
        Session { name: folder_name(folder), location: folder.to_string(), ..Session::default() }
    }

    pub fn new(facts: Facts, old: &Session, machine_name: impl Fn(&Target) -> String) -> Session {
        let Facts { title, program, folder, status, target } = facts;
        let status_detail = status.as_ref().map(ProgramStatus::detail);
        if let Some(target) = target {
            // Only the title tells where a shell on another machine is, and a running command replaces it.
            let in_title = if program.as_deref() == Some("ssh") { remote_folder(title) } else { None };
            let kept = || if old.target.as_ref() == Some(&target) { old.remote_folder.clone() } else { None };
            let folder = in_title.or_else(kept);
            let name = match folder.as_deref().map(last_part) {
                None | Some("~") => machine_name(&target),
                Some(name) => name.to_string(),
            };
            let location = match &folder {
                Some(folder) => format!("{}:{folder}", target.address()),
                None => target.address(),
            };
            let detail = status_detail.unwrap_or_default();
            return Session {
                name,
                detail,
                location,
                kind: Kind::Remote,
                status,
                target: Some(target),
                machine_color: None,
                remote_folder: folder,
            };
        }
        // Some programs, such as sudo, do not let their folder be read. The old one stays until they end.
        let kept = || (old.target.is_none() && !old.location.is_empty()).then(|| old.location.clone());
        let path = folder.or_else(kept);
        let kind = if program.is_some() { Kind::Running } else { Kind::Ready };
        let branch = || path.as_deref().and_then(|path| git_branch(Path::new(path)));
        Session {
            name: path.as_deref().map_or("Shell".to_string(), folder_name),
            detail: status_detail.or(program).or_else(branch).unwrap_or_default(),
            location: path.unwrap_or_default(),
            kind,
            status,
            target: None,
            machine_color: None,
            remote_folder: None,
        }
    }

    /// What the program says it is doing counts for more than that it is running.
    pub fn color(&self, colors: &Colors) -> Color {
        match (&self.status, self.kind) {
            (Some(status), _) => status.color(colors),
            (None, Kind::Ready) => colors.open,
            (None, Kind::Running) => colors.running,
            (None, Kind::Remote) => colors.machine(self.machine_color),
        }
    }

    pub fn spoken_name(&self) -> String {
        match (&self.status, self.kind) {
            (Some(status), _) if status.state.is_passing() => format!("{}, {}", self.name, status.label()),
            (Some(status), _) => format!("{}, {} {}", self.name, status.app_name(), status.label()),
            (None, Kind::Ready) => self.name.clone(),
            (None, Kind::Running) => format!("{}, running {}", self.name, self.detail),
            (None, Kind::Remote) => format!("{}, connected", self.name),
        }
    }
}

impl ProgramStatus {
    pub fn color(&self, colors: &Colors) -> Color {
        match self.state {
            State::Idle | State::Done => colors.open,
            State::Working => colors.running,
            State::Notice | State::Blocked => colors.attention,
            State::Finished => colors.open,
            State::Failed | State::Error => colors.failed,
        }
    }

    pub fn label(&self) -> &'static str {
        match self.state {
            State::Idle => "ready",
            State::Working => "working",
            State::Done => "done",
            State::Notice if self.message.is_some() => "message",
            State::Notice => "bell",
            State::Finished => "finished",
            State::Failed => "failed",
            State::Blocked => "needs you",
            State::Error => "stopped",
        }
    }

    /// An idle program is only named, because there is nothing to say about it.
    fn detail(&self) -> String {
        if self.state == State::Idle { self.app_name() } else { self.label().to_string() }
    }

    /// The user has something to do or to look at.
    pub fn is_news(&self) -> bool {
        self.state >= State::Done
    }

    /// Programs send a fixed name for machines, such as `claude-code`.
    pub fn app_name(&self) -> String {
        match self.app.as_deref() {
            Some("opencode") => "OpenCode".to_string(),
            Some("openclaw") => "OpenClaw".to_string(),
            Some(app) => app.split('-').map(capitalized).collect::<Vec<_>>().join(" "),
            None => "Program".to_string(),
        }
    }
}

pub fn capitalized(text: &str) -> String {
    let mut letters = text.chars();
    letters.next().map_or(String::new(), |first| first.to_uppercase().chain(letters).collect())
}

pub fn folder_name(path: &str) -> String {
    if std::env::home_dir().is_some_and(|home| home == Path::new(path)) { "~" } else { last_part(path) }.to_string()
}

fn last_part(path: &str) -> &str {
    let part = path.trim_end_matches('/').rsplit(['/', std::path::MAIN_SEPARATOR]).next().unwrap();
    if part.is_empty() { path } else { part }
}

/// Most shells put `user@host:folder` in the title.
fn remote_folder(title: &str) -> Option<String> {
    static THIS_MACHINE: LazyLock<String> = LazyLock::new(|| {
        let output = std::process::Command::new("hostname").output().unwrap();
        String::from_utf8_lossy(&output.stdout).trim().to_string()
    });
    let (before, after) = title.split_once('@')?;
    let user = before.split_whitespace().next_back()?;
    let (host, folder) = after.split_once(':')?;
    let folder = folder.trim();
    if !before.ends_with(user) || host.is_empty() || host.contains([' ', '@']) || folder.is_empty() {
        return None;
    }
    // A shell that sets no title leaves this machine's own there.
    let first = |name: &str| name.split('.').next().unwrap().to_lowercase();
    (first(host) != first(&THIS_MACHINE)).then(|| folder.to_string())
}

/// Reads the branch from git's files, because starting git every second would be slow.
fn git_branch(path: &Path) -> Option<String> {
    let branch = |head: String| {
        let head = head.trim();
        head.strip_prefix("ref: refs/heads/").map_or_else(|| head.chars().take(7).collect(), str::to_string)
    };
    for folder in path.ancestors() {
        let git = folder.join(".git");
        if let Ok(head) = std::fs::read_to_string(git.join("HEAD")) {
            return Some(branch(head));
        }
        // In a worktree, .git is a file that says where the real folder is.
        let link = std::fs::read_to_string(&git).ok();
        if let Some(real) = link.as_deref().and_then(|link| link.strip_prefix("gitdir: ")) {
            return std::fs::read_to_string(folder.join(real.trim()).join("HEAD")).ok().map(branch);
        }
    }
    None
}
