//! What the user picked, saved between launches.

use std::collections::{BTreeMap, BTreeSet};
use std::error::Error;

use rune::WindowPlacement;
use rune::prefs::{FromPrefsValue, Prefs, ToPrefsValue};

use crate::files::Editor;
use crate::layout::Edge;
use crate::machines::Profile;
use crate::make_room::SavedChange;
use crate::overlay;
use crate::saved::{SavedLayout, SavedWindow};
use crate::system;
use crate::tabs::Rect;
use crate::templates::Template;
use crate::theme::{CursorShape, Look, MachineColor, Theme};
use crate::themes::{self, SavedTheme};

/// Where a window was: its top left corner, its size, and the display's scale, in pixels.
pub type Frame = (i32, i32, u32, u32, f64);

/// The name, host, user and port.
type SavedProfile = [String; 4];

/// The short name and the command.
type SavedTemplate = [String; 2];

/// The process, the normal frame and the changed frame of another app's window.
type SavedRoom = (i32, [f32; 4], [f32; 4]);

pub struct Preferences {
    store: Prefs,
    pub look: Look,
    /// The themes that the user made or imported.
    pub themes: Vec<Theme>,
    /// How solid the overlay's background is, from 0 to 1.
    pub opacity: f32,
    pub blurs: bool,
    pub overlay_edge: Edge,
    /// The size on the top and the bottom of the screen.
    pub overlay_size: (f32, f32),
    pub side_width: f32,
    pub makes_room: bool,
    pub room_gap: f32,
    /// The windows that make room has moved and not put back yet.
    pub room_changes: Vec<SavedChange>,
    pub alerts_when_needed: bool,
    pub alerts_when_done: bool,
    pub alerts_for_messages: bool,
    /// For commands that ran for a long time. The shell has to report them.
    pub alerts_for_commands: bool,
    /// Whether programs that told how are continued after a restart.
    pub continues_programs: bool,
    /// Off once the user did not want Term in Applications.
    pub offers_to_move: bool,
    /// At the start and once a day.
    pub checks_for_updates: bool,
    /// The program of new terminals. None for the system's.
    pub shell: Option<String>,
    /// None for home.
    pub start_folder: Option<String>,
    /// What opens the files that the user clicks.
    pub editor: Editor,
    pub profiles: Vec<Profile>,
    /// The hosts in ~/.ssh/config that the sidebar leaves out.
    pub hidden_hosts: BTreeSet<String>,
    pub machine_colors: BTreeMap<String, MachineColor>,
    /// Where the last window was.
    frame: Option<Frame>,
    /// What to open again after a restart.
    pub open_windows: Vec<SavedWindow>,
    pub overlay_tabs: Option<SavedWindow>,
    pub layouts: Vec<SavedLayout>,
    pub templates: Vec<Template>,
    /// Why the last change was not saved.
    pub error: Option<String>,
}

impl Preferences {
    /// Tests and pictures start with the defaults and save nothing.
    pub fn open() -> Preferences {
        Preferences::load(if system::is_offscreen() { Prefs::memory() } else { Prefs::open(system::APP_ID) })
    }

    pub fn load(store: Prefs) -> Preferences {
        let standard = Look::default();
        let shape = store.get::<String>("cursorShape");
        let look = Look {
            theme: store.get("theme").unwrap_or(standard.theme),
            background: store.get("backgroundColor"),
            text: store.get("textColor"),
            cursor: store.get("cursorColor"),
            font: store.get("fontFamily").unwrap_or(standard.font),
            font_size: store.get("fontSize").unwrap_or(standard.font_size),
            cursor_shape: CursorShape::ALL
                .into_iter()
                .find(|known| shape.as_deref() == Some(known.id()))
                .unwrap_or(standard.cursor_shape),
        };
        let edge = store.get::<String>("overlayEdge");
        let editor = store.get::<String>("editor");
        let changes: Vec<SavedRoom> = store.get("roomChanges").unwrap_or_default();
        let profiles: Vec<SavedProfile> = store.get("sshProfiles").unwrap_or_default();
        let templates: Vec<SavedTemplate> = store.get("templates").unwrap_or_default();
        let own_themes: Vec<SavedTheme> = store.get("themes").unwrap_or_default();
        let hidden: Vec<String> = store.get("hiddenSSHHosts").unwrap_or_default();
        let colors: Vec<(String, String)> = store.get("machineColors").unwrap_or_default();
        Preferences {
            look,
            themes: own_themes.into_iter().filter_map(themes::load).collect(),
            opacity: store.get("opacity").unwrap_or(0.8),
            blurs: store.get("overlayBlur").unwrap_or(true),
            overlay_edge: Edge::ALL
                .into_iter()
                .find(|known| edge.as_deref() == Some(known.id()))
                .unwrap_or(Edge::Top),
            overlay_size: store.get("overlaySize").unwrap_or(overlay::SIZE),
            side_width: store.get("sideWidth").unwrap_or(overlay::SIDE_WIDTH),
            makes_room: store.get("makesRoom").unwrap_or(false),
            room_gap: store.get("roomGap").unwrap_or(8.0),
            room_changes: changes
                .into_iter()
                .map(|(process, original, applied)| SavedChange {
                    process,
                    original: rect(original),
                    applied: rect(applied),
                })
                .collect(),
            alerts_when_needed: store.get("alertsWhenNeeded").unwrap_or(true),
            alerts_when_done: store.get("alertsWhenDone").unwrap_or(false),
            alerts_for_messages: store.get("alertsForMessages").unwrap_or(true),
            alerts_for_commands: store.get("alertsForCommands").unwrap_or(false),
            continues_programs: store.get("continuesPrograms").unwrap_or(true),
            offers_to_move: store.get("offersToMove").unwrap_or(true),
            checks_for_updates: store.get("checksForUpdates").unwrap_or(true),
            shell: store.get("shell"),
            start_folder: store.get("startFolder"),
            editor: Editor::ALL
                .into_iter()
                .find(|known| editor.as_deref() == Some(known.id()))
                .unwrap_or_else(|| Editor::installed()[0]),
            profiles: profiles
                .into_iter()
                .map(|[name, host, user, port]| Profile { name, host, user, port })
                .collect(),
            hidden_hosts: hidden.into_iter().collect(),
            machine_colors: colors
                .into_iter()
                .filter_map(|(machine, color)| Some((machine, MachineColor::from_id(&color)?)))
                .collect(),
            frame: store.get("windowFrame"),
            open_windows: store.get("openWindows").unwrap_or_default(),
            overlay_tabs: store.get("overlayTabs"),
            layouts: store.get("layouts").unwrap_or_default(),
            templates: templates.into_iter().map(|[name, command]| Template { name, command }).collect(),
            error: None,
            store,
        }
    }

    pub fn has_alerts(&self) -> bool {
        self.alerts_when_needed || self.alerts_when_done || self.alerts_for_messages || self.alerts_for_commands
    }

    pub fn placement(&self) -> Option<WindowPlacement> {
        self.frame.map(placement)
    }

    pub fn set_placement(&mut self, place: &WindowPlacement) {
        self.frame = Some(frame(place));
    }

    /// Writes what changed.
    pub fn save(&mut self) {
        self.error = self.write().err().map(|error| error.to_string());
    }

    fn write(&mut self) -> Result<(), Box<dyn Error>> {
        let Preferences {
            store,
            look,
            themes: own_themes,
            opacity,
            blurs,
            overlay_edge,
            overlay_size,
            side_width,
            makes_room,
            room_gap,
            room_changes,
            alerts_when_needed,
            alerts_when_done,
            alerts_for_messages,
            alerts_for_commands,
            continues_programs,
            offers_to_move,
            checks_for_updates,
            shell,
            start_folder,
            editor,
            profiles,
            hidden_hosts,
            machine_colors,
            frame,
            open_windows,
            overlay_tabs,
            layouts,
            templates,
            error: _,
        } = self;
        let changes: Vec<SavedRoom> = room_changes
            .iter()
            .map(|change| (change.process, numbers(change.original), numbers(change.applied)))
            .collect();
        let profiles: Vec<SavedProfile> =
            profiles.iter().cloned().map(|Profile { name, host, user, port }| [name, host, user, port]).collect();
        let templates: Vec<SavedTemplate> =
            templates.iter().cloned().map(|Template { name, command }| [name, command]).collect();
        let hidden: Vec<String> = hidden_hosts.iter().cloned().collect();
        let colors: Vec<(String, String)> =
            machine_colors.iter().map(|(machine, color)| (machine.clone(), color.id().to_string())).collect();
        put(store, "theme", Some(look.theme.clone()))?;
        put(store, "themes", Some(own_themes.iter().map(themes::save).collect::<Vec<_>>()))?;
        put(store, "backgroundColor", look.background)?;
        put(store, "textColor", look.text)?;
        put(store, "cursorColor", look.cursor)?;
        put(store, "fontFamily", Some(look.font.clone()))?;
        put(store, "fontSize", Some(look.font_size))?;
        put(store, "cursorShape", Some(look.cursor_shape.id().to_string()))?;
        put(store, "opacity", Some(*opacity))?;
        put(store, "overlayBlur", Some(*blurs))?;
        put(store, "overlayEdge", Some(overlay_edge.id().to_string()))?;
        put(store, "overlaySize", Some(*overlay_size))?;
        put(store, "sideWidth", Some(*side_width))?;
        put(store, "makesRoom", Some(*makes_room))?;
        put(store, "roomGap", Some(*room_gap))?;
        put(store, "roomChanges", Some(changes))?;
        put(store, "alertsWhenNeeded", Some(*alerts_when_needed))?;
        put(store, "alertsWhenDone", Some(*alerts_when_done))?;
        put(store, "alertsForMessages", Some(*alerts_for_messages))?;
        put(store, "alertsForCommands", Some(*alerts_for_commands))?;
        put(store, "continuesPrograms", Some(*continues_programs))?;
        put(store, "offersToMove", Some(*offers_to_move))?;
        put(store, "checksForUpdates", Some(*checks_for_updates))?;
        put(store, "shell", shell.clone())?;
        put(store, "startFolder", start_folder.clone())?;
        put(store, "editor", Some(editor.id().to_string()))?;
        put(store, "sshProfiles", Some(profiles))?;
        put(store, "hiddenSSHHosts", Some(hidden))?;
        put(store, "machineColors", Some(colors))?;
        put(store, "openWindows", Some(open_windows.clone()))?;
        put(store, "overlayTabs", overlay_tabs.clone())?;
        put(store, "layouts", Some(layouts.clone()))?;
        put(store, "templates", Some(templates))?;
        put(store, "windowFrame", *frame)
    }
}

pub fn placement((x, y, width, height, scale): Frame) -> WindowPlacement {
    WindowPlacement { position: (x, y), content_size: (width, height), scale, ..WindowPlacement::default() }
}

pub fn frame(place: &WindowPlacement) -> Frame {
    let (position, size) = place.restore.unwrap_or((place.position, place.content_size));
    (position.0, position.1, size.0, size.1, place.scale)
}

fn rect([x, y, width, height]: [f32; 4]) -> Rect {
    Rect::new(x, y, width, height)
}

fn numbers(rect: Rect) -> [f32; 4] {
    [rect.x, rect.y, rect.width, rect.height]
}

fn put<T>(store: &mut Prefs, key: &str, value: Option<T>) -> Result<(), Box<dyn Error>>
where
    T: ToPrefsValue + FromPrefsValue + PartialEq,
{
    if store.get::<T>(key) == value {
        return Ok(());
    }
    match value {
        Some(value) => store.set(key, &value)?,
        None => store.remove(key)?,
    }
    Ok(())
}
