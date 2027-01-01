//! The row of tabs at the top of a window, beside the window's buttons.

use rune::{Color, Cx, El, Spring, TextStyle, Tx, el, icon, row, text};

use crate::app::Term;
use crate::commands::Command;
use crate::drag::{self, Dragged, Spot};
use crate::icons;
use crate::release::Release;
use crate::shell::ProgramStatus;
use crate::tabs::{Tab, tab_widths};
use crate::window::{TITLE_BAR, Window};

const GAP: f32 = 2.0;
const ADD_BUTTON: f32 = 28.0;
const LEADING: f32 = 22.0;
const TRAILING: f32 = 10.0;
const WIDEST: f32 = 220.0;
/// Leaves room beside the close button to click a tab with a short name.
const NARROWEST: f32 = 56.0;
/// Above and below the box of the selected tab.
const INSET: f32 = 4.0;

fn name_font() -> TextStyle {
    TextStyle::new(12.0, 400.0)
}

fn detail_font() -> TextStyle {
    TextStyle::new(11.0, 400.0)
}

fn status_font() -> TextStyle {
    TextStyle::new(11.0, 500.0)
}

/// What a tab says.
struct Label {
    name: String,
    /// A status or a detail after the name.
    extra: Option<(String, TextStyle, Color)>,
    dot: Color,
    help: String,
    spoken: String,
    /// The color of the name, for a session on another machine.
    machine: Option<Color>,
}

impl Term {
    /// The status that most needs the user, from any terminal in the tab.
    fn urgent_status(&self, tab: &Tab) -> Option<&ProgramStatus> {
        let panes = tab.panes().into_iter();
        panes.filter_map(|pane| self.panes[&pane].session.status.as_ref()).max_by_key(|status| status.state)
    }

    fn label(&self, window: &Window, tab: &Tab) -> Label {
        let session = &self.panes[&tab.focused].session;
        // A split that is not focused can be the one that needs the user.
        let news = self.urgent_status(tab).filter(|status| status.is_news());
        // Two tabs in one folder are told apart by what they run.
        let same = |other: &&Tab| self.panes[&other.focused].session.name == session.name;
        let is_repeated = window.tabs.iter().filter(same).count() > 1;
        let extra = match news {
            Some(news) => Some((news.label().to_string(), status_font(), news.color(&self.colors))),
            None if is_repeated && !session.detail.is_empty() => {
                Some((session.detail.clone(), detail_font(), self.colors.secondary_text))
            }
            None => None,
        };
        let message = news.and_then(|news| news.message.clone());
        Label {
            name: session.name.clone(),
            extra,
            dot: news.map_or(session.color(&self.colors), |news| news.color(&self.colors)),
            help: message.unwrap_or_else(|| session.location.clone()),
            spoken: session.spoken_name(),
            machine: session.target.as_ref().map(|_| self.colors.machine(session.machine_color)),
        }
    }
}

impl Label {
    /// The width that shows everything, within reason.
    fn natural_width(&self) -> f32 {
        let extra = self.extra.as_ref().map_or(0.0, |(text, font, _)| rune::text::advance(text, *font) + 7.0);
        (rune::text::advance(&self.name, name_font()) + extra + LEADING + TRAILING + 1.0).ceil().clamp(NARROWEST, WIDEST)
    }
}

/// The width of each tab in a window.
fn widths(term: &Term, window: &Window) -> Vec<f32> {
    let natural: Vec<f32> = window.tabs.iter().map(|tab| term.label(window, tab).natural_width()).collect();
    tab_widths(&natural, window.bar_width - ADD_BUTTON - GAP * natural.len() as f32)
}

/// The tab that a point in the row is in front of.
fn insertion_index(term: &Term, key: &str, x: f32) -> Option<usize> {
    let mut left = 0.0;
    let middles = widths(term, term.window(key)?).into_iter().map(|width| {
        let middle = left + width / 2.0;
        left += width + GAP;
        middle
    });
    Some(middles.filter(|middle| *middle < x).count())
}

pub fn view(term: &Term, window: &Window, cx: &mut Cx<Term>) -> El {
    let insets = cx.chrome_insets();
    let leading = if insets.leading > 0.0 { insets.leading + 8.0 } else { 8.0 };
    row()
        .key("title-bar")
        .w_full()
        .h(TITLE_BAR)
        .shrink_by(0.0)
        .pl(leading)
        .pr(insets.trailing.max(8.0))
        .items_center()
        .window_drag()
        .child(top_button(term, window, "toggle-sidebar", "Show or Hide Sidebar", Command::Sidebar, icon(&icons::SIDEBAR, 16.0)))
        .child(el().w(4.0).shrink_by(0.0))
        // The sidebar lists the same sessions as the tabs, so only one of them shows.
        .child(if window.has_sidebar { el().grow(1.0) } else { tabs(term, window, cx.accent()) })
        .child(el().w(8.0).shrink_by(0.0))
        .children(term.updates.found.as_ref().map(|release| update_button(term, release, cx.accent())))
        .child(
            top_button(term, window, "open-jump", "Jump to a Session or Machine", Command::Jump, icon(&icons::SEARCH, 13.0))
                .child(text(if cfg!(target_os = "macos") { "\u{2318}K" } else { "Ctrl+Shift+K" })
                    .font(detail_font())
                    .color(term.colors.secondary_text)),
        )
}

fn update_button(term: &Term, release: &Release, accent: Color) -> El {
    let help = format!("Update to Term {}", release.version);
    let button = row().key("update").h(TITLE_BAR - 2.0 * INSET).px(8.0).center().shrink_by(0.0).radius(6.0).no_window_drag();
    let name = |name: &str| text(name).font(name_font());
    if term.updates.is_installing {
        return button.child(name("Updating\u{2026}").color(term.colors.secondary_text));
    }
    button
        .hover_fill(term.colors.panel)
        .label(&help)
        .help(&help)
        .on_press(Term::offer_update)
        .child(name("Update").color(accent))
}

fn top_button(term: &Term, window: &Window, key: &str, label: &str, command: Command, symbol: El) -> El {
    let window = window.key.clone();
    row()
        .key(key)
        .h(TITLE_BAR - 2.0 * INSET)
        .min_w(32.0)
        .px(6.0)
        .gap(4.0)
        .center()
        .shrink_by(0.0)
        .radius(6.0)
        .hover_fill(term.colors.panel)
        .no_window_drag()
        .label(label)
        .help(label)
        .on_press(move |term: &mut Term, tx: &mut Tx| term.run(command, &window, tx))
        .child(symbol.color(term.colors.secondary_text))
}

fn tabs(term: &Term, window: &Window, accent: Color) -> El {
    let key = window.key.clone();
    let widths = widths(term, window);
    let mut bar = row().key("tabs").h_full().grow(1.0).min_w(0.0).gap(GAP).items_center().on_layout(
        move |term: &mut Term, [_, _, width, _]| {
            if let Some(window) = term.window_mut(&key) {
                window.bar_width = width;
            }
        },
    );
    for (tab, width) in window.tabs.iter().zip(&widths) {
        bar = bar.child(tab_view(term, window, tab, *width));
    }
    let new_tab = window.key.clone();
    bar = bar.child(
        el().key("new-tab")
            .size(ADD_BUTTON, TITLE_BAR - 2.0 * INSET)
            .shrink_by(0.0)
            .center()
            .radius(6.0)
            .hover_fill(term.colors.panel)
            .no_window_drag()
            .label("New Tab")
            .help("New Tab")
            .on_press(move |term: &mut Term, tx: &mut Tx| term.run(Command::NewTab, &new_tab, tx))
            .child(icon(&icons::PLUS, 13.0).color(term.colors.secondary_text)),
    );
    if let Some(Spot::Bar(index)) = window.drop {
        let x: f32 = widths[..index].iter().map(|width| width + GAP).sum();
        let line = el().key("insertion").absolute((x - 2.0).max(0.0), INSET).size(2.0, TITLE_BAR - 2.0 * INSET);
        bar = bar.child(line.fill(accent).a11y_hidden());
    }
    let key = window.key.clone();
    drag::target(bar, &window.key, move |term, x, _| insertion_index(term, &key, x).map(Spot::Bar))
}

fn tab_view(term: &Term, window: &Window, tab: &Tab, width: f32) -> El {
    let Label { name, extra, dot, help, spoken, machine } = term.label(window, tab);
    let colors = &term.colors;
    let is_selected = tab.id == window.selected;
    let id = tab.id;
    let name_color = machine.unwrap_or(if is_selected { colors.text } else { colors.secondary_text });
    let height = TITLE_BAR - 2.0 * INSET;
    let mut words = row().key("words").w_full().h_full().pl(LEADING).pr(TRAILING).gap(7.0).items_center();
    words = words.child(text(name).font(name_font()).color(name_color).truncate_middle().min_w(0.0).shrink());
    if let Some((extra, font, color)) = extra {
        words = words.child(text(extra).font(font).color(color).shrink_by(0.0));
    }
    let mut view = el()
        .key(format!("tab-{id}"))
        .animated_width(width, Spring::new(0.18, 0.0))
        .h(height)
        .shrink_by(0.0)
        .radius(6.0)
        .hover_group()
        .no_window_drag()
        .role("tab")
        .label(spoken)
        .a11y_selected(is_selected)
        .on_press(move |term: &mut Term, _: &mut Tx| term.select(id))
        .child(words.a11y_hidden())
        // The close button takes the dot's place under the pointer, so the tab keeps its width.
        .child(el().absolute(10.0, (height - 6.0) / 2.0).size(6.0, 6.0).radius(3.0).fill(dot).group_opacity(1.0, 0.0))
        .child(
            el().key("close")
                .absolute(5.0, (height - 16.0) / 2.0)
                .size(16.0, 16.0)
                .center()
                .radius(4.0)
                .group_opacity(0.0, 1.0)
                .hover_fill(colors.button)
                .label("Close Tab")
                .on_press(move |term: &mut Term, tx: &mut Tx| term.confirm_closing_tab(id, tx))
                .child(icon(&icons::CLOSE, 9.0).color(colors.text)),
        );
    view = if is_selected { view.fill(colors.raised) } else { view.hover_fill(colors.panel) };
    if !help.is_empty() {
        view = view.help(help);
    }
    drag::source(view, Dragged { tab: id, pane: None })
}
