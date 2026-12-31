use rune::{App, AppSpec, Cx, El, Tx, el};

use crate::pane::{self, HasPane, PADDING, Pane};
use crate::theme;

pub const SIZE: (f32, f32) = (800.0, 500.0);
const TITLE_BAR: f32 = 28.0;

pub struct Window {
    pub pane: Pane,
}

impl HasPane for Window {
    fn pane(&mut self) -> &mut Pane {
        &mut self.pane
    }
}

impl Window {
    fn poll(&mut self, _seconds: f64, tx: &mut Tx) -> bool {
        if self.pane.has_ended() {
            self.pane.shell = None;
            tx.close_window();
            return true;
        }
        self.pane.update()
    }

    fn view(&self, cx: &mut Cx<Window>) -> El {
        // macOS draws the window buttons over the view. The inset is their width, and 0 in full screen.
        let title_bar = if cx.titlebar_inset() > 0.0 { TITLE_BAR } else { 0.0 };
        let panel = el()
            .w_full()
            .h_full()
            .px(PADDING.0)
            .py(PADDING.1)
            .on_wheel(pane::wheel::<Window>)
            .on_layout(|window: &mut Window, [_, _, width, height]| {
                window.pane.resize((width, height));
                window.pane.start();
            });
        el().w_full().h_full().pt(title_bar).fill(theme::background()).child(match self.pane.view() {
            Some(screen) => panel.child(screen),
            None => panel,
        })
    }
}

pub fn app() -> App<Window> {
    let app = App::new(AppSpec::<Window> {
        poll: Some(Window::poll),
        on_key: Some(pane::key::<Window>),
        #[cfg(debug_assertions)]
        scenes: &[("sample", |window| crate::sample(&mut window.pane))],
        ..AppSpec::new("Term Rune", SIZE, || unreachable!(), Window::view)
    })
    .keep_running();
    let window = app.handle();
    app.init(move || Window { pane: Pane::new(window, SIZE) })
        .on_close(|window, _| window.pane.shell = None)
        // Reopened from the Dock at the same size, the window gets no new layout to start its shell.
        .on_focus(|window, is_focused, _| {
            if is_focused {
                window.pane.start();
            }
        })
}
