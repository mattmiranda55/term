//! Placing the overlay, and moving other apps' windows beside it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use crate::layout::{Edge, Layout, Screen};
use crate::make_room::{Desktop, MakeRoom, OtherWindow, Reading, SavedChange, Step};
use crate::tabs::Rect;

const SCREEN: Screen = Screen {
    frame: Rect { x: 0.0, y: 0.0, width: 1440.0, height: 900.0 },
    usable: Rect { x: 0.0, y: 30.0, width: 1440.0, height: 800.0 },
    notch: 180.0,
};
const OVERLAY: (f32, f32) = (650.0, 240.0);

fn rect(x: f32, y: f32, width: f32, height: f32) -> Rect {
    Rect::new(x, y, width, height)
}

fn layout(edge: Edge, anchor: Option<Rect>) -> Layout {
    Layout { edge, gap: 8.0, screen: SCREEN, anchor }
}

#[test]
fn the_overlay_opens_from_every_edge() {
    let place = |edge| layout(edge, None).overlay(OVERLAY);
    assert_eq!(place(Edge::Top), rect(395.0, 30.0, 650.0, 240.0));
    assert_eq!(place(Edge::Bottom), rect(395.0, 590.0, 650.0, 240.0));
    assert_eq!(place(Edge::Left), rect(0.0, 30.0, 650.0, 800.0));
    assert_eq!(place(Edge::Right), rect(790.0, 30.0, 650.0, 800.0));
    assert_eq!(layout(Edge::Left, None).overlay((2000.0, 10.0)).width, 864.0);
    assert_eq!(layout(Edge::Top, None).overlay((2000.0, 2000.0)), SCREEN.usable);
}

#[test]
fn the_overlay_grows_out_of_the_notch() {
    let hidden = |edge| {
        let layout = layout(edge, None);
        layout.hidden_part(layout.overlay(OVERLAY))
    };
    assert_eq!(hidden(Edge::Top), rect(235.0, 0.0, 180.0, 0.0));
    assert_eq!(hidden(Edge::Bottom), rect(0.0, 240.0, 650.0, 0.0));
    assert_eq!(hidden(Edge::Right), rect(650.0, 0.0, 0.0, 800.0));
    let aside = layout(Edge::Top, Some(rect(0.0, 30.0, 500.0, 700.0)));
    assert_eq!(aside.hidden_part(aside.overlay(OVERLAY)).x, 320.0, "beside the notch, it grows from the nearest corner");
}

#[test]
fn windows_shrink_or_slide_out_of_the_way() {
    let window = rect(100.0, 30.0, 1000.0, 800.0);
    let place = |edge, window| {
        let layout = layout(edge, Some(window));
        layout.window(window, layout.overlay(OVERLAY))
    };
    assert_eq!(layout(Edge::Top, Some(window)).overlay(OVERLAY), rect(100.0, 30.0, 1000.0, 240.0));
    assert_eq!(place(Edge::Top, window), rect(100.0, 278.0, 1000.0, 552.0));
    assert_eq!(place(Edge::Bottom, window), rect(100.0, 30.0, 1000.0, 552.0));
    assert_eq!(place(Edge::Left, window), rect(658.0, 30.0, 442.0, 800.0));
    assert_eq!(place(Edge::Right, window), rect(100.0, 30.0, 682.0, 800.0));
    let short = rect(100.0, 30.0, 1000.0, 300.0);
    assert_eq!(place(Edge::Top, short), rect(100.0, 278.0, 1000.0, 300.0), "too little would be left, so it slides");
    assert_eq!(place(Edge::Bottom, rect(100.0, 530.0, 1000.0, 300.0)), rect(100.0, 282.0, 1000.0, 300.0));
    let clear = rect(100.0, 500.0, 1000.0, 300.0);
    assert_eq!(place(Edge::Top, clear), clear);
}

#[test]
fn a_window_on_a_missing_screen_comes_back() {
    let screens = [SCREEN.usable];
    let here = rect(-500.0, 100.0, 700.0, 500.0);
    assert_eq!(here.reachable(&screens), here);
    assert_eq!(rect(3000.0, 100.0, 700.0, 500.0).reachable(&screens), rect(370.0, 180.0, 700.0, 500.0));
}

#[derive(Clone)]
struct FakeWindow {
    process: i32,
    reading: Rc<Cell<Reading>>,
    smallest: Rc<Cell<f32>>,
}

impl PartialEq for FakeWindow {
    fn eq(&self, other: &FakeWindow) -> bool {
        Rc::ptr_eq(&self.reading, &other.reading)
    }
}

impl OtherWindow for FakeWindow {
    fn process(&self) -> i32 {
        self.process
    }

    fn read(&self) -> Reading {
        self.reading.get()
    }

    fn move_to(&self, frame: Rect) {
        if let Reading::Frame(_) = self.reading.get() {
            let height = frame.height.max(self.smallest.get());
            self.reading.set(Reading::Frame(Rect { height, ..frame }));
        }
    }
}

#[derive(Default)]
struct FakeDesktop {
    windows: RefCell<Vec<FakeWindow>>,
    front: Cell<i32>,
}

impl Desktop for FakeDesktop {
    type Window = FakeWindow;

    fn front_app(&self) -> Option<i32> {
        Some(self.front.get())
    }

    fn focused_window(&self, process: i32) -> Option<FakeWindow> {
        self.windows(process).into_iter().next()
    }

    fn windows(&self, process: i32) -> Vec<FakeWindow> {
        self.windows.borrow().iter().filter(|window| window.process == process).cloned().collect()
    }

    fn usable_areas(&self) -> Vec<Rect> {
        vec![SCREEN.usable]
    }
}

type Room = MakeRoom<FakeDesktop>;

const BROWSER: i32 = -1;
const EDITOR: i32 = -2;
const WINDOW: Rect = Rect { x: 100.0, y: 30.0, width: 1000.0, height: 800.0 };
const SHRUNK: Rect = Rect { x: 100.0, y: 278.0, width: 1000.0, height: 552.0 };

fn add(room: &Room, process: i32, frame: Rect) -> FakeWindow {
    let reading = Rc::new(Cell::new(Reading::Frame(frame)));
    let window = FakeWindow { process, reading, smallest: Rc::new(Cell::new(0.0)) };
    room.desktop.windows.borrow_mut().push(window.clone());
    window
}

/// Opens the overlay over the browser.
fn open(room: &mut Room) -> Layout {
    room.desktop.front.set(BROWSER);
    let first = room.front_window();
    let layout = layout(Edge::Top, first.as_ref().map(|(_, frame)| *frame));
    room.open(layout, layout.overlay(OVERLAY), first);
    layout
}

/// Runs what was put off, except for tries to put windows back.
fn wait(room: &mut Room) {
    loop {
        let later = room.take_later();
        if later.is_empty() {
            return;
        }
        for (_, step) in later {
            if !matches!(step, Step::Restore(_)) {
                room.step(step);
            }
        }
    }
}

fn frame(window: &FakeWindow) -> Rect {
    let Reading::Frame(frame) = window.reading.get() else { panic!("the window is away") };
    frame
}

#[test]
fn windows_make_room_and_go_back() {
    let mut room = Room::new(FakeDesktop::default());
    let browser = add(&room, BROWSER, WINDOW);
    let old = rect(300.0, 200.0, 600.0, 400.0);
    let editor = add(&room, EDITOR, old);
    open(&mut room);
    wait(&mut room);
    assert_eq!(frame(&browser), SHRUNK);
    room.desktop.front.set(EDITOR);
    room.follow(EDITOR);
    wait(&mut room);
    assert_eq!(frame(&editor), SHRUNK, "it takes the place of the first one");
    assert_eq!(room.saved().len(), 2);
    room.close();
    assert_eq!((frame(&browser), frame(&editor)), (WINDOW, old));
    assert!(room.saved().is_empty());
}

#[test]
fn an_app_that_is_still_starting_is_looked_at_again() {
    let mut room = Room::new(FakeDesktop::default());
    add(&room, BROWSER, WINDOW);
    open(&mut room);
    room.take_later();
    room.desktop.front.set(EDITOR);
    room.follow(EDITOR);
    let later = room.take_later();
    assert_eq!(later.len(), 1);
    let editor = add(&room, EDITOR, WINDOW);
    room.step(later[0].1);
    assert_eq!(frame(&editor), SHRUNK);
}

#[test]
fn windows_that_the_user_changed_stay_that_way() {
    let mut room = Room::new(FakeDesktop::default());
    let browser = add(&room, BROWSER, WINDOW);
    let mut layout = open(&mut room);
    wait(&mut room);
    let moved = rect(200.0, 300.0, 1000.0, 552.0);
    browser.reading.set(Reading::Frame(moved));
    layout.gap = 20.0;
    room.refit(layout, layout.overlay(OVERLAY));
    assert_eq!(frame(&browser), moved);
    room.close();
    assert_eq!(frame(&browser), rect(200.0, 300.0, 1000.0, 800.0), "it gets its size back where it is");

    open(&mut room);
    wait(&mut room);
    let resized = rect(200.0, 300.0, 700.0, 300.0);
    browser.reading.set(Reading::Frame(resized));
    room.close();
    assert_eq!(frame(&browser), resized);
}

#[test]
fn a_new_gap_moves_the_windows() {
    let mut room = Room::new(FakeDesktop::default());
    let browser = add(&room, BROWSER, WINDOW);
    let mut layout = open(&mut room);
    wait(&mut room);
    layout.gap = 20.0;
    room.refit(layout, layout.overlay(OVERLAY));
    assert_eq!(frame(&browser), rect(100.0, 290.0, 1000.0, 540.0));
}

#[test]
fn a_window_that_will_not_shrink_stays_on_the_screen() {
    let mut room = Room::new(FakeDesktop::default());
    let browser = add(&room, BROWSER, WINDOW);
    browser.smallest.set(600.0);
    open(&mut room);
    wait(&mut room);
    assert_eq!(frame(&browser), rect(100.0, 230.0, 1000.0, 600.0));
    room.close();
    assert_eq!(frame(&browser), WINDOW);
}

#[test]
fn a_window_that_is_away_is_put_back_later() {
    let mut room = Room::new(FakeDesktop::default());
    let browser = add(&room, BROWSER, WINDOW);
    open(&mut room);
    wait(&mut room);
    browser.reading.set(Reading::Away);
    room.close();
    assert_eq!(room.saved(), [SavedChange { process: BROWSER, original: WINDOW, applied: SHRUNK }]);
    browser.reading.set(Reading::Frame(SHRUNK));
    let later = room.take_later();
    room.step(later[0].1);
    assert_eq!(frame(&browser), WINDOW);

    // The next run of Term finds it by where it was left.
    browser.reading.set(Reading::Frame(SHRUNK));
    let desktop = FakeDesktop { windows: RefCell::new(vec![browser.clone()]), front: Cell::new(BROWSER) };
    let mut next = Room::new(desktop);
    next.recover(&[SavedChange { process: BROWSER, original: WINDOW, applied: SHRUNK }]);
    assert_eq!(frame(&browser), WINDOW);
    assert!(next.saved().is_empty());
}
