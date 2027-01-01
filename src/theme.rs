use std::borrow::Cow;

use libghostty_vt::color::{Palette, Rgb};
use libghostty_vt::terminal::CursorStyle;
use rune::Color;

pub const BOLD: f32 = 700.0;
/// Comes with Term, so that it looks the same everywhere.
pub const FONT: &str = "Paper Mono";
/// How much of a machine's color goes into the background of its terminals.
const TINT: f32 = 0.13;

/// A named set of terminal colors. The colors around the terminal are worked out from these.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    /// Saved in the settings, so it must not change.
    pub id: Cow<'static, str>,
    pub name: Cow<'static, str>,
    pub background: u32,
    pub text: u32,
    pub cursor: u32,
    pub selection: u32,
    pub selected_text: u32,
    /// The color of names and labels, when that should not be the terminal's text color.
    pub labels: Option<u32>,
    /// The 8 normal colors, then the 8 bright ones: black, red, green, yellow, blue, magenta, cyan, white.
    pub palette: [u32; 16],
}

/// One of Term's themes, or of the user's own.
pub fn named<'a>(id: &str, own: &'a [Theme]) -> &'a Theme {
    THEMES.iter().chain(own).find(|theme| theme.id == id).unwrap_or(&THEMES[0])
}

pub static THEMES: [Theme; 8] = [
    Theme {
        id: Cow::Borrowed("default"),
        name: Cow::Borrowed("Default"),
        background: 0x242424,
        text: 0xffffff,
        cursor: 0xd0d0d0,
        selection: 0x3f638b,
        selected_text: 0xffffff,
        labels: None,
        palette: [
            0x4a4a4a, 0xf2665c, 0x5cc46b, 0xdcb544, 0x5f9ff2, 0xc586e8, 0x5fbfd6, 0xcccccc, 0x808080, 0xff8a80,
            0x7fe08c, 0xf5d06a, 0x8dbcff, 0xdda8f7, 0x8fdcee, 0xffffff,
        ],
    },
    Theme {
        id: Cow::Borrowed("light"),
        name: Cow::Borrowed("Light"),
        background: 0xffffff,
        text: 0x1f2328,
        cursor: 0x4a4f57,
        selection: 0xb6d7ff,
        selected_text: 0x1f2328,
        labels: None,
        palette: [
            0x24292f, 0xcf222e, 0x116329, 0x7d5a00, 0x0969da, 0x8250df, 0x1b7c83, 0x6e7781, 0x57606a, 0xa40e26,
            0x1a7f37, 0x8f6700, 0x218bff, 0xa475f9, 0x3192aa, 0x8c959f,
        ],
    },
    // Tokyo Night with purple text and a pink cursor.
    Theme {
        id: Cow::Borrowed("tokyo-night"),
        name: Cow::Borrowed("Tokyo Night"),
        background: 0x24283b,
        text: 0xbb9af7,
        cursor: 0xff4785,
        selection: 0x7aa2f7,
        selected_text: 0x24283b,
        labels: Some(0xc0caf5),
        palette: [
            0x414868, 0xf7768e, 0x73daca, 0xe0af68, 0x7aa2f7, 0xbb9af7, 0x7dcfff, 0xc0caf5, 0x6a7799, 0xff99a8,
            0xb8e986, 0xf4cc70, 0x9cc1ff, 0xd6b3ff, 0xa3e6ff, 0xe0e6ff,
        ],
    },
    // The rest use the colors that ship with Ghostty.
    Theme {
        id: Cow::Borrowed("dracula"),
        name: Cow::Borrowed("Dracula"),
        background: 0x282a36,
        text: 0xf8f8f2,
        cursor: 0xf8f8f2,
        selection: 0x44475a,
        selected_text: 0xffffff,
        labels: None,
        palette: [
            0x21222c, 0xff5555, 0x50fa7b, 0xf1fa8c, 0xbd93f9, 0xff79c6, 0x8be9fd, 0xf8f8f2, 0x6272a4, 0xff6e6e,
            0x69ff94, 0xffffa5, 0xd6acff, 0xff92df, 0xa4ffff, 0xffffff,
        ],
    },
    Theme {
        id: Cow::Borrowed("nord"),
        name: Cow::Borrowed("Nord"),
        background: 0x2e3440,
        text: 0xd8dee9,
        cursor: 0xeceff4,
        selection: 0xeceff4,
        selected_text: 0x4c566a,
        labels: None,
        palette: [
            0x3b4252, 0xbf616a, 0xa3be8c, 0xebcb8b, 0x81a1c1, 0xb48ead, 0x88c0d0, 0xe5e9f0, 0x596377, 0xbf616a,
            0xa3be8c, 0xebcb8b, 0x81a1c1, 0xb48ead, 0x8fbcbb, 0xeceff4,
        ],
    },
    Theme {
        id: Cow::Borrowed("catppuccin"),
        name: Cow::Borrowed("Catppuccin"),
        background: 0x1e1e2e,
        text: 0xcdd6f4,
        cursor: 0xf5e0dc,
        selection: 0xf5e0dc,
        selected_text: 0x1e1e2e,
        labels: None,
        palette: [
            0x45475a, 0xf38ba8, 0xa6e3a1, 0xf9e2af, 0x89b4fa, 0xf5c2e7, 0x94e2d5, 0xbac2de, 0x585b70, 0xf7aec2,
            0xc2ecbf, 0xfcd682, 0xaeccfc, 0xf398da, 0xb1eae1, 0xa6adc8,
        ],
    },
    Theme {
        id: Cow::Borrowed("gruvbox"),
        name: Cow::Borrowed("Gruvbox"),
        background: 0x282828,
        text: 0xebdbb2,
        cursor: 0xebdbb2,
        selection: 0x665c54,
        selected_text: 0xebdbb2,
        labels: None,
        palette: [
            0x282828, 0xcc241d, 0x98971a, 0xd79921, 0x458588, 0xb16286, 0x689d6a, 0xa89984, 0x928374, 0xfb4934,
            0xb8bb26, 0xfabd2f, 0x83a598, 0xd3869b, 0x8ec07c, 0xebdbb2,
        ],
    },
    Theme {
        id: Cow::Borrowed("rose-pine"),
        name: Cow::Borrowed("Rosé Pine"),
        background: 0x191724,
        text: 0xe0def4,
        cursor: 0xe0def4,
        selection: 0x403d52,
        selected_text: 0xe0def4,
        labels: None,
        palette: [
            0x26233a, 0xeb6f92, 0x31748f, 0xf6c177, 0x9ccfd8, 0xc4a7e7, 0xebbcba, 0xe0def4, 0x6e6a86, 0xeb6f92,
            0x31748f, 0xf6c177, 0x9ccfd8, 0xc4a7e7, 0xebbcba, 0xe0def4,
        ],
    },
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CursorShape {
    Block,
    Bar,
    Underline,
}

impl CursorShape {
    pub const ALL: [CursorShape; 3] = [CursorShape::Block, CursorShape::Bar, CursorShape::Underline];

    /// Saved in the settings, so it must not change.
    pub fn id(self) -> &'static str {
        match self {
            CursorShape::Block => "block",
            CursorShape::Bar => "bar",
            CursorShape::Underline => "underline",
        }
    }

    pub fn style(self) -> CursorStyle {
        match self {
            CursorShape::Block => CursorStyle::Block,
            CursorShape::Bar => CursorStyle::Bar,
            CursorShape::Underline => CursorStyle::Underline,
        }
    }
}

/// A color that the user gave a machine.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MachineColor {
    Red,
    Orange,
    Yellow,
    Green,
    Blue,
    Purple,
}

impl MachineColor {
    pub const ALL: [MachineColor; 6] = [
        MachineColor::Red,
        MachineColor::Orange,
        MachineColor::Yellow,
        MachineColor::Green,
        MachineColor::Blue,
        MachineColor::Purple,
    ];

    pub fn name(self) -> &'static str {
        match self {
            MachineColor::Red => "Red",
            MachineColor::Orange => "Orange",
            MachineColor::Yellow => "Yellow",
            MachineColor::Green => "Green",
            MachineColor::Blue => "Blue",
            MachineColor::Purple => "Purple",
        }
    }

    /// Saved in the settings, so it must not change.
    pub fn id(self) -> &'static str {
        match self {
            MachineColor::Red => "red",
            MachineColor::Orange => "orange",
            MachineColor::Yellow => "yellow",
            MachineColor::Green => "green",
            MachineColor::Blue => "blue",
            MachineColor::Purple => "purple",
        }
    }

    pub fn from_id(id: &str) -> Option<MachineColor> {
        MachineColor::ALL.into_iter().find(|color| color.id() == id)
    }

    fn rgb(self, is_dark: bool) -> u32 {
        let (dark, light) = match self {
            MachineColor::Red => (0xff6b61, 0xc9252d),
            MachineColor::Orange => (0xff9f45, 0xb85c00),
            MachineColor::Yellow => (0xf2d15c, 0x8a6a00),
            MachineColor::Green => (0x6fd68a, 0x1a7f37),
            MachineColor::Blue => (0x74b3ff, 0x0969da),
            MachineColor::Purple => (0xc79bff, 0x8250df),
        };
        if is_dark { dark } else { light }
    }
}

/// What the user picked under Appearance in the settings.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub theme: String,
    /// Colors that replace the theme's own.
    pub background: Option<u32>,
    pub text: Option<u32>,
    pub cursor: Option<u32>,
    pub font: String,
    pub font_size: f32,
    pub cursor_shape: CursorShape,
}

impl Default for Look {
    fn default() -> Look {
        Look {
            theme: THEMES[0].id.to_string(),
            background: None,
            text: None,
            cursor: None,
            font: FONT.to_string(),
            font_size: 13.0,
            cursor_shape: CursorShape::Block,
        }
    }
}

impl Look {
    pub fn has_custom_colors(&self) -> bool {
        self.background.is_some() || self.text.is_some() || self.cursor.is_some()
    }

    /// `own` is the themes that the user made or imported.
    pub fn colors(&self, own: &[Theme]) -> Colors {
        let theme = named(&self.theme, own);
        let background = self.background.unwrap_or(theme.background);
        let readable = |color: u32| {
            let behind = brightness(background);
            if (brightness(color) - behind).abs() > 0.35 {
                color
            } else if behind < 0.5 {
                0xffffff
            } else {
                0x1f2328
            }
        };
        // A custom background can make the theme's text or cursor unreadable, so those give way.
        let fitting = |color: u32| if self.background.is_some() { readable(color) } else { color };
        let text = self.text.unwrap_or_else(|| fitting(theme.text));
        let cursor = self.cursor.unwrap_or_else(|| fitting(theme.cursor));
        // Readable even when the custom text color is not, so that the settings can be found again.
        let labels = readable(self.text.or(theme.labels).unwrap_or(text));

        let is_dark = brightness(background) < 0.5;
        let raised = |amount| Color::srgb(mixed(background, labels, amount));
        let pick = |dark, light| Color::srgb(if is_dark { dark } else { light });
        Colors {
            is_dark,
            screen: ScreenColors {
                background,
                text,
                cursor,
                selection: theme.selection,
                selected_text: theme.selected_text,
                palette: theme.palette,
            },
            background: Color::srgb(background),
            chrome: Color::srgb(mixed(background, 0x000000, if is_dark { 0.25 } else { 0.06 })),
            panel: raised(0.07),
            row_hover: raised(0.11),
            raised: raised(0.15),
            button: raised(0.19),
            button_hover: raised(0.29),
            text: Color::srgb(labels),
            secondary_text: Color::srgb(mixed(labels, background, 0.35)),
            // These mean the same thing in every theme, and some themes' greens and yellows look alike.
            connected_text: pick(0xffb3cb, 0xb4235f),
            open: pick(0x5fd38a, 0x1a7f37),
            running: pick(0xf0b25a, 0xc27c00),
            attention: pick(0x74b3ff, 0x0969da),
            failed: pick(0xff7b72, 0xcf222e),
        }
    }
}

/// The colors inside a terminal.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScreenColors {
    pub background: u32,
    pub text: u32,
    pub cursor: u32,
    pub selection: u32,
    pub selected_text: u32,
    palette: [u32; 16],
}

impl ScreenColors {
    /// With some of a machine's color in the background.
    pub fn tinted(self, color: MachineColor) -> ScreenColors {
        let color = color.rgb(brightness(self.background) < 0.5);
        ScreenColors { background: mixed(self.background, color, TINT), ..self }
    }

    /// For text that was found.
    pub fn mark(&self) -> u32 {
        self.palette[3]
    }

    pub fn palette(&self) -> Palette {
        let mut palette = Palette::default();
        for (entry, color) in palette.0.iter_mut().zip(self.palette) {
            *entry = rgb(color);
        }
        palette
    }
}

/// The colors around the terminals, and in them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Colors {
    pub is_dark: bool,
    pub screen: ScreenColors,
    pub background: Color,
    /// Around the terminal, and darker than it.
    pub chrome: Color,
    pub panel: Color,
    pub row_hover: Color,
    pub raised: Color,
    pub button: Color,
    pub button_hover: Color,
    pub text: Color,
    pub secondary_text: Color,
    pub connected_text: Color,
    pub open: Color,
    pub running: Color,
    /// A program is waiting for the user.
    pub attention: Color,
    pub failed: Color,
}

impl Colors {
    /// For a machine's name and the sessions on it.
    pub fn machine(&self, color: Option<MachineColor>) -> Color {
        color.map_or(self.connected_text, |color| Color::srgb(color.rgb(self.is_dark)))
    }
}

pub fn rgb(color: u32) -> Rgb {
    let [_, r, g, b] = color.to_be_bytes();
    Rgb { r, g, b }
}

fn mixed(color: u32, other: u32, amount: f32) -> u32 {
    let (from, to) = (color.to_be_bytes(), other.to_be_bytes());
    let part = |index: usize| {
        let (from, to) = (f32::from(from[index]), f32::from(to[index]));
        (from + (to - from) * amount).round() as u8
    };
    u32::from_be_bytes([0, part(1), part(2), part(3)])
}

/// From 0 to 1, as the eye sees it.
pub fn brightness(color: u32) -> f32 {
    let [_, r, g, b] = color.to_be_bytes();
    (0.299 * f32::from(r) + 0.587 * f32::from(g) + 0.114 * f32::from(b)) / 255.0
}
