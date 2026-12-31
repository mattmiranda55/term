//! Windows and tabs without their shells, so that they can be saved and opened again.

use rune::prefs::{FromPrefsValue, ToPrefsValue};
use rune::rune_json::Value;

use crate::preferences::Frame;
use crate::resume::Program;
use crate::ssh::Target;
use crate::tabs::{Node, Split};

/// Where a terminal was.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Place {
    /// On this machine, also when it was connected to another one.
    pub folder: Option<String>,
    /// The machine it was connected to with ssh.
    pub target: Option<Target>,
    /// What ran there and can be continued.
    pub program: Option<Program>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SavedTab {
    pub root: Node<Place>,
    /// Counted from the left and the top.
    pub focused: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SavedWindow {
    pub tabs: Vec<SavedTab>,
    pub selected: usize,
    pub has_sidebar: bool,
    /// None for the overlay, which has its own place.
    pub frame: Option<Frame>,
}

/// A tab that the user saved under a name.
#[derive(Clone, Debug, PartialEq)]
pub struct SavedLayout {
    pub name: String,
    pub tab: SavedTab,
}

fn object<const N: usize>(entries: [(&str, Result<Value, String>); N]) -> Result<Value, String> {
    let entries = entries.into_iter().map(|(name, value)| Ok((name.to_string(), value?)));
    Ok(Value::Object(entries.collect::<Result<_, String>>()?))
}

fn read<T: FromPrefsValue>(value: &Value, name: &str) -> Option<T> {
    T::from_prefs_value(value.get(name)?)
}

impl ToPrefsValue for Node<Place> {
    fn to_prefs_value(&self) -> Result<Value, String> {
        match self {
            Node::Pane(Place { folder, target, program }) => {
                let target = target.clone().map(|Target { host, user, port }| [host, user, port]);
                let program = program.clone().map(|Program { words, folder }| (folder, words));
                object([
                    ("folder", folder.to_prefs_value()),
                    ("ssh", target.to_prefs_value()),
                    ("program", program.to_prefs_value()),
                ])
            }
            Node::Split(split) => object([
                ("sideBySide", split.is_side_by_side.to_prefs_value()),
                ("fraction", split.fraction.to_prefs_value()),
                ("first", split.first.to_prefs_value()),
                ("second", split.second.to_prefs_value()),
            ]),
        }
    }
}

impl FromPrefsValue for Node<Place> {
    fn from_prefs_value(value: &Value) -> Option<Self> {
        if value.get("folder").is_some() {
            let target: Option<[String; 3]> = read(value, "ssh")?;
            let target = target.map(|[host, user, port]| Target { host, user, port });
            // Missing in what older versions saved.
            let program: Option<(String, Vec<String>)> = read(value, "program").unwrap_or_default();
            let program = program.map(|(folder, words)| Program { words, folder });
            return Some(Node::Pane(Place { folder: read(value, "folder")?, target, program }));
        }
        Some(Node::Split(Box::new(Split {
            is_side_by_side: read(value, "sideBySide")?,
            fraction: read(value, "fraction")?,
            first: read(value, "first")?,
            second: read(value, "second")?,
        })))
    }
}

impl SavedTab {
    /// Only the places, for a layout that can be opened many times.
    pub fn without_programs(&self) -> SavedTab {
        SavedTab { root: self.root.map(&mut |place| Place { program: None, ..place.clone() }), ..*self }
    }
}

impl ToPrefsValue for SavedTab {
    fn to_prefs_value(&self) -> Result<Value, String> {
        object([("terminals", self.root.to_prefs_value()), ("focused", self.focused.to_prefs_value())])
    }
}

impl FromPrefsValue for SavedTab {
    fn from_prefs_value(value: &Value) -> Option<Self> {
        Some(SavedTab { root: read(value, "terminals")?, focused: read(value, "focused")? })
    }
}

impl ToPrefsValue for SavedLayout {
    fn to_prefs_value(&self) -> Result<Value, String> {
        object([("name", self.name.to_prefs_value()), ("tab", self.tab.to_prefs_value())])
    }
}

impl FromPrefsValue for SavedLayout {
    fn from_prefs_value(value: &Value) -> Option<Self> {
        Some(SavedLayout { name: read(value, "name")?, tab: read(value, "tab")? })
    }
}

impl ToPrefsValue for SavedWindow {
    fn to_prefs_value(&self) -> Result<Value, String> {
        object([
            ("tabs", self.tabs.to_prefs_value()),
            ("selected", self.selected.to_prefs_value()),
            ("sidebar", self.has_sidebar.to_prefs_value()),
            ("frame", self.frame.to_prefs_value()),
        ])
    }
}

impl FromPrefsValue for SavedWindow {
    fn from_prefs_value(value: &Value) -> Option<Self> {
        Some(SavedWindow {
            tabs: read(value, "tabs")?,
            selected: read(value, "selected")?,
            has_sidebar: read(value, "sidebar")?,
            frame: read(value, "frame")?,
        })
    }
}
