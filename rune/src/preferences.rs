//! What the user picked, saved between launches.

use std::collections::BTreeSet;
use std::error::Error;

use rune::WindowPlacement;
use rune::prefs::{FromPrefsValue, Prefs, ToPrefsValue};

use crate::machines::Profile;
use crate::system;
use crate::theme::{CursorShape, Look};

const APP_ID: &str = "com.mattmiranda55.term.rune";

/// Where the last window was: its top left corner, its size, and the display's scale, in pixels.
type Frame = (i32, i32, u32, u32, f64);

/// The name, host, user and port.
type SavedProfile = [String; 4];

pub struct Preferences {
    store: Prefs,
    pub look: Look,
    /// How solid the overlay's background is, from 0 to 1.
    pub opacity: f32,
    pub blurs: bool,
    pub alerts_when_needed: bool,
    pub alerts_when_done: bool,
    pub profiles: Vec<Profile>,
    /// The hosts in ~/.ssh/config that the sidebar leaves out.
    pub hidden_hosts: BTreeSet<String>,
    frame: Option<Frame>,
    /// Why the last change was not saved.
    pub error: Option<String>,
}

impl Preferences {
    /// Tests and pictures start with the defaults and save nothing.
    pub fn open() -> Preferences {
        Preferences::load(if system::is_offscreen() { Prefs::memory() } else { Prefs::open(APP_ID) })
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
        let profiles: Vec<SavedProfile> = store.get("sshProfiles").unwrap_or_default();
        let hidden: Vec<String> = store.get("hiddenSSHHosts").unwrap_or_default();
        Preferences {
            look,
            opacity: store.get("opacity").unwrap_or(0.8),
            blurs: store.get("overlayBlur").unwrap_or(true),
            alerts_when_needed: store.get("alertsWhenNeeded").unwrap_or(true),
            alerts_when_done: store.get("alertsWhenDone").unwrap_or(false),
            profiles: profiles
                .into_iter()
                .map(|[name, host, user, port]| Profile { name, host, user, port })
                .collect(),
            hidden_hosts: hidden.into_iter().collect(),
            frame: store.get("windowFrame"),
            error: None,
            store,
        }
    }

    pub fn placement(&self) -> Option<WindowPlacement> {
        let (x, y, width, height, scale) = self.frame?;
        Some(WindowPlacement { position: (x, y), content_size: (width, height), scale, ..WindowPlacement::default() })
    }

    pub fn set_placement(&mut self, place: &WindowPlacement) {
        let (position, size) = place.restore.unwrap_or((place.position, place.content_size));
        self.frame = Some((position.0, position.1, size.0, size.1, place.scale));
    }

    /// Writes what changed.
    pub fn save(&mut self) {
        self.error = self.write().err().map(|error| error.to_string());
    }

    fn write(&mut self) -> Result<(), Box<dyn Error>> {
        let Preferences { store, look, opacity, blurs, alerts_when_needed, alerts_when_done, profiles, hidden_hosts, frame, error: _ } = self;
        let profiles: Vec<SavedProfile> =
            profiles.iter().cloned().map(|Profile { name, host, user, port }| [name, host, user, port]).collect();
        let hidden: Vec<String> = hidden_hosts.iter().cloned().collect();
        put(store, "theme", Some(look.theme.clone()))?;
        put(store, "backgroundColor", look.background)?;
        put(store, "textColor", look.text)?;
        put(store, "cursorColor", look.cursor)?;
        put(store, "fontFamily", Some(look.font.clone()))?;
        put(store, "fontSize", Some(look.font_size))?;
        put(store, "cursorShape", Some(look.cursor_shape.id().to_string()))?;
        put(store, "opacity", Some(*opacity))?;
        put(store, "overlayBlur", Some(*blurs))?;
        put(store, "alertsWhenNeeded", Some(*alerts_when_needed))?;
        put(store, "alertsWhenDone", Some(*alerts_when_done))?;
        put(store, "sshProfiles", Some(profiles))?;
        put(store, "hiddenSSHHosts", Some(hidden))?;
        put(store, "windowFrame", *frame)
    }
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
