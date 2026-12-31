use crate::session::{Facts, Kind, Session};
use crate::shell::{ProgramStatus, State};
use crate::ssh::Target;

fn target(command: &str) -> Option<Target> {
    Target::from_command(&command.split(' ').map(str::to_string).collect::<Vec<_>>())
}

fn facts(title: &str) -> Facts<'_> {
    Facts { title, program: None, folder: None, status: None, target: None }
}

fn host(target: &Target) -> String {
    target.host.clone()
}

#[test]
fn ssh_commands_tell_where_they_connect() {
    let expected = |host: &str, user: &str, port: &str| {
        Some(Target { host: host.to_string(), user: user.to_string(), port: port.to_string() })
    };
    assert_eq!(target("ssh box"), expected("box", "", ""));
    assert_eq!(target("/usr/bin/ssh -v -Cp2222 matt@box ls -l"), expected("box", "matt", "2222"));
    assert_eq!(target("ssh -i key -l root -p 22 -- box"), expected("box", "root", "22"));
    assert_eq!(target("ssh -V"), None);
    assert_eq!(target("scp a box:b"), None);
}

#[test]
fn a_local_session_is_named_after_its_folder() {
    let old = Session::starting();
    assert_eq!(old.name, "~");
    let folder = std::env::temp_dir().join(format!("term-session-{}", std::process::id()));
    std::fs::create_dir_all(folder.join(".git")).unwrap();
    std::fs::create_dir_all(folder.join("deep/er")).unwrap();
    std::fs::write(folder.join(".git/HEAD"), "ref: refs/heads/some/branch\n").unwrap();
    let path = folder.join("deep/er").to_string_lossy().into_owned();
    let session = Session::new(Facts { folder: Some(path.clone()), ..facts("") }, &old, host);
    assert_eq!((session.name.as_str(), session.detail.as_str()), ("er", "some/branch"));
    std::fs::remove_dir_all(&folder).unwrap();
    // sudo hides its folder.
    let session = Session::new(Facts { program: Some("sudo".to_string()), ..facts("") }, &session, host);
    assert_eq!((session.name.as_str(), session.detail.as_str(), session.kind), ("er", "sudo", Kind::Running));
}

#[test]
fn a_remote_session_takes_its_folder_from_the_title() {
    let ssh = |title| Facts { program: Some("ssh".to_string()), target: target("ssh matt@box"), ..facts(title) };
    let session = Session::new(ssh("root@box: /var/log"), &Session::starting(), host);
    assert_eq!((session.name.as_str(), session.location.as_str()), ("log", "matt@box:/var/log"));
    // A running command replaces the title.
    let session = Session::new(ssh("top"), &session, host);
    assert_eq!(session.name, "log");
    let session = Session::new(ssh("matt@box: ~"), &session, host);
    assert_eq!((session.name.as_str(), session.kind), ("box", Kind::Remote));
}

#[test]
fn a_status_replaces_the_program_name() {
    let status = |state| Some(ProgramStatus { state, app: Some("claude-code".to_string()), message: None });
    let session = |state| Session::new(Facts { status: status(state), ..facts("") }, &Session::starting(), host);
    assert_eq!(session(State::Blocked).detail, "needs you");
    assert_eq!(session(State::Idle).detail, "Claude Code");
    assert_eq!(session(State::Working).spoken_name(), "~, Claude Code working");
}

#[test]
fn programs_are_named_the_way_people_write_them() {
    let name = |app: &str| ProgramStatus { state: State::Idle, app: Some(app.to_string()), message: None }.app_name();
    assert_eq!(["codex", "opencode", "openclaw", "claude-code"].map(name), ["Codex", "OpenCode", "OpenClaw", "Claude Code"]);
}
