//! The user's own themes: colors saved under a name, and theme files from Ghostty and iTerm2.

use std::collections::BTreeMap;
use std::path::Path;

use rune::{FileDialogOptions, TextEdit, Tx};

use crate::app::Term;
use crate::settings;
use crate::system;
use crate::theme::{self, THEMES, Theme};

/// The id, the name, the color of labels, and the other colors in the order of `numbers`.
pub type SavedTheme = (String, String, Option<u32>, Vec<u32>);

pub fn save(theme: &Theme) -> SavedTheme {
    let Theme { background, text, cursor, selection, selected_text, .. } = *theme;
    let numbers = [background, text, cursor, selection, selected_text].into_iter().chain(theme.palette);
    (theme.id.to_string(), theme.name.to_string(), theme.labels, numbers.collect())
}

/// None when the settings were changed by hand and a color is missing.
pub fn load((id, name, labels, numbers): SavedTheme) -> Option<Theme> {
    let (&[background, text, cursor, selection, selected_text], palette) = numbers.split_first_chunk()?;
    let palette = palette.try_into().ok()?;
    Some(Theme { id: id.into(), name: name.into(), background, text, cursor, selection, selected_text, labels, palette })
}

/// The colors in a theme file, as Ghostty names them.
type Found = BTreeMap<String, u32>;

/// Reads the text of a theme file. None when it has no background and text color.
fn read(text: &str) -> Option<Theme> {
    let found = if text.contains("<plist") { iterm(text) } else { ghostty(text) };
    let color = |name: &str| found.get(name).copied();
    let (background, text) = (color("background")?, color("foreground")?);
    // What a file leaves out comes from the standard dark or light theme.
    let other = &THEMES[if theme::brightness(background) < 0.5 { 0 } else { 1 }];
    Some(Theme {
        id: "".into(),
        name: "".into(),
        background,
        text,
        cursor: color("cursor-color").unwrap_or(text),
        selection: color("selection-background").unwrap_or(text),
        selected_text: color("selection-foreground").unwrap_or(if color("selection-background").is_some() {
            text
        } else {
            background
        }),
        labels: None,
        palette: std::array::from_fn(|index| color(&index.to_string()).unwrap_or(other.palette[index])),
    })
}

/// Lines such as `background = #1e1e2e` and `palette = 4=#89b4fa`.
fn ghostty(text: &str) -> Found {
    let lines = text.lines().filter_map(|line| line.split_once('='));
    let colors = lines.filter_map(|(name, value)| match name.trim() {
        "palette" => value.split_once('=').and_then(|(index, color)| Some((index.trim().to_string(), hex(color)?))),
        name => Some((name.to_string(), hex(value)?)),
    });
    colors.collect()
}

/// `#1e1e2e`, `1e1e2e` or `#fff`.
fn hex(color: &str) -> Option<u32> {
    let color = color.trim().trim_matches('"');
    let digits = color.strip_prefix('#').unwrap_or(color);
    let number = u32::from_str_radix(digits, 16).ok()?;
    match digits.len() {
        6 => Some(number),
        3 => Some([8, 4, 0].into_iter().fold(0, |color, shift| (color << 8) | (((number >> shift) & 0xf) * 0x11))),
        _ => None,
    }
}

/// A property list with a dictionary of parts for each color.
fn iterm(text: &str) -> Found {
    let mut colors = Found::new();
    let (mut name, mut part) = ("", "");
    let mut parts: BTreeMap<&str, &str> = BTreeMap::new();
    let mut depth = 0;
    for piece in text.split('<').skip(1) {
        let Some((tag, value)) = piece.split_once('>') else { continue };
        match tag {
            "dict" => {
                depth += 1;
                parts.clear();
            }
            "/dict" => {
                if let (2, Some(known), Some(color)) = (depth, iterm_name(name), from_parts(&parts)) {
                    colors.insert(known, color);
                }
                depth -= 1;
            }
            "key" if depth == 1 => name = value.trim(),
            "key" => part = value.trim(),
            "real" | "integer" | "string" => {
                parts.insert(part, value.trim());
            }
            _ => {}
        }
    }
    colors
}

fn iterm_name(name: &str) -> Option<String> {
    let known = match name {
        "Background Color" => "background",
        "Foreground Color" => "foreground",
        "Cursor Color" => "cursor-color",
        "Selection Color" => "selection-background",
        "Selected Text Color" => "selection-foreground",
        _ => name.strip_prefix("Ansi ")?.strip_suffix(" Color")?,
    };
    Some(known.to_string())
}

fn from_parts(parts: &BTreeMap<&str, &str>) -> Option<u32> {
    let part = |name: &str| parts.get(name)?.parse::<f32>().ok();
    let color = [part("Red Component")?, part("Green Component")?, part("Blue Component")?];
    let color = if parts.get("Color Space") == Some(&"P3") { from_p3(color) } else { color };
    let [r, g, b] = color.map(|part| (part.clamp(0.0, 1.0) * 255.0).round() as u8);
    Some(u32::from_be_bytes([0, r, g, b]))
}

/// From the wider colors of newer screens, which use the same curve as sRGB.
fn from_p3(color: [f32; 3]) -> [f32; 3] {
    let [r, g, b] = color.map(|part| if part <= 0.04045 { part / 12.92 } else { ((part + 0.055) / 1.055).powf(2.4) });
    let linear = [
        1.2249 * r - 0.2249 * g,
        -0.0421 * r + 1.0421 * g,
        -0.0196 * r - 0.0786 * g + 1.0982 * b,
    ];
    linear.map(|part| if part <= 0.003_130_8 { part * 12.92 } else { 1.055 * part.powf(1.0 / 2.4) - 0.055 })
}

impl Term {
    /// The theme in use, when it is one of the user's own.
    pub fn own_theme(&self) -> Option<&Theme> {
        self.preferences.themes.iter().find(|theme| theme.id == self.preferences.look.theme)
    }

    /// Saves the colors in use as a theme, and puts the keyboard in its name.
    pub fn save_theme(&mut self, tx: &mut Tx) {
        let look = &self.preferences.look;
        let base = theme::named(&look.theme, &self.preferences.themes);
        let screen = &self.colors.screen;
        let theme = Theme {
            background: screen.background,
            text: screen.text,
            cursor: screen.cursor,
            labels: if look.text.is_some() { None } else { base.labels },
            ..base.clone()
        };
        self.add_theme(theme);
        let name = &mut self.page.theme_name;
        name.set_selection(0, name.text.len());
        tx.scroll_into_view("theme-name");
        tx.focus_in("theme-name", "input", false);
    }

    /// Adds a theme under a name that is free, and picks it.
    fn add_theme(&mut self, mut theme: Theme) {
        let own = &self.preferences.themes;
        let is_used = |name: &str| THEMES.iter().chain(own).any(|theme| theme.name == name);
        if is_used(&theme.name) {
            let name = theme.name.trim_end_matches(|letter: char| letter.is_ascii_digit()).trim_end();
            theme.name = (2..).map(|number| format!("{name} {number}")).find(|name| !is_used(name)).unwrap().into();
        }
        let number = own.iter().filter_map(|theme| theme.id.strip_prefix("own-")?.parse::<u32>().ok()).max().unwrap_or(0);
        theme.id = format!("own-{}", number + 1).into();
        let id = theme.id.to_string();
        self.preferences.themes.push(theme);
        self.pick_theme(&id);
    }

    pub fn rename_theme(&mut self) {
        let name = self.page.theme_name.text.trim().to_string();
        let id = &self.preferences.look.theme;
        if let Some(theme) = self.preferences.themes.iter_mut().find(|theme| theme.id == *id)
            && !name.is_empty()
        {
            theme.name = name.into();
            self.preferences.save();
        }
    }

    pub fn delete_theme(&mut self) {
        let Some(theme) = self.own_theme() else { return };
        let (id, question) = (theme.id.clone(), format!("Delete {}?", theme.name));
        if system::confirm(&question, "Term goes back to its default theme.", "Delete") {
            self.preferences.themes.retain(|theme| theme.id != id);
            self.pick_theme(&THEMES[0].id);
        }
    }

    pub fn choose_theme_file(&mut self, tx: &mut Tx) {
        let options = FileDialogOptions { title: "Import a theme".into(), ..FileDialogOptions::default() };
        tx.open_file(options, |term: &mut Term, answer, tx| match answer {
            Ok(Some(path)) => term.import_theme(&path, tx),
            Ok(None) => {}
            Err(error) => term.page.theme_error = Some(format!("The theme was not imported: {error}")),
        });
    }

    pub fn import_theme(&mut self, path: &Path, tx: &mut Tx) {
        let file = path.file_name().unwrap_or_default().to_string_lossy();
        let theme = match std::fs::read(path) {
            Ok(bytes) => read(&String::from_utf8_lossy(&bytes)).ok_or(format!("{file} is not a theme from Ghostty or iTerm2.")),
            Err(error) => Err(format!("{file} could not be read: {error}")),
        };
        match theme {
            Ok(theme) => {
                let name = file.strip_suffix(".itermcolors").unwrap_or(&file).to_string();
                self.add_theme(Theme { name: name.into(), ..theme });
                tx.in_window(settings::KEY, |tx| tx.scroll_into_view("theme-name"));
            }
            Err(error) => self.page.theme_error = Some(error),
        }
    }

    /// Shows the name of the theme in use in its field.
    pub fn fill_theme_name(&mut self) {
        self.page.theme_name = TextEdit::new(self.own_theme().map_or("", |theme| &theme.name));
    }
}
