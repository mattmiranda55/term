//! The screens, on Windows, in points of the main screen.

use std::ffi::c_void;

use crate::layout::Screen;
use crate::tabs::Rect;

#[repr(C)]
#[derive(Clone, Copy, Default)]
struct Edges {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

#[repr(C)]
#[derive(Default)]
struct MonitorInfo {
    size: u32,
    frame: Edges,
    work: Edges,
    flags: u32,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetForegroundWindow() -> *mut c_void;
    fn MonitorFromWindow(window: *mut c_void, otherwise: u32) -> *mut c_void;
    fn GetMonitorInfoW(monitor: *mut c_void, info: *mut MonitorInfo) -> i32;
    fn EnumDisplayMonitors(
        context: *mut c_void,
        clip: *const Edges,
        found: unsafe extern "system" fn(*mut c_void, *mut c_void, *mut Edges, isize) -> i32,
        data: isize,
    ) -> i32;
}

const NEAREST: u32 = 2;

fn screen(monitor: *mut c_void) -> Screen {
    let mut info = MonitorInfo { size: size_of::<MonitorInfo>() as u32, ..MonitorInfo::default() };
    // SAFETY: the size tells how much may be written.
    let is_known = unsafe { GetMonitorInfoW(monitor, &mut info) } != 0;
    assert!(is_known, "Windows did not describe a screen");
    let scale = rune::primary_display_scale().expect("Windows did not tell the scale of the screen");
    let rect = |edges: Edges| {
        let size = ((edges.right - edges.left) as f32, (edges.bottom - edges.top) as f32);
        Rect::new(edges.left as f32 / scale, edges.top as f32 / scale, size.0 / scale, size.1 / scale)
    };
    Screen { frame: rect(info.frame), usable: rect(info.work), notch: 0.0 }
}

/// The screen with the window that has the keyboard.
pub fn active_screen() -> Screen {
    // SAFETY: a missing window gives the main screen.
    screen(unsafe { MonitorFromWindow(GetForegroundWindow(), NEAREST) })
}

pub fn screens() -> Vec<Screen> {
    unsafe extern "system" fn add(monitor: *mut c_void, _: *mut c_void, _: *mut Edges, list: isize) -> i32 {
        // SAFETY: the list outlives the call that fills it.
        unsafe { (*(list as *mut Vec<*mut c_void>)).push(monitor) };
        1
    }
    let mut monitors: Vec<*mut c_void> = Vec::new();
    // SAFETY: `add` only runs during this call.
    unsafe { EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), add, &raw mut monitors as isize) };
    monitors.into_iter().map(screen).collect()
}
