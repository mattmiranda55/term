//! Continues programs after a restart. A program such as an AI tool tells the terminal which command continues its
//! session (OSC 7577, https://www.superlogical.com/rex/docs/build/program-resume), and Term runs that the next time.

use std::collections::BTreeMap;
#[cfg(unix)]
use std::path::Path;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use rune_base64::{STANDARD, STANDARD_NO_PAD, URL_SAFE_NO_PAD};
use rune_sha::{Sha256, hex_lower};

use crate::process::Owner;

/// Tells programs that the terminal listens, and lets only programs in this terminal report to it.
pub const TOKEN: &str = "OSC7577_TOKEN";
/// The argument that makes Term run a saved program in place of opening its windows.
const RUN: &str = "--continue-program";

const START: &[u8] = b"\x1b]7577;";
/// Longer reports are left out. The protocol asks for at least 2048.
const LONGEST: usize = 16 << 10;
const MOST_WORDS: usize = 256;
/// How far a report's time can be from the clock, in seconds.
const WINDOW: u64 = 60;
/// When the computer shuts down, programs can end shortly before Term does. They still count as running then.
pub const ENDING: Duration = Duration::from_secs(2);

/// A command that continues a program.
#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub words: Vec<String>,
    pub folder: String,
}

/// Finds the reports in a terminal's output, which can arrive in pieces.
#[derive(Default)]
pub struct Scanner {
    /// How much of `START` was just seen.
    matched: usize,
    report: Vec<u8>,
}

impl Scanner {
    pub fn read(&mut self, bytes: &[u8], mut found: impl FnMut(String)) {
        let mut rest = bytes;
        loop {
            if self.matched == 0 {
                // Almost all output ends here.
                let Some(start) = rest.iter().position(|byte| *byte == START[0]) else { return };
                rest = &rest[start..];
            }
            let Some((byte, after)) = rest.split_first() else { return };
            if self.matched < START.len() {
                self.matched = match *byte {
                    byte if byte == START[self.matched] => self.matched + 1,
                    0x1b => 1,
                    _ => 0,
                };
                rest = after;
                continue;
            }
            match *byte {
                // The end is a bell, or an escape and a backslash. The escape can also start something else.
                0x07 | 0x1b => {
                    let report = std::mem::take(&mut self.report);
                    if let Ok(report) = String::from_utf8(report) {
                        found(report);
                    }
                    self.matched = 0;
                    if *byte == 0x07 {
                        rest = after;
                    }
                }
                0x20..0x7f if self.report.len() < LONGEST => {
                    self.report.push(*byte);
                    rest = after;
                }
                _ => {
                    self.report.clear();
                    self.matched = 0;
                    rest = after;
                }
            }
        }
    }
}

/// What a process said: the command and maybe its folder, or that there is nothing to continue.
pub type Said = Option<(Vec<String>, Option<String>)>;

#[derive(Debug)]
pub struct Report {
    pub process: i32,
    pub time: u64,
    /// An error when the report is real, but asks for something that Term cannot do.
    pub said: Result<Said, ()>,
}

/// None for a report that is not from a program in this terminal.
pub fn parse(report: &str, token: &str) -> Option<Report> {
    let (body, code) = report.rsplit_once(":mac=")?;
    let expected = Sha256::new().chain_update(body).chain_update(":").chain_update(token).finalize();
    if code != hex_lower(&expected) {
        return None;
    }
    let mut values = BTreeMap::new();
    let mut is_valid = true;
    for pair in body.split(':') {
        let (key, value) = pair.split_once('=').unwrap_or((pair, "\0"));
        let is_letter = |byte: u8| byte.is_ascii_alphanumeric() || b"_.,+/=-".contains(&byte);
        is_valid &= !key.is_empty() && key.bytes().all(|byte| byte.is_ascii_lowercase()) && value.bytes().all(is_letter);
        is_valid &= values.insert(key, value).is_none();
    }
    let number = |key: &str| values.get(key).filter(|value| !value.starts_with(['0', '+']))?.parse::<u64>().ok();
    let (process, time) = (i32::try_from(number("pid")?).ok()?, number("time")?);
    let said = if is_valid { said(&values) } else { Err(()) };
    Some(Report { process, time, said })
}

fn said(values: &BTreeMap<&str, &str>) -> Result<Said, ()> {
    let knows = |key: &str| ["pid", "time", "argv", "cwd", "clear", "need"].contains(&key);
    if values.get("need").is_some_and(|keys| !keys.split(',').all(knows)) {
        return Err(());
    }
    let folder = values.get("cwd").map(|folder| decoded(folder)).transpose()?;
    if folder.as_ref().is_some_and(|folder| !folder.starts_with('/')) {
        return Err(());
    }
    match (values.get("argv"), values.get("clear")) {
        (None, Some(&"1")) => Ok(None),
        (Some(words), None) => {
            let words = words.split(',').map(decoded).collect::<Result<Vec<_>, _>>()?;
            let name = &words[0];
            let is_name = !name.is_empty() && !name.starts_with('-') && !name.contains(['/', '\\']);
            if words.len() > MOST_WORDS || !(is_name || name.starts_with('/')) {
                return Err(());
            }
            Ok(Some((words, folder)))
        }
        _ => Err(()),
    }
}

fn decoded(text: &str) -> Result<String, ()> {
    let engine = if text.ends_with('=') { STANDARD } else { STANDARD_NO_PAD };
    let text = String::from_utf8(engine.decode(text).map_err(|_| ())?).map_err(|_| ())?;
    if text.chars().any(char::is_control) { Err(()) } else { Ok(text) }
}

struct Record {
    process: i32,
    started: u64,
    program: Program,
    ended: Option<Instant>,
}

/// The programs in one terminal that can be continued.
pub struct Programs {
    pub token: String,
    /// The time of the last report from each process.
    latest: BTreeMap<i32, u64>,
    all: Vec<Record>,
}

impl Programs {
    pub fn new() -> Programs {
        let mut bytes = [0; 24];
        rune_rand::fill_os_random(&mut bytes).unwrap();
        Programs { token: URL_SAFE_NO_PAD.encode(bytes), latest: BTreeMap::new(), all: Vec::new() }
    }

    /// `owner` looks up a process in this terminal.
    pub fn hear(&mut self, report: &str, owner: impl Fn(i32) -> Option<Owner>) {
        let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_secs();
        let Some(Report { process, time, said }) = parse(report, &self.token) else { return };
        if now.abs_diff(time) > WINDOW || self.latest.get(&process).is_some_and(|latest| time < *latest) {
            return;
        }
        self.latest.insert(process, time);
        self.all.retain(|record| record.process != process);
        let (Ok(Some((words, folder))), Some(Owner { started, folder: current })) = (said, owner(process)) else { return };
        if let Some(folder) = folder.or(current) {
            let program = Program { words, folder };
            self.all.push(Record { process, started, program, ended: None });
        }
    }

    /// Forgets the programs that have ended.
    pub fn check(&mut self, owner: impl Fn(i32) -> Option<Owner>) {
        for record in &mut self.all {
            let is_running = owner(record.process).is_some_and(|owner| owner.started == record.started);
            record.ended = if is_running { None } else { record.ended.or_else(|| Some(Instant::now())) };
        }
        self.all.retain(|record| record.ended.is_none_or(|ended| ended.elapsed() < ENDING));
    }

    /// Whether one has ended and still counts, so that `check` has to run again.
    pub fn is_ending(&self) -> bool {
        self.all.iter().any(|record| record.ended.is_some())
    }

    /// Of several, the one that started first, because it can have started the others.
    pub fn program(&self) -> Option<&Program> {
        self.all.iter().min_by_key(|record| record.started).map(|record| &record.program)
    }
}

/// Whether this is the line that continued a program, which says nothing to the user.
pub fn is_own_line(command: &str) -> bool {
    command.contains(&format!(" {RUN} "))
}

impl Program {
    /// A command line for the shell that runs the program. The shell never sees the program's own words, because it
    /// could read them as something else. They are in a file that only the user can read, and that is used once.
    pub fn command_line(&self) -> std::io::Result<String> {
        use std::io::Write;
        let mut bytes = [0; 12];
        rune_rand::fill_os_random(&mut bytes).unwrap();
        let path = std::env::temp_dir().join(format!("term-program-{}", URL_SAFE_NO_PAD.encode(bytes)));
        let mut options = std::fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        // None of these can have a line break in them.
        let lines = [&self.folder].into_iter().chain(&self.words).map(|line| format!("{line}\n")).collect::<String>();
        options.open(&path)?.write_all(lines.as_bytes())?;
        let term = std::env::current_exe()?.to_string_lossy().into_owned();
        let line = crate::ssh::command_line(&[term, RUN.to_string(), path.to_string_lossy().into_owned()]);
        // Many shells leave a line that starts with a space out of their history.
        Ok(format!(" {line}"))
    }

    #[cfg(unix)]
    pub fn read(path: &Path) -> std::io::Result<Program> {
        let text = std::fs::read_to_string(path)?;
        std::fs::remove_file(path)?;
        let mut lines = text.lines().map(str::to_string);
        let folder = lines.next().unwrap_or_default();
        Ok(Program { words: lines.collect(), folder })
    }
}

/// Becomes the program, when a shell started Term for that.
pub fn run_if_asked() {
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt;
        let mut arguments = std::env::args_os().skip(1);
        if arguments.next().is_none_or(|argument| argument != RUN) {
            return;
        }
        let error = match Program::read(Path::new(&arguments.next().unwrap_or_default())) {
            Ok(Program { words, folder }) if !words.is_empty() => {
                eprintln!("Continuing: {}", crate::ssh::command_line(&words));
                std::process::Command::new(&words[0]).args(&words[1..]).current_dir(folder).exec()
            }
            Ok(_) => std::io::ErrorKind::InvalidData.into(),
            Err(error) => error,
        };
        eprintln!("Term could not continue this: {error}");
        std::process::exit(127);
    }
}
