//! Machines reached with ssh.

/// ssh options that take a value.
const WITH_VALUE: &str = "BbcDEeFIiJLlmOoPpQRSWw";

/// Where an ssh command connects.
#[derive(Clone, Debug, Default, PartialEq, Eq, Hash)]
pub struct Target {
    pub host: String,
    pub user: String,
    pub port: String,
}

impl Target {
    pub fn address(&self) -> String {
        if self.user.is_empty() { self.host.clone() } else { format!("{}@{}", self.user, self.host) }
    }

    /// None when the command is not ssh, or has no destination.
    pub fn from_command(command: &[String]) -> Option<Target> {
        let (program, words) = command.split_first()?;
        let program = program.rsplit(['/', '\\']).next()?;
        if program != "ssh" && !program.eq_ignore_ascii_case("ssh.exe") {
            return None;
        }
        let mut target = Target::default();
        let mut words = words.iter();
        let destination = loop {
            let word = words.next()?;
            if word == "--" {
                break words.next()?;
            }
            let Some(flags) = word.strip_prefix('-') else { break word };
            // Flags can be joined, as in -Cp2222.
            let Some(index) = flags.find(|flag| WITH_VALUE.contains(flag)) else { continue };
            let joined = &flags[index + 1..];
            let value = if joined.is_empty() { words.next()?.as_str() } else { joined };
            match &flags[index..=index] {
                "p" => target.port = value.to_string(),
                "l" => target.user = value.to_string(),
                _ => {}
            }
        };
        match destination.rsplit_once('@') {
            Some((user, host)) => (target.user, target.host) = (user.to_string(), host.to_string()),
            None => target.host.clone_from(destination),
        }
        Some(target)
    }
}

/// What ssh prints when it could not connect, or when a connection ended without the user asking for it.
const LOST: [&str; 8] = [
    "client_loop: send disconnect:",
    "closed by remote host.",
    "Timeout, server ",
    "Read from remote host ",
    "packet_write_wait: ",
    "kex_exchange_identification: ",
    "ssh: connect to host ",
    "ssh: Could not resolve hostname ",
];

/// Whether the last lines on the screen say that a connection was lost.
pub fn was_lost(lines: &str) -> bool {
    LOST.iter().any(|message| lines.contains(message))
}

/// The command line that starts a program with these arguments again.
pub fn command_line(arguments: &[String]) -> String {
    let is_plain = |letter: char| letter.is_ascii_alphanumeric() || "@%+=:,./_-".contains(letter);
    let quoted = arguments.iter().map(|argument| {
        if !argument.is_empty() && argument.chars().all(is_plain) {
            argument.clone()
        } else {
            format!("'{}'", argument.replace('\'', "'\\''"))
        }
    });
    quoted.collect::<Vec<_>>().join(" ")
}
