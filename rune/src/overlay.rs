use rune::{
    Align, App, AppHandle, AppSpec, Cx, DisplayTarget, El, KeyEvent, OverlayPlacement, ScreenEdge, SystemMaterial, Tx,
    el,
};

use crate::pane::{self, HasPane, PADDING, Pane};
use crate::theme::Look;

pub const SIZE: (f32, f32) = (650.0, 240.0);
/// How solid the background is.
const OPACITY: f32 = 0.8;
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
        let has_news = self.pane.take_news(tx);
        // Hidden, the change stays marked, so a busy shell does not wake the app again.
        self.is_open && (self.pane.update() || has_news)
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
        let panel = pane::mouse_input::<Overlay>(el().w_full().h_full()).px(PADDING.0).py(PADDING.1);
        let background = el()
            .absolute(0.0, -CORNER)
            .size(SIZE.0, SIZE.1 + CORNER)
            .radius(CORNER)
            .fill(self.pane.background().alpha(OPACITY))
            .system_material(SystemMaterial::Popover);
        el().w_full().h_full().child(background).child(panel.child(self.pane.view()))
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
    let look = Look::default();
    let style = pane::style(&look, &look.colors());
    app.init(move || {
        let pane = Pane::new(window.clone(), style, SIZE);
        Overlay { pane, window, is_open: false, is_focused: false }
    })
        .global_shortcut(SHORTCUT, Overlay::toggle)
        .on_focus(|overlay, is_focused, _| {
            overlay.is_focused = is_focused;
            overlay.pane.set_focus(is_focused);
        })
        .on_key_up_capture(|overlay, event, tx| {
            overlay.pane.key_up(event, tx);
            false
        })
        .on_ime(|overlay, event, _| overlay.pane.ime(event))
        .on_modifiers(|overlay, held, _| overlay.pane.find_link(held))
        .on_input_source_change(|overlay, source, _| overlay.pane.option_is_alt = pane::option_is_alt(&source))
}
