use rune::{
    Align, App, AppHandle, AppSpec, Cx, DisplayTarget, El, KeyEvent, OverlayPlacement, ScreenEdge, SystemMaterial, Tx,
    el,
};

use crate::pane::{self, HasPane, PADDING, Pane};
use crate::theme;

pub const SIZE: (f32, f32) = (650.0, 240.0);
const CORNER: f32 = 14.0;
const SHORTCUT: &str = "ctrl+`";

pub struct Overlay {
    window: AppHandle<Overlay>,
    pub pane: Pane,
    is_open: bool,
    is_focused: bool,
}

impl HasPane for Overlay {
    fn pane(&mut self) -> &mut Pane {
        &mut self.pane
    }
}

impl Overlay {
    /// Opens the overlay, focuses it when another app has the keyboard, or hides it.
    fn toggle(&mut self, tx: &mut Tx) {
        if self.is_open && self.is_focused {
            self.hide(tx);
            return;
        }
        self.is_open = true;
        self.pane.start();
        self.pane.update();
        self.window.place(
            DisplayTarget::UnderPointer,
            OverlayPlacement::Edge { edge: ScreenEdge::Top, margin: 0.0, align: Align::Center, inset: 0.0 },
        );
        match tx.activation_token() {
            Some(token) => self.window.activate(token),
            None => self.window.open(),
        }
    }

    fn hide(&mut self, tx: &mut Tx) {
        self.is_open = false;
        tx.close_window();
    }

    fn poll(&mut self, _seconds: f64, tx: &mut Tx) -> bool {
        if self.pane.has_ended() {
            self.pane.shell = None;
            self.hide(tx);
            return true;
        }
        // Hidden, the change stays marked, so a busy shell does not wake the app again.
        self.is_open && self.pane.update()
    }

    fn key(&mut self, event: &KeyEvent, tx: &mut Tx) -> bool {
        if event.is_command('q') && cfg!(target_os = "macos") {
            tx.quit();
            return true;
        }
        pane::key(self, event, tx)
    }

    fn view(&self, _: &mut Cx<Overlay>) -> El {
        // Taller than the window, so its rounded top corners are cut off at the edge of the screen.
        let panel = el()
            .absolute(0.0, -CORNER)
            .size(SIZE.0, SIZE.1 + CORNER)
            .px(PADDING.0)
            .pt(PADDING.1 + CORNER)
            .radius(CORNER)
            .fill(theme::background().alpha(theme::OPACITY))
            .system_material(SystemMaterial::Popover)
            .on_wheel(pane::wheel::<Overlay>);
        el().w_full().h_full().child(match self.pane.view() {
            Some(screen) => panel.child(screen),
            None => panel,
        })
    }
}

pub fn app() -> App<Overlay> {
    let app = App::new(AppSpec::<Overlay> {
        poll: Some(Overlay::poll),
        on_key: Some(Overlay::key),
        #[cfg(debug_assertions)]
        scenes: &[("sample", |overlay| crate::sample(&mut overlay.pane))],
        ..AppSpec::new("Term Rune", SIZE, || unreachable!(), Overlay::view)
    })
    .windowless();
    let window = app.handle();
    app.init(move || Overlay { pane: Pane::new(window.clone(), SIZE), window, is_open: false, is_focused: false })
        .global_shortcut(SHORTCUT, Overlay::toggle)
        .on_focus(|overlay, is_focused, _| overlay.is_focused = is_focused)
}
