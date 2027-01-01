//! The settings window.

use std::path::{Path, PathBuf};

use rune::{
    Color, Cx, El, FileDialogOptions, KeyEvent, LoginItemStatus, MacWindowOptions, PopupItem, PopupMenu, ScrollSpec, SharedWindowSpec, TextEdit, Tx,
    WindowOptions, col, edit_access, el, row, text,
};
use rune_kit_core::{
    Button, ColorPicker, Combobox, ComboboxOption, ComboboxState, Hsv, IconButton, Kit, Popover, SegmentedControl,
    Slider, Switch, TextInput,
};

use crate::alerts;
use crate::session;
use crate::app::Term;
use crate::commands::{self, Command};
use crate::files::Editor;
use crate::icons;
use crate::layout::Edge;
use crate::layouts;
use crate::pane;
use crate::preferences::Preferences;
use crate::reports;
use crate::shells;
use crate::system;
use crate::templates::Template;
use crate::theme::{self, CursorShape, Look, THEMES, Theme};

pub const KEY: &str = "settings";
/// The tab with the templates.
const TEMPLATES: usize = 3;
const SIZE: (f32, f32) = (520.0, 640.0);
/// The space above the tabs. On macOS the red, yellow and green buttons are there, drawn over the page.
const ABOVE_TABS: f32 = if cfg!(target_os = "macos") { 36.0 } else { 14.0 };
const FONT_SIZES: std::ops::RangeInclusive<f32> = 9.0..=28.0;
const CARD: (f32, f32) = (108.0, 58.0);

/// What the settings window shows right now.
pub struct Page {
    tab: usize,
    fonts: ComboboxState,
    /// The color whose picker is open.
    picking: Option<Part>,
    color: Hsv,
    hex: TextEdit,
    /// The name of the theme in use, when it is the user's own.
    pub theme_name: TextEdit,
    /// Why a theme was not imported.
    pub theme_error: Option<String>,
    login: LoginItemStatus,
    login_error: Option<String>,
    /// Why the shell or the start folder was not changed.
    start_error: Option<String>,
    /// Why the alerts for long commands were not changed.
    pub reports_error: Option<String>,
    pub reports_question: Option<reports::Question>,
    pub alerts_blocked: bool,
    can_move_windows: bool,
    /// The fields for each template's short name and command.
    pub templates: Vec<(TextEdit, TextEdit)>,
}

impl Default for Page {
    fn default() -> Page {
        Page {
            tab: 0,
            fonts: ComboboxState::default(),
            picking: None,
            color: Hsv::new(0.0, 0.0, 0.0),
            hex: TextEdit::new(""),
            theme_name: TextEdit::new(""),
            theme_error: None,
            login: LoginItemStatus::Disabled,
            login_error: None,
            start_error: None,
            reports_error: None,
            reports_question: None,
            alerts_blocked: false,
            can_move_windows: system::can_move_windows(),
            templates: Vec::new(),
        }
    }
}

#[cfg(any(test, debug_assertions))]
impl Page {
    pub fn show_tab(&mut self, tab: usize) {
        self.tab = tab;
    }
}

/// A color that the user can replace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Part {
    Background,
    Text,
    Cursor,
}

impl Part {
    fn name(self) -> &'static str {
        match self {
            Part::Background => "Background",
            Part::Text => "Text",
            Part::Cursor => "Cursor",
        }
    }

    fn slot(self, look: &mut Look) -> &mut Option<u32> {
        match self {
            Part::Background => &mut look.background,
            Part::Text => &mut look.text,
            Part::Cursor => &mut look.cursor,
        }
    }

    fn in_use(self, term: &Term) -> u32 {
        let screen = &term.colors.screen;
        match self {
            Part::Background => screen.background,
            Part::Text => screen.text,
            Part::Cursor => screen.cursor,
        }
    }
}

impl Term {
    pub fn show_settings(&mut self, tx: &mut Tx) {
        if self.is_settings_open {
            tx.focus_window(KEY);
            return;
        }
        self.open_settings();
    }

    pub fn open_settings(&mut self) {
        self.is_settings_open = true;
        // Start at login can also be changed in the system's settings, so it is read every time.
        let templates = self.preferences.templates.iter();
        let templates = templates.map(|template| (TextEdit::new(&template.name), TextEdit::new(&template.command)));
        self.page = Page { login: system::login_status(), templates: templates.collect(), ..Page::default() };
        self.fill_theme_name();
        alerts::check_permission(self.app.clone());
        self.app.open_shared_window(spec());
    }

    /// Changes how terminals look, in every window.
    fn change_look(&mut self, change: impl FnOnce(&mut Look)) {
        change(&mut self.preferences.look);
        self.look_changed();
        self.preferences.save();
    }

    /// Also drops custom colors, so that a theme always looks like its card.
    pub fn pick_theme(&mut self, id: &str) {
        self.page.picking = None;
        self.page.theme_error = None;
        self.change_look(|look| {
            look.theme = id.to_string();
            (look.background, look.text, look.cursor) = (None, None, None);
        });
        self.fill_theme_name();
    }

    fn pick_color(&mut self, part: Part, color: Hsv) {
        self.page.color = color;
        let [r, g, b] = color.to_srgb8();
        self.change_look(|look| *part.slot(look) = Some(u32::from_be_bytes([0, r, g, b])));
    }

    fn open_picker(&mut self, part: Part) {
        let [_, r, g, b] = part.in_use(self).to_be_bytes();
        self.page.color = Hsv::from_srgb8([r, g, b]);
        self.page.hex = TextEdit::new(&self.page.color.hex());
        self.page.picking = Some(part);
    }

    pub fn reset_font_size(&mut self) {
        self.change_look(|look| look.font_size = Look::default().font_size);
    }

    pub fn resize_font(&mut self, change: f32) {
        self.change_look(|look| {
            look.font_size = (look.font_size + change).clamp(*FONT_SIZES.start(), *FONT_SIZES.end());
        });
    }

    fn toggle_login(&mut self) {
        let result = system::set_starts_at_login(!starts_at_login(self.page.login));
        self.page.login_error = result.err();
        self.page.login = system::login_status();
    }

    fn settings_key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        match commands::find(event, tx.key_base()) {
            Some(Command::Close) => tx.close_window(),
            Some(Command::NewWindow | Command::NewTab) => self.new_window(),
            Some(Command::Minimize) => tx.minimize(),
            Some(Command::Quit) => tx.request_quit(),
            _ => return false,
        }
        true
    }
}

fn starts_at_login(status: LoginItemStatus) -> bool {
    matches!(status, LoginItemStatus::Enabled | LoginItemStatus::RequiresApproval)
}

pub fn spec() -> SharedWindowSpec<Term> {
    let mut options = WindowOptions::default();
    options.resizable = false;
    options.always_on_top = true;
    SharedWindowSpec::new(KEY, "Term Settings", SIZE, view)
        .options(options)
        // Above the overlay, which would otherwise cover its own settings.
        .macos_window(MacWindowOptions::default().level(4))
        .centered()
        .keep_app_alive()
        .on_key(Term::settings_key)
        // The user can come back from allowing something.
        .on_focus(|term, _, _| term.page.can_move_windows = system::can_move_windows())
        .on_close(|term, _| term.is_settings_open = false)
}

pub fn view(term: &Term, cx: &mut Cx<Term>) -> El {
    let mut kit = Kit::neutral(cx.system_dark());
    kit.c.bg_accent = cx.accent();
    kit.c.border_focus = cx.accent();
    let k = &kit;
    let mut layer = Vec::new();
    let sections = match term.page.tab {
        0 => appearance(term, k, &mut layer),
        1 => overlay(term, k),
        2 => saved_layouts(term, k),
        TEMPLATES => command_templates(term, k),
        _ => general(term, k),
    };
    reports::question(term, k, &mut layer);
    let tabs = SegmentedControl::new(&["Appearance", "Overlay", "Layouts", "Templates", "General"], Some(term.page.tab))
        .key("tabs")
        .label("Settings")
        .as_tabs()
        .fit()
        .on_pick(|term: &mut Term, tab, _| {
            term.page.tab = tab;
            term.page.picking = None;
        })
        .build(k);
    let mut page = col()
        .key("page")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .px(20.0)
        .pt(4.0)
        .pb(20.0)
        .gap(20.0)
        .children(sections);
    if let Some(error) = &term.preferences.error {
        page = page.child(problem(k, "save-error", format!("Term could not save your settings: {error}")));
    }
    let window = col()
        .w_full()
        .h_full()
        .fill(k.c.page)
        .child(row().w_full().justify_center().pt(ABOVE_TABS).pb(14.0).shrink_by(0.0).child(tabs))
        .child(page);
    rune_kit_core::root(window, layer)
}

fn section(k: &Kit, title: &str, rows: Vec<El>) -> El {
    let mut card = col().w_full().px(14.0).radius(10.0).fill(k.c.bg_base).border(1.0, k.c.border_base);
    for (index, line) in rows.into_iter().enumerate() {
        if index > 0 {
            card = card.child(el().w_full().h(1.0).fill(k.c.border_muted).a11y_hidden());
        }
        card = card.child(line);
    }
    let section = col().w_full().gap(8.0).shrink_by(0.0);
    let section = if title.is_empty() {
        section
    } else {
        section.child(text(title).font(k.ty.small_medium).color(k.c.text_muted).pl(4.0))
    };
    section.child(card)
}

/// A name with what it does below it, and a control at the end.
fn line(k: &Kit, name: &str, detail: &str, control: El) -> El {
    let mut words = col().grow(1.0).min_w(0.0).gap(2.0).child(text(name).font(k.ty.ui).color(k.c.text_base));
    if !detail.is_empty() {
        words = words.child(text(detail).font(k.ty.small).color(k.c.text_muted).w_full().wrap());
    }
    row().w_full().min_h(44.0).py(9.0).gap(16.0).items_center().child(words).child(control.shrink_by(0.0))
}

fn problem(k: &Kit, key: &str, message: String) -> El {
    text(message).key(key).font(k.ty.small).color(k.c.danger.fg).w_full().wrap().py(10.0)
}

fn switch(k: &Kit, key: &str, name: &str, is_on: bool, toggle: impl Fn(&mut Term) + 'static) -> El {
    Switch::new(is_on).key(key).label(name).hide_label().on_toggle(toggle).build(k)
}

// Appearance

fn appearance(term: &Term, k: &Kit, layer: &mut Vec<El>) -> Vec<El> {
    let look = &term.preferences.look;
    let mut grid = col().key("themes").w_full().py(12.0).gap(12.0).role("radiogroup").label("Theme");
    let themes: Vec<&Theme> = THEMES.iter().chain(&term.preferences.themes).collect();
    for themes in themes.chunks(4) {
        let cards = themes.iter().map(|theme| theme_card(k, theme, theme.id == look.theme));
        let empty = (themes.len()..4).map(|_| el().w(CARD.0));
        grid = grid.child(row().w_full().justify_between().children(cards).children(empty));
    }
    let mut theme_rows = vec![grid];
    if term.own_theme().is_some() {
        let name = TextInput::new(&term.page.theme_name)
            .label("Name")
            .width(None)
            .on_edit(|term: &mut Term| &mut term.page.theme_name)
            .on_change(|term: &mut Term, _: &mut Tx| term.rename_theme())
            .build(k);
        let delete = Button::new("Delete\u{2026}").on_press(|term: &mut Term, _: &mut Tx| term.delete_theme());
        let name = el().key("theme-name").w(220.0).child(name);
        let control = row().gap(8.0).items_center().child(name).child(delete.build(k).key("delete-theme"));
        theme_rows.push(line(k, "Name", "", control));
    }
    let import = Button::new("Import\u{2026}").on_press(Term::choose_theme_file).build(k).key("import-theme");
    theme_rows.push(line(k, "Theme from Ghostty or iTerm2", "", import));
    if let Some(error) = &term.page.theme_error {
        theme_rows.push(problem(k, "theme-error", error.clone()));
    }
    let mut colors: Vec<El> = [Part::Background, Part::Text, Part::Cursor]
        .into_iter()
        .map(|part| line(k, part.name(), "", color_button(term, k, part, layer)))
        .collect();
    if look.has_custom_colors() {
        let reset = Button::new("Use the theme's colors").on_press(|term: &mut Term, _: &mut Tx| {
            let theme = term.preferences.look.theme.clone();
            term.pick_theme(&theme);
        });
        let save = Button::new("Save as a theme").on_press(Term::save_theme).build(k).key("save-theme");
        colors.push(row().w_full().py(9.0).gap(8.0).child(save).child(reset.build(k).key("theme-colors")));
    }
    let shape = CursorShape::ALL.iter().position(|shape| *shape == look.cursor_shape);
    let shapes = SegmentedControl::new(&["Block", "Bar", "Underline"], shape)
        .key("cursor-shape")
        .label("Cursor shape")
        .fit()
        .on_pick(|term: &mut Term, index, _| term.change_look(|look| look.cursor_shape = CursorShape::ALL[index]))
        .build(k);
    vec![
        section(k, "Theme", theme_rows),
        section(k, "Your own colors", colors),
        section(
            k,
            "Text and cursor",
            vec![
                line(k, "Font", "", font_picker(term, k, layer)),
                line(k, "Size", "", font_size(k, look.font_size)),
                line(k, "Cursor shape", "", shapes),
            ],
        ),
    ]
}

/// A small terminal in the theme's colors.
fn theme_card(k: &Kit, theme: &Theme, is_selected: bool) -> El {
    let font = k.ty.mono;
    let word = |word: &str, color: u32| text(word).font(font).color(Color::srgb(color));
    let prompt = row()
        .gap(4.0)
        .items_center()
        .child(word("~", theme.palette[4]))
        .child(word("ls", theme.text))
        .child(el().size(5.0, 11.0).fill(Color::srgb(theme.cursor)));
    let dots = theme.palette[1..7].iter().map(|color| el().size(7.0, 7.0).radius(3.5).fill(Color::srgb(*color)));
    let border = if is_selected { (2.5, k.c.bg_accent) } else { (1.0, k.c.border_base) };
    let screen = col()
        .size(CARD.0, CARD.1)
        .padding(9.0)
        .gap(7.0)
        .justify_center()
        .radius(8.0)
        .fill(Color::srgb(theme.background))
        .border(border.0, border.1)
        .child(prompt)
        .child(row().gap(4.0).children(dots));
    let (name_font, name_color) =
        if is_selected { (k.ty.small_medium, k.c.text_base) } else { (k.ty.small, k.c.text_muted) };
    let id = theme.id.to_string();
    col()
        .key(format!("theme-{id}"))
        .w(CARD.0)
        .gap(5.0)
        .items_center()
        .role("radio")
        .label(theme.name.as_ref())
        .checked(is_selected)
        .focusable(true)
        .on_press(move |term: &mut Term, _: &mut Tx| term.pick_theme(&id))
        .child(screen.a11y_hidden())
        .child(text(theme.name.as_ref()).font(name_font).color(name_color).truncate().max_w(CARD.0).a11y_hidden())
}

fn color_button(term: &Term, k: &Kit, part: Part, layer: &mut Vec<El>) -> El {
    let is_open = term.page.picking == Some(part);
    let swatch = el()
        .key(format!("color-{}", part.name()))
        .size(44.0, 22.0)
        .radius(6.0)
        .fill(Color::srgb(part.in_use(term)))
        .border(1.0, k.c.border_strong)
        .label(format!("{} color", part.name()))
        .focusable(true)
        .on_press(move |term: &mut Term, _: &mut Tx| {
            if term.page.picking == Some(part) { term.page.picking = None } else { term.open_picker(part) }
        });
    let mut popover = Popover::new(format!("picker-{}", part.name()))
        .label(format!("{} color", part.name()))
        .trigger(swatch)
        .open(is_open)
        .close_on_escape(true)
        .on_close(|term: &mut Term| term.page.picking = None);
    if is_open {
        let picker = ColorPicker::new(term.page.color)
            .on_change(move |term: &mut Term, color, _| term.pick_color(part, color))
            .hex_field(&term.page.hex, |term: &mut Term| &mut term.page.hex);
        popover = popover.child(picker.build(k));
    }
    popover.build(k, layer)
}

fn font_picker(term: &Term, k: &Kit, layer: &mut Vec<El>) -> El {
    let current = &term.preferences.look.font;
    let mut names = vec![current.clone()];
    // Listing every font takes a while, so it waits until the list is open.
    if term.page.fonts.is_open() {
        names.push(theme::FONT.to_string());
        names.extend(system::fixed_width_fonts());
        names.sort();
        names.dedup();
    }
    let options: Vec<ComboboxOption> = names.iter().map(|name| ComboboxOption::new(name, name)).collect();
    Combobox::new("font", &term.page.fonts, &options, |term: &mut Term| &mut term.page.fonts)
        .label("Font")
        .current(Some(current))
        .search_placeholder("Search fonts")
        .width(220.0)
        .on_choose(|term: &mut Term, name, _| term.change_look(|look| look.font = name.to_string()))
        .build(k, layer)
}

fn font_size(k: &Kit, size: f32) -> El {
    let button = |icon, key: &str, help: &str, change: f32, is_last: bool| {
        IconButton::new(icon)
            .help(help)
            .disabled(is_last)
            .on_press(move |term: &mut Term, _: &mut Tx| term.resize_font(change))
            .build(k)
            .key(key)
    };
    row()
        .gap(8.0)
        .items_center()
        .child(button(&icons::MINUS, "smaller", "Smaller", -1.0, size <= *FONT_SIZES.start()))
        .child(row().w(40.0).justify_center().child(text(format!("{size} pt")).font(k.ty.ui).color(k.c.text_base)))
        .child(button(&icons::PLUS, "larger", "Larger", 1.0, size >= *FONT_SIZES.end()))
}

// Overlay

fn overlay(term: &Term, k: &Kit) -> Vec<El> {
    let preferences = &term.preferences;
    let end = |word: &str| text(word).font(k.ty.small).color(k.c.text_muted).a11y_hidden();
    let opacity = Slider::new("opacity", preferences.opacity)
        .range(0.0..=1.0)
        .label("Opacity")
        .hide_label()
        .value_text(format!("{:.0}%", preferences.opacity * 100.0))
        .width(200.0)
        .on_change(|term: &mut Term, opacity, is_done| {
            term.preferences.opacity = opacity;
            if is_done {
                term.preferences.save();
            }
        })
        .build(k);
    let opacity = row().gap(8.0).items_center().child(end("Clear")).child(opacity).child(end("Solid"));
    let blur = switch(k, "blur", "Blur behind the overlay", preferences.blurs, |term| {
        term.preferences.blurs = !term.preferences.blurs;
        term.preferences.save();
    });
    let about_blur = "Keeps text readable over a busy window. Turn it off if a game slows down.";
    let edges = Edge::ALL.map(Edge::name);
    let edge = SegmentedControl::new(&edges, Edge::ALL.iter().position(|edge| *edge == preferences.overlay_edge))
        .key("edge")
        .label("Open from")
        .fit()
        .on_pick(|term: &mut Term, index, _| {
            term.preferences.overlay_edge = Edge::ALL[index];
            term.preferences.save();
            term.reopen_overlay();
        })
        .build(k);
    let mut rows = vec![
        line(k, "Opacity", "", opacity),
        line(k, "Blur behind the overlay", about_blur, blur),
        line(k, "Open from", "", edge),
    ];
    if cfg!(target_os = "macos") {
        rows.extend(make_room(term, k));
    }
    vec![section(k, "", rows)]
}

fn make_room(term: &Term, k: &Kit) -> Vec<El> {
    let Preferences { makes_room, room_gap, .. } = term.preferences;
    let toggle = switch(k, "make-room", "Make room", makes_room, |term| {
        term.preferences.makes_room ^= true;
        term.preferences.save();
        if term.preferences.makes_room && !system::can_move_windows() {
            system::ask_to_move_windows();
        }
        term.reopen_overlay();
    });
    let about = "Shrinks the window you are using while the overlay is open, then puts it back.";
    let mut rows = vec![line(k, "Make room", about, toggle)];
    if !makes_room {
        return rows;
    }
    let gap = Slider::new("gap", room_gap)
        .range(0.0..=32.0)
        .label("Gap between windows")
        .hide_label()
        .value_text(format!("{room_gap:.0} pt"))
        .width(200.0)
        .on_change(|term: &mut Term, gap: f32, is_done| {
            if gap.round() != term.preferences.room_gap {
                term.preferences.room_gap = gap.round();
                term.gap_changed();
            }
            if is_done {
                term.preferences.save();
            }
        })
        .build(k);
    let size = text(format!("{room_gap:.0} pt")).font(k.ty.small).color(k.c.text_muted).a11y_hidden();
    let gap = row().gap(8.0).items_center().child(gap).child(row().w(36.0).justify_end().child(size));
    rows.push(line(k, "Gap between windows", "", gap));
    if !term.page.can_move_windows {
        let open = Button::new("Open System Settings")
            .on_press(|_: &mut Term, tx: &mut Tx| system::open_window_permission(tx));
        rows.push(line(k, "Make room needs permission", "Allow Term under Accessibility.", open.build(k)));
    }
    rows
}

// Layouts

fn saved_layouts(term: &Term, k: &Kit) -> Vec<El> {
    let how = "Set up a tab the way you want it, then pick Save Tab as Layout in the Shell menu. \
               Saving with the same name again replaces a layout.";
    let mut rows = vec![text(how).font(k.ty.small).color(k.c.text_muted).w_full().wrap().py(12.0)];
    for (index, layout) in term.preferences.layouts.iter().enumerate() {
        let keys = text(layouts::shortcut(index).unwrap_or_default()).font(k.ty.ui).color(k.c.text_muted);
        let remove = IconButton::new(&icons::CLOSE)
            .help(format!("Remove {}", layout.name))
            .on_press(move |term: &mut Term, _: &mut Tx| term.remove_layout(index))
            .build(k)
            .key(format!("remove-layout-{index}"));
        let control = row().gap(10.0).items_center().child(keys).child(remove);
        rows.push(line(k, &layout.name, &term.layout_places(&layout.tab), control));
    }
    vec![section(k, "", rows)]
}

// Templates

fn command_templates(term: &Term, k: &Kit) -> Vec<El> {
    let how = "Type the short name in a terminal and press Tab. Write {{name}} where the command changes, or \
               {{name=value}} to start with a value.";
    let how = text(how).font(k.ty.small).color(k.c.text_muted).w_full().wrap().py(12.0);
    let add = Button::new("Add Template").on_press(|term: &mut Term, tx: &mut Tx| term.make_template("", tx));
    let mut rows = vec![row().w_full().gap(16.0).items_center().child(how.grow(1.0).min_w(0.0)).child(add.build(k).key("add-template"))];
    let templates = &term.preferences.templates;
    for (index, (name, command)) in term.page.templates.iter().enumerate() {
        let input = |edit: &TextEdit, label: &str, hint: &str, slot: fn(&mut (TextEdit, TextEdit)) -> &mut TextEdit| {
            TextInput::new(edit)
                .label(label)
                .placeholder(hint)
                .text_style(pane::fixed_font(&term.preferences.look, 12.0))
                .width(None)
                .on_edit(edit_access(move |term: &mut Term| slot(&mut term.page.templates[index])))
                .on_change(|term: &mut Term, _: &mut Tx| term.save_templates())
                .build(k)
        };
        let remove = IconButton::new(&icons::CLOSE)
            .help("Remove")
            .on_press(move |term: &mut Term, _: &mut Tx| term.remove_template(index))
            .build(k)
            .key(format!("remove-template-{index}"));
        let name = input(name, "Short name", "gco", |template| &mut template.0);
        let command = input(command, "Command", "git checkout {{branch=main}}", |template| &mut template.1);
        let fields = row()
            .w_full()
            .gap(8.0)
            .items_center()
            .child(el().key(format!("template-name-{index}")).w(90.0).shrink_by(0.0).child(name))
            .child(el().key(format!("template-command-{index}")).grow(1.0).min_w(0.0).child(command))
            .child(remove.shrink_by(0.0));
        let problem = templates.get(index).and_then(|template| template.problem(&templates[..index]));
        let problem = problem.map(|problem| {
            text(problem).key(format!("template-problem-{index}")).font(k.ty.small).color(k.c.text_muted)
        });
        rows.push(col().w_full().py(10.0).gap(6.0).child(fields).children(problem));
    }
    vec![section(k, "", rows)]
}

impl Term {
    /// Shows a new template in the settings, with the keyboard in its short name.
    pub fn make_template(&mut self, command: &str, tx: &mut Tx) {
        self.show_settings(tx);
        self.page.tab = TEMPLATES;
        self.page.templates.push((TextEdit::new(""), TextEdit::new(command)));
        self.save_templates();
        let place = format!("template-name-{}", self.page.templates.len() - 1);
        tx.in_window(KEY, move |tx| {
            tx.scroll_into_view(place.clone());
            tx.focus_in(place, "input", false);
        });
    }

    fn save_templates(&mut self) {
        let templates = self.page.templates.iter();
        let templates = templates.map(|(name, command)| Template {
            name: name.text.trim().to_string(),
            command: command.text.clone(),
        });
        self.preferences.templates = templates.collect();
        self.preferences.save();
    }

    fn remove_template(&mut self, index: usize) {
        let template = &self.preferences.templates[index];
        let question = format!("Remove the template \"{}\"?", template.name);
        let is_empty = *template == Template::default();
        if is_empty || system::confirm(&question, &template.command, "Remove") {
            self.page.templates.remove(index);
            self.save_templates();
        }
    }
}

// General

fn new_terminals(term: &Term, k: &Kit) -> Vec<El> {
    let Preferences { shell, start_folder, .. } = &term.preferences;
    let shell_name = shell.as_deref().map_or_else(|| "Default".to_string(), shells::name);
    let pick_shell = Button::new(shell_name).on_press(Term::show_shells).build(k).key("shell");
    let folder_name = start_folder.as_deref().map_or_else(|| "Home".to_string(), session::folder_name);
    let pick_folder = Button::new(folder_name).on_press(Term::show_start_folders).build(k).key("start-folder");
    let about_folder = match start_folder {
        Some(folder) => folder,
        None if cfg!(windows) => "Where every new terminal starts.",
        None => "Where a new window starts. A new tab or split starts in the folder you are in.",
    };
    let mut rows = vec![line(k, "Shell", shell.as_deref().unwrap_or_default(), pick_shell)];
    if shell.as_ref().is_some_and(|shell| !shells::can_start(shell)) {
        rows.push(problem(k, "shell-gone", "This shell is gone. New terminals use the default one.".to_string()));
    }
    rows.push(line(k, "Start folder", about_folder, pick_folder));
    if start_folder.as_ref().is_some_and(|folder| !Path::new(folder).is_dir()) {
        rows.push(problem(k, "folder-gone", "This folder is gone. New terminals start at home.".to_string()));
    }
    if let Some(error) = &term.page.start_error {
        rows.push(problem(k, "start-error", error.clone()));
    }
    rows
}

impl Term {
    fn show_shells(&mut self, tx: &mut Tx) {
        let current = self.preferences.shell.clone();
        let mut shells = shells::installed();
        if let Some(current) = &current
            && !shells.iter().any(|(_, path)| path == current)
        {
            shells.push((current.clone(), current.clone()));
        }
        let menu = PopupMenu::new().item(PopupItem::new("default", "Default").checked(current.is_none()));
        let menu = shells.iter().enumerate().fold(menu, |menu, (index, (name, path))| {
            menu.item(PopupItem::new(index.to_string(), name.as_str()).checked(current.as_ref() == Some(path)))
        });
        let menu = menu.separator().item(PopupItem::new("choose", "Choose a program\u{2026}"));
        tx.popup_menu(menu, "shell", move |term: &mut Term, picked, tx| match picked {
            None => {}
            Some("default") => term.set_shell(None),
            Some("choose") => {
                let options = FileDialogOptions { title: "Choose a shell".into(), ..FileDialogOptions::default() };
                let options = if cfg!(windows) { options.filter("Programs", &["exe"]) } else { options };
                tx.open_file(options, |term: &mut Term, answer, _| match answer {
                    Ok(Some(path)) => term.set_shell(Some(path.to_string_lossy().into_owned())),
                    Ok(None) => {}
                    Err(error) => term.page.start_error = Some(format!("The shell was not changed: {error}")),
                });
            }
            Some(index) => term.set_shell(Some(shells[index.parse::<usize>().unwrap()].1.clone())),
        });
    }

    fn set_shell(&mut self, shell: Option<String>) {
        if let Some(path) = shell.as_ref().filter(|path| !shells::can_start(path)) {
            self.page.start_error = Some(format!("The shell was not changed: {path} is not a program."));
            return;
        }
        self.page.start_error = None;
        self.preferences.shell = shell;
        self.preferences.save();
    }

    fn show_start_folders(&mut self, tx: &mut Tx) {
        let current = self.preferences.start_folder.clone();
        let mut menu = PopupMenu::new().item(PopupItem::new("home", "Home").checked(current.is_none()));
        if let Some(current) = &current {
            menu = menu.item(PopupItem::new("current", current.as_str()).checked(true));
        }
        let menu = menu.separator().item(PopupItem::new("choose", "Choose a folder\u{2026}"));
        tx.popup_menu(menu, "start-folder", move |term: &mut Term, picked, tx| match picked {
            Some("home") => term.set_start_folder(None),
            Some("choose") => {
                let directory = current.map(PathBuf::from);
                let options =
                    FileDialogOptions { title: "Choose a start folder".into(), directory, ..FileDialogOptions::default() };
                tx.open_folder(options, |term: &mut Term, answer, _| match answer {
                    Ok(Some(path)) => term.set_start_folder(Some(path.to_string_lossy().into_owned())),
                    Ok(None) => {}
                    Err(error) => term.page.start_error = Some(format!("The start folder was not changed: {error}")),
                });
            }
            _ => {}
        });
    }

    fn set_start_folder(&mut self, folder: Option<String>) {
        self.page.start_error = None;
        self.preferences.start_folder = folder;
        self.preferences.save();
    }
}

fn general(term: &Term, k: &Kit) -> Vec<El> {
    let Preferences { alerts_when_needed, alerts_when_done, alerts_for_messages, alerts_for_commands, .. } =
        term.preferences;
    let needed = switch(k, "alerts-needed", "Alert when one needs you", alerts_when_needed, |term| {
        term.preferences.alerts_when_needed ^= true;
        term.preferences.save();
    });
    let done = switch(k, "alerts-done", "Alert when one finishes", alerts_when_done, |term| {
        term.preferences.alerts_when_done ^= true;
        term.preferences.save();
    });
    let messages = switch(k, "alerts-messages", "Show messages from other programs", alerts_for_messages, |term| {
        term.preferences.alerts_for_messages ^= true;
        term.preferences.save();
    });
    let about = "Works with Claude Code, Codex, OpenCode, Pi and any other tool that reports its status. \
                 You get no alert for a terminal you are looking at.";
    let about_messages = "For tools that send notifications instead, such as Gemini CLI. Turn them on in the tool first.";
    let mut alerts = vec![
        line(k, "Alert when one needs you", about, needed),
        line(k, "Alert when one finishes", "", done),
        line(k, "Show messages from other programs", about_messages, messages),
    ];
    let name = "Alert when a long command finishes";
    let commands = switch(k, "alerts-commands", name, alerts_for_commands, Term::toggle_command_alerts);
    let about = "For commands that ran longer than 30 seconds in a terminal you are not looking at. In zsh and bash \
                 this needs a few lines in your setup. Term shows them to you and asks first. Applies to new terminals.";
    let mut commands = vec![line(k, name, about, commands)];
    if let Some(error) = &term.page.reports_error {
        commands.push(problem(k, "reports-error", error.clone()));
    }
    if term.page.alerts_blocked && term.preferences.has_alerts() {
        let open = Button::new("Open System Settings").on_press(|_: &mut Term, _: &mut Tx| system::open_alert_settings());
        alerts.push(line(k, "Your system is blocking these", "Allow Term under Notifications.", open.build(k)));
    }
    if cfg!(target_os = "macos") {
        let name = "Continue after a restart";
        let toggle = switch(k, "continue", name, term.preferences.continues_programs, |term| {
            term.preferences.continues_programs ^= true;
            term.preferences.save();
        });
        let about = "Opens the session again in a tool that tells how, such as Pi. Applies to new terminals.";
        alerts.push(line(k, name, about, toggle));
    }
    let login = switch(k, "login", "Start at login", starts_at_login(term.page.login), Term::toggle_login);
    let about = "Term starts in the background, so the overlay shortcut works right away.";
    let mut rows = vec![line(k, "Start at login", about, login)];
    if term.page.login == LoginItemStatus::RequiresApproval {
        let open = Button::new("Open System Settings").on_press(|_: &mut Term, tx: &mut Tx| system::open_login_items(tx));
        rows.push(line(k, "macOS is blocking this. Allow Term under Login Items.", "", open.build(k)));
    }
    if let Some(error) = &term.page.login_error {
        rows.push(problem(k, "login-error", format!("Start at login was not changed: {error}")));
    }
    let updates = switch(k, "updates", "Look for updates", term.preferences.checks_for_updates, |term| {
        term.preferences.checks_for_updates ^= true;
        term.preferences.save();
    });
    let about = "When Term starts and once a day. Term asks before it installs one.";
    rows.push(line(k, "Look for updates", about, updates));
    let mut sections = vec![
        section(k, "New terminals", new_terminals(term, k)),
        section(k, "AI tools", alerts),
        section(k, "Commands", commands),
    ];
    let editors = Editor::installed();
    let names: Vec<&str> = editors.iter().map(|editor| editor.name()).collect();
    let current = editors.iter().position(|editor| *editor == term.preferences.editor);
    let picker = SegmentedControl::new(&names, current)
        .key("editor")
        .label("Open files in")
        .fit()
        .on_pick(move |term: &mut Term, index, _| {
            term.preferences.editor = editors[index];
            term.preferences.save();
        })
        .build(k);
    let about = if cfg!(target_os = "macos") {
        "Cmd+click a file name in a terminal. Folders open in Finder."
    } else {
        "Ctrl+click a file name in a terminal. Folders open in Explorer."
    };
    sections.push(section(k, "Files", vec![line(k, "Open files in", about, picker)]));
    sections.push(section(k, "", rows));
    sections
}

#[cfg(test)]
impl Term {
    pub fn picking(&self) -> Option<Part> {
        self.page.picking
    }
}
