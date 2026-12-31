//! The machines in the sidebar: the ones added in Term, and the hosts in ~/.ssh/config.

use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;

use crate::ssh::Target;
use crate::system;
use crate::theme::MachineColor;

const GIT_HOSTS: [&str; 4] = ["github.com", "ssh.github.com", "gitlab.com", "bitbucket.org"];

/// Something the sidebar can connect to.
#[derive(Clone, Debug, PartialEq)]
pub struct Connection {
    pub name: String,
    /// Typed into a new shell, so that a failed or closed connection leaves you at a local prompt.
    pub command: String,
    pub target: Target,
}

/// A login added in Term. Passwords are not stored. ssh asks for them in the terminal.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Profile {
    pub name: String,
    pub host: String,
    pub user: String,
    pub port: String,
}

impl Profile {
    pub fn address(&self) -> String {
        Target { host: self.host.clone(), user: self.user.clone(), port: String::new() }.address()
    }

    fn connection(&self) -> Connection {
        let options = if self.port.is_empty() { String::new() } else { format!("-p {} ", self.port) };
        Connection {
            name: self.name.clone(),
            command: format!("ssh {options}{}", self.address()),
            target: Target { host: self.host.clone(), user: self.user.clone(), port: self.port.clone() },
        }
    }

    /// These go into a shell command, so anything outside this set is refused.
    pub fn problem(&self) -> Option<&'static str> {
        let has_only = |text: &str, others: &str| text.chars().all(|c| c.is_ascii_alphanumeric() || others.contains(c));
        let starts_well = |text: &str| !text.starts_with(['-', '.', '%']);
        if self.name.trim().is_empty() {
            return Some("Enter a name.");
        }
        if self.host.is_empty() || !has_only(&self.host, "._:%-") || !starts_well(&self.host) {
            return Some("Enter a host name or IP address.");
        }
        if !has_only(&self.user, "._-") || !starts_well(&self.user) {
            return Some("The user name can only have letters, numbers, dots, dashes and underscores.");
        }
        let is_port = has_only(&self.port, "") && self.port.parse::<u16>().is_ok_and(|port| port > 0);
        if !self.port.is_empty() && !is_port {
            return Some("Enter a port from 1 to 65535.");
        }
        None
    }
}

/// A host from ~/.ssh/config.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ConfigHost {
    pub alias: String,
    pub host_name: Option<String>,
    pub user: Option<String>,
    pub port: Option<String>,
}

impl ConfigHost {
    /// ssh replaces %h with the alias.
    fn server(&self) -> String {
        self.host_name.as_ref().map_or_else(|| self.alias.clone(), |name| name.replace("%h", &self.alias))
    }

    /// These accept git commands but do not give you a shell.
    fn is_git_only(&self) -> bool {
        self.user.as_deref() == Some("git") || GIT_HOSTS.contains(&self.server().as_str())
    }

    fn connection(&self) -> Connection {
        let alias = &self.alias;
        let is_plain = alias.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))
            && !alias.starts_with(['-', '.']);
        let command =
            if is_plain { format!("ssh {alias}") } else { format!("ssh -- '{}'", alias.replace('\'', "'\\''")) };
        let target = Target { host: alias.clone(), ..Target::default() };
        Connection { name: alias.clone(), command, target }
    }
}

/// Reads Host, HostName, User and Port. Skips patterns such as `*`, and does not follow Include.
pub fn parse_config(config: &str) -> Vec<ConfigHost> {
    let mut hosts: Vec<ConfigHost> = Vec::new();
    let mut block = 0..0;
    for line in config.lines() {
        let words = line.split(|c: char| c.is_whitespace() || c == '=').filter(|word| !word.is_empty());
        let words: Vec<&str> = words.map(|word| word.trim_matches('"')).collect();
        let [keyword, values @ ..] = &words[..] else { continue };
        let Some(value) = values.first() else { continue };
        let set = |hosts: &mut Vec<ConfigHost>, slot: fn(&mut ConfigHost) -> &mut Option<String>| {
            // ssh uses the first value it finds.
            for host in &mut hosts[block.clone()] {
                slot(host).get_or_insert_with(|| value.to_string());
            }
        };
        match keyword.to_ascii_lowercase().as_str() {
            "host" => {
                let start = hosts.len();
                let aliases = values.iter().filter(|alias| !alias.contains(['*', '?', '!']));
                hosts.extend(aliases.map(|alias| ConfigHost { alias: alias.to_string(), ..ConfigHost::default() }));
                block = start..hosts.len();
            }
            "match" => block = hosts.len()..hosts.len(),
            "hostname" => set(&mut hosts, |host| &mut host.host_name),
            "user" => set(&mut hosts, |host| &mut host.user),
            "port" => set(&mut hosts, |host| &mut host.port),
            _ => {}
        }
    }
    let mut seen = BTreeSet::new();
    hosts.retain(|host| seen.insert(host.alias.clone()));
    hosts
}

#[derive(Clone, Debug, PartialEq)]
pub enum Source {
    /// The number of a saved profile.
    Saved(usize),
    Config,
}

/// One way to connect to a machine.
#[derive(Clone, Debug, PartialEq)]
pub struct Login {
    pub source: Source,
    pub connection: Connection,
    pub address: String,
    /// What sets this login apart from the machine's others, such as `user` for `web1user` on `web1`.
    pub label: String,
    pub is_hidden: bool,
    user: String,
    server: String,
}

impl Login {
    fn is_alias(&self, host: &str) -> bool {
        self.source == Source::Config && self.connection.name == host
    }
}

/// The logins that share a server address.
#[derive(Clone, Debug, PartialEq)]
pub struct Machine {
    pub id: String,
    pub name: String,
    pub logins: Vec<Login>,
}

impl Machine {
    fn new(mut logins: Vec<Login>) -> Machine {
        let has_alias = logins.iter().any(|login| login.source == Source::Config);
        let names = logins.iter().filter(|login| !has_alias || login.source == Source::Config);
        let name = names.map(|login| &login.connection.name).min_by_key(|name| name.chars().count()).unwrap().clone();
        let labels: Vec<String> = logins.iter().map(|login| label(login, &name)).collect();
        for (login, label) in logins.iter_mut().zip(&labels) {
            let is_shared = labels.iter().filter(|other| *other == label).count() > 1;
            login.label = if is_shared { login.connection.name.clone() } else { label.clone() };
        }
        Machine { id: logins[0].server.clone(), name, logins }
    }

    pub fn matches(&self, target: &Target) -> bool {
        self.logins.iter().any(|login| login.is_alias(&target.host)) || self.id == server_id(&target.host, &target.port)
    }

    /// None when the command names a user that none of the logins use.
    pub fn login(&self, target: &Target) -> Option<&Login> {
        if let Some(login) = self.logins.iter().find(|login| login.is_alias(&target.host)) {
            return (target.user.is_empty() || target.user == login.user).then_some(login);
        }
        self.logins.iter().find(|login| self.matches(target) && login.user == target.user)
    }
}

fn server_id(host: &str, port: &str) -> String {
    format!("{}:{}", host.to_lowercase(), if port.is_empty() { "22" } else { port })
}

/// The part of the login's name that was added to the machine's name, or the whole name if it is not built that way.
fn label(login: &Login, machine: &str) -> String {
    let name = &login.connection.name;
    if name == machine {
        return if login.user.is_empty() { "ssh".to_string() } else { login.user.clone() };
    }
    let (letters, base): (Vec<char>, Vec<char>) = (name.chars().collect(), machine.chars().collect());
    let start = letters.iter().zip(&base).take_while(|(a, b)| a == b).count();
    let end = letters[start..].iter().rev().zip(base[start..].iter().rev()).take_while(|(a, b)| a == b).count();
    if start + end != base.len() {
        return name.clone();
    }
    let added: String = letters[start..letters.len() - end].iter().collect();
    let added = added.trim_matches(['-', '_', '.', ' ']);
    if added.is_empty() { name.clone() } else { added.to_string() }
}

/// Everything the sidebar can connect to. Every window shares it.
#[derive(Default)]
pub struct Machines {
    /// In the order each one first appears. Includes hidden logins, so that hiding one does not rename the rest.
    pub all: Vec<Machine>,
    pub profiles: Vec<Profile>,
    pub hidden: BTreeSet<String>,
    /// By the machine's id.
    pub colors: BTreeMap<String, MachineColor>,
    pub error: Option<String>,
    config: Vec<ConfigHost>,
}

impl Machines {
    pub fn new(profiles: Vec<Profile>, hidden: BTreeSet<String>) -> Machines {
        let mut machines = Machines { profiles, hidden, ..Machines::default() };
        machines.group();
        machines
    }

    /// The machine's name in the sidebar, or the host when it is not one of them.
    pub fn name(&self, target: &Target) -> String {
        self.all.iter().find(|machine| machine.matches(target)).map_or(&target.host, |machine| &machine.name).clone()
    }

    /// The id of the machine, also when it is not in the sidebar's list.
    pub fn id(&self, target: &Target) -> String {
        let known = self.all.iter().find(|machine| machine.matches(target));
        known.map_or_else(|| server_id(&target.host, &target.port), |machine| machine.id.clone())
    }

    pub fn color(&self, target: &Target) -> Option<MachineColor> {
        self.colors.get(&self.id(target)).copied()
    }

    /// Connects to the same place again. None for a host that is not safe to put in a command.
    pub fn connection(&self, target: &Target) -> Option<Connection> {
        if let Some(login) = self.all.iter().find_map(|machine| machine.login(target)) {
            return Some(login.connection.clone());
        }
        let Target { host, user, port } = target.clone();
        let profile = Profile { name: host.clone(), host, user, port };
        profile.problem().is_none().then(|| profile.connection())
    }

    /// Picks up edits to ~/.ssh/config. Term never writes to that file.
    pub fn read_config(&mut self) {
        if system::is_offscreen() {
            return;
        }
        self.error = None;
        let path = std::env::home_dir().unwrap().join(".ssh/config");
        match std::fs::read_to_string(path) {
            Ok(text) => self.set_config(parse_config(&text)),
            Err(error) if error.kind() == ErrorKind::NotFound => self.set_config(Vec::new()),
            Err(error) => {
                self.set_config(Vec::new());
                self.error = Some(format!("Could not read ~/.ssh/config: {error}"));
            }
        }
    }

    pub fn set_config(&mut self, config: Vec<ConfigHost>) {
        if config != self.config {
            self.config = config;
            self.group();
        }
    }

    pub fn group(&mut self) {
        let saved = self.profiles.iter().enumerate().map(|(index, profile)| Login {
            source: Source::Saved(index),
            connection: profile.connection(),
            address: profile.address(),
            label: String::new(),
            is_hidden: false,
            user: profile.user.clone(),
            server: server_id(&profile.host, &profile.port),
        });
        let config = self.config.iter().filter(|host| !host.is_git_only()).map(|host| {
            let user = host.user.clone().unwrap_or_default();
            Login {
                source: Source::Config,
                connection: host.connection(),
                address: Target { host: host.server(), user: user.clone(), port: String::new() }.address(),
                label: String::new(),
                is_hidden: self.hidden.contains(&host.alias),
                user,
                server: server_id(&host.server(), host.port.as_deref().unwrap_or_default()),
            }
        });
        let mut groups: Vec<Vec<Login>> = Vec::new();
        for login in saved.chain(config) {
            match groups.iter_mut().find(|group| group[0].server == login.server) {
                Some(group) => group.push(login),
                None => groups.push(vec![login]),
            }
        }
        self.all = groups.into_iter().map(Machine::new).collect();
    }
}
