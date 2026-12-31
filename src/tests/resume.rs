//! Programs that told how to continue them come back after a restart.

use std::sync::Arc;
use std::time::{SystemTime, UNIX_EPOCH};

use portable_pty::CommandBuilder;
use rune::prefs::Prefs;
use rune_base64::STANDARD;
use rune_sha::{Sha256, hex_lower};

use super::desk::Desk;
use crate::preferences::Preferences;
use crate::process::Owner;
use crate::resume::{Program, Programs, Scanner, parse};
use crate::saved::{Place, SavedTab, SavedWindow};
use crate::shell::Shell;
use crate::tabs::Node;

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs()
}

fn signed(body: &str, token: &str) -> String {
    let code = Sha256::new().chain_update(format!("{body}:{token}")).finalize();
    format!("{body}:mac={}", hex_lower(&code))
}

fn argv(words: &[&str]) -> String {
    words.iter().map(|word| STANDARD.encode(word)).collect::<Vec<_>>().join(",")
}

fn words(words: &[&str]) -> Vec<String> {
    words.iter().map(|word| word.to_string()).collect()
}

/// Every process runs, and started at the time that is its number.
fn runs(process: i32) -> Option<Owner> {
    Some(Owner { started: process as u64, folder: Some("/usr".to_string()) })
}

fn hear(programs: &mut Programs, body: &str) {
    let report = signed(body, &programs.token);
    programs.hear(&report, runs);
}

fn continued(programs: &Programs) -> Option<String> {
    programs.program().map(|program| format!("{} in {}", program.words.join(" "), program.folder))
}

#[test]
fn the_examples_of_the_protocol_are_read() {
    let said = |report: &str| {
        let report = parse(report, "dummy-token-replace-me").unwrap();
        (report.process, report.time, report.said.unwrap())
    };
    let nvim = "pid=74877:time=1795543200:argv=bnZpbQ==,LVM=,L2hvbWUvdXNlci8ubG9jYWwvc3RhdGUvbnZpbS9zZXNzaW9ucy84ZjJjMWQudmlt:mac=9dbb99bfb856749a87563839d7ce9062818d78cf25909db93f309e0cd3b1909b";
    let session = "/home/user/.local/state/nvim/sessions/8f2c1d.vim";
    assert_eq!(said(nvim), (74877, 1795543200, Some((words(&["nvim", "-S", session]), None))));
    let clear = "pid=74877:time=1795543200:clear=1:mac=c30603369f98fef581a4098be889175b0c74f0641e49f8b25f4326cb38f97c93";
    assert_eq!(said(clear), (74877, 1795543200, None));
    let lazygit = "pid=74877:time=1795543200:argv=bGF6eWdpdA==:cwd=L2hvbWUvdXNlci9zcmMvcHJvamVjdA==:mac=35cb909805c380336efd3689a125acc774a9dec8422a1d21492ebec06ca758e1";
    assert_eq!(said(lazygit).2, Some((words(&["lazygit"]), Some("/home/user/src/project".to_string()))));
    let wrap = "pid=90412:time=1795543200:argv=cmVzdW1lLXdyYXA=,c3No,ZGV2Ym94:mac=e76149d0ba54a83570ffab0583867dacdfa23928ba9d18604f0badea88b62b65";
    assert_eq!(said(wrap).2, Some((words(&["resume-wrap", "ssh", "devbox"]), None)));
    assert!(parse(wrap, "another token").is_none());
    assert!(parse(&wrap.replace("90412", "90413"), "dummy-token-replace-me").is_none());
    assert!(parse("?", "dummy-token-replace-me").is_none());
}

#[test]
fn reports_are_found_in_pieces_of_output() {
    let output = b"a\x1b]7577;one\x07b\x1b\x1b]7577;two\x1b\\\x1b[1mc\x1b]7577;cut\x1b]7577;three\x07\x1b]7577;bad\n\x07\x1b]0;7577;title\x07";
    for size in 1..output.len() {
        let mut scanner = Scanner::default();
        let mut found = Vec::new();
        for piece in output.chunks(size) {
            scanner.read(piece, |report| found.push(report));
        }
        assert_eq!(found, ["one", "two", "cut", "three"], "in pieces of {size}");
    }
    let mut scanner = Scanner::default();
    let mut found = Vec::new();
    scanner.read(format!("\x1b]7577;{}\x07\x1b]7577;next\x07", "x".repeat(20_000)).as_bytes(), |report| found.push(report));
    assert_eq!(found, ["next"], "a report without an end does not fill memory");
}

#[test]
fn only_real_and_recent_reports_count() {
    let mut programs = Programs::new();
    let (time, pi) = (now(), argv(&["pi", "--session", "a b"]));
    programs.hear(&signed(&format!("pid=5:time={time}:argv={pi}"), "guess"), runs);
    hear(&mut programs, &format!("pid=5:time={}:argv={pi}", time - 100));
    let report = signed(&format!("pid=5:time={time}:argv={pi}"), &programs.token);
    programs.hear(&report, |_| None);
    assert_eq!(continued(&programs), None);
    hear(&mut programs, &format!("pid=5:time={time}:argv={pi}:new=thing"));
    assert_eq!(continued(&programs).unwrap(), "pi --session a b in /usr");
    // An older one arrives late.
    hear(&mut programs, &format!("pid=5:time={}:clear=1", time - 1));
    assert!(continued(&programs).is_some());
    hear(&mut programs, &format!("pid=5:time={time}:clear=1"));
    assert_eq!(continued(&programs), None);
}

#[test]
fn a_report_that_term_cannot_follow_replaces_the_old_one() {
    let bad = [
        format!("argv={}", argv(&["-c"])),
        format!("argv={}", argv(&["bin/pi"])),
        format!("argv={}", argv(&["pi", "a\nb"])),
        format!("argv={}", argv(&[""])),
        format!("argv={}:cwd={}", argv(&["pi"]), argv(&["src"])),
        format!("argv={}:clear=1", argv(&["pi"])),
        format!("argv={}:need=env", argv(&["pi"])),
        "argv=cGk==".to_string(),
        "clear=2".to_string(),
        "cwd=Lw==".to_string(),
    ];
    for body in bad {
        let mut programs = Programs::new();
        let time = now();
        hear(&mut programs, &format!("pid=5:time={time}:argv={}", argv(&["pi"])));
        assert!(continued(&programs).is_some());
        hear(&mut programs, &format!("pid=5:time={time}:{body}"));
        assert_eq!(continued(&programs), None, "{body}");
    }
}

#[test]
fn the_program_that_started_the_others_continues() {
    let mut programs = Programs::new();
    let time = now();
    let folder = argv(&["/tmp"]);
    hear(&mut programs, &format!("pid=7:time={time}:argv={}", argv(&["child"])));
    hear(&mut programs, &format!("pid=6:time={time}:argv={}:cwd={folder}:need=argv,cwd", argv(&["/bin/parent"])));
    assert_eq!(continued(&programs).unwrap(), "/bin/parent in /tmp");
    // It still counts for a moment, because the computer can be shutting down.
    programs.check(|process| runs(process).filter(|_| process != 6));
    assert!(programs.is_ending());
    assert_eq!(continued(&programs).unwrap(), "/bin/parent in /tmp");
    std::thread::sleep(crate::resume::ENDING);
    // Another process got the number.
    programs.check(|process| Some(Owner { started: if process == 6 { 99 } else { 7 }, folder: None }));
    assert_eq!((continued(&programs).unwrap().as_str(), programs.is_ending()), ("child in /usr", false));
}

fn window(program: Option<Program>) -> SavedWindow {
    let root = Node::Pane(Place { folder: Some("/usr/lib".to_string()), target: None, program });
    SavedWindow { tabs: vec![SavedTab { root, focused: 0 }], selected: 0, has_sidebar: false, frame: None }
}

fn pi(folder: &str) -> Program {
    Program { words: words(&["pi", "it's; rm -rf $HOME"]), folder: folder.to_string() }
}

#[test]
fn programs_are_saved_with_their_windows() {
    let path = std::env::temp_dir().join(format!("term-programs-{}.json", std::process::id()));
    let mut preferences = Preferences::load(Prefs::at(&path));
    let windows = vec![window(Some(pi("/usr"))), window(None)];
    preferences.open_windows = windows.clone();
    preferences.save();
    assert_eq!(Preferences::load(Prefs::at(&path)).open_windows, windows);
    // Older versions saved no programs.
    let text = std::fs::read_to_string(&path).unwrap();
    let old = text.replace("\"program\"", "\"unknown\"");
    assert_ne!(old, text);
    std::fs::write(&path, old).unwrap();
    assert_eq!(Preferences::load(Prefs::at(&path)).open_windows, [window(None), window(None)]);
    std::fs::remove_file(&path).unwrap();
    assert_eq!(window(Some(pi("/usr"))).tabs[0].without_programs(), window(None).tabs[0]);
}

#[cfg(target_os = "macos")]
#[test]
fn a_new_shell_continues_the_program() {
    let restore = |program: Program, is_on: bool| {
        let mut desk = Desk::new();
        desk.runtime.state.preferences.continues_programs = is_on;
        desk.runtime.update(|term, _| {
            term.unopened = vec![window(Some(program))];
            term.restore_windows();
        });
        desk.draw();
        desk.typed(1)
    };
    let line = restore(pi("/usr"), true);
    assert!(line.contains(" --continue-program ") && !line.contains("HOME"), "{line}");
    let path = line.trim_end().rsplit(' ').next().unwrap().trim_matches('\'');
    let mode = std::os::unix::fs::PermissionsExt::mode(&std::fs::metadata(path).unwrap().permissions());
    assert_eq!(mode & 0o777, 0o600);
    assert_eq!(Program::read(path.as_ref()).unwrap(), pi("/usr"));
    assert!(!std::path::Path::new(path).exists(), "it is used once");
    assert_eq!(restore(pi("/usr"), false), "");
    assert_eq!(restore(pi("/no/such/folder"), true), "", "the folder is gone");
}

/// Reports from a real process, the way that the protocol shows it.
#[cfg(target_os = "macos")]
#[test]
fn a_real_program_reports_to_its_terminal() {
    let script = r#"
        cd /usr
        body="pid=$$:time=$(date +%s):argv=$(printf pi | base64)"
        mac=$(printf '%s:%s' "$body" "$OSC7577_TOKEN" | shasum -a 256 | cut -c1-64)
        printf '\033]7577;%s:mac=%s\033\\ready' "$body" "$mac"
        read word"#;
    let mut programs = Programs::new();
    let mut command = CommandBuilder::new("/bin/sh");
    command.args(["-c", script]);
    command.env(crate::resume::TOKEN, &programs.token);
    let mut shell = Shell::start(40, 5, super::style(), command, Arc::new(|| {}));
    super::wait_until(&mut shell, |shell| super::shows(shell, "ready"));
    let reports = shell.take_news().resume;
    // The process is not on this terminal.
    let mut other = Programs::new();
    other.token.clone_from(&programs.token);
    let elsewhere = super::run("sleep 100");
    other.hear(&reports[0], |process| elsewhere.owner(process));
    assert_eq!(continued(&other), None);
    programs.hear(&reports[0], |process| shell.owner(process));
    programs.check(|process| shell.owner(process));
    assert_eq!((continued(&programs).unwrap().as_str(), programs.is_ending()), ("pi in /usr", false));
    shell.text("\r");
    super::wait_until(&mut shell, Shell::has_ended);
    programs.check(|process| shell.owner(process));
    assert!(programs.is_ending());
}
