//! The screens, the windows of other apps and where Term is, on macOS.

use std::ffi::{CStr, CString, c_void};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::ptr;

use rune::{AppHandle, WindowHandle};
use rune_objc::app_kit::{NSRunningApplication, NSScreen, NSWorkspace};
use rune_objc::cf::{CFBoolean, CFBooleanGetTypeID, CFString, CFStringGetTypeID, CFType};
use rune_objc::runtime::{NSPoint, NSSize};
use rune_objc::{CfRef, NSRect, Retained, msg_send};

use crate::app::Term;
use crate::layout::Screen;
use crate::make_room::{Desktop, OtherWindow, Reading};
use crate::tabs::Rect;

/// AppKit measures up from the bottom of the first screen.
fn flipped(frame: NSRect, height: f64) -> Rect {
    let NSRect { origin, size } = frame;
    let y = height - origin.y - size.height;
    Rect::new(origin.x as f32, y as f32, size.width as f32, size.height as f32)
}

fn all_screens() -> Vec<Retained<NSScreen>> {
    // SAFETY: called on the main thread, and the array only holds screens.
    unsafe { NSScreen::screens().to_vec().into_iter().map(|screen| screen.cast::<NSScreen>()).collect() }
}

fn screen(screen: &NSScreen, height: f64) -> Screen {
    let frame = screen.frame();
    let visible = screen.visible_frame();
    // A full-screen app hides the menu bar, but not the notch.
    let notch_height = screen.safe_area_insets().map_or(0.0, |insets| insets.top);
    let top = (frame.origin.y + frame.size.height) - (visible.origin.y + visible.size.height);
    let mut usable = visible;
    usable.size.height = frame.origin.y + frame.size.height - top.max(notch_height) - visible.origin.y;
    let notch = match (screen.auxiliary_top_left_area(), screen.auxiliary_top_right_area()) {
        (Some(left), Some(right)) => right.origin.x - left.origin.x - left.size.width,
        _ => 0.0,
    };
    Screen { frame: flipped(frame, height), usable: flipped(usable, height), notch: notch as f32 }
}

pub fn screens() -> Vec<Screen> {
    let all = all_screens();
    let Some(height) = all.first().map(|first| first.frame().size.height) else { return Vec::new() };
    all.iter().map(|one| screen(one, height)).collect()
}

/// The screen with the window that has the keyboard.
pub fn active_screen() -> Screen {
    // SAFETY: called on the main thread.
    let main = unsafe { NSScreen::main_screen() }.expect("there is no screen");
    screen(&main, all_screens()[0].frame().size.height)
}

/// Opening the overlay while Term is hidden must not bring back its windows.
pub fn keep_shown(overlay: &WindowHandle) {
    use rune_window::platform::macos::WindowExtMacOS;
    let Some(window) = overlay.window().ok().and_then(|window| window.ns_window()) else { return };
    // SAFETY: a live window on the main thread.
    unsafe {
        let () = msg_send![window.as_objc_ptr(), setCanHide: rune_objc::NO];
    }
}

/// Tells make room about every app that the user goes to.
pub fn watch_apps(app: AppHandle<Term>) {
    use rune_objc::foundation::NSNotification;
    // SAFETY: calls wait for the other app, and the default limit of several seconds would freeze Term with it.
    unsafe {
        let everything = CfRef::from_create_rule(AXUIElementCreateSystemWide()).unwrap();
        AXUIElementSetMessagingTimeout(everything.as_ptr(), 0.3);
    }
    let block = rune_objc::RcBlock::new(move |_: std::ptr::NonNull<NSNotification>| {
        app.update(|term, _| {
            if let Some(process) = OtherApps.front_app() {
                term.make_room.follow(process);
                term.after_making_room();
            }
        });
    });
    let center = NSWorkspace::shared_workspace().notification_center();
    let name = rune_objc::NSString::from_str("NSWorkspaceDidActivateApplicationNotification");
    // SAFETY: the block only holds a handle that any thread may use. It stays for as long as the app runs.
    std::mem::forget(unsafe { center.add_observer_for_name(Some(&name), None, None, &block) });
}

// Other apps' windows, through macOS's Accessibility API, which measures down from the top like Term does.

#[link(name = "ApplicationServices", kind = "framework")]
unsafe extern "C" {
    static kAXTrustedCheckOptionPrompt: *const CFString;
    fn AXIsProcessTrusted() -> u8;
    fn AXIsProcessTrustedWithOptions(options: *const c_void) -> u8;
    fn AXUIElementCreateSystemWide() -> *const CFType;
    fn AXUIElementCreateApplication(process: i32) -> *const CFType;
    fn AXUIElementSetMessagingTimeout(element: *const CFType, seconds: f32) -> i32;
    fn AXUIElementCopyAttributeValue(element: *const CFType, name: *const CFString, value: *mut *const CFType) -> i32;
    fn AXUIElementIsAttributeSettable(element: *const CFType, name: *const CFString, is_settable: *mut u8) -> i32;
    fn AXUIElementSetAttributeValue(element: *const CFType, name: *const CFString, value: *const CFType) -> i32;
    fn AXValueCreate(kind: u32, value: *const c_void) -> *const CFType;
    fn AXValueGetValue(value: *const CFType, kind: u32, result: *mut c_void) -> u8;
}

const POINT: u32 = 1;
const SIZE: u32 = 2;
const CANNOT_COMPLETE: i32 = -25204;

pub fn can_move_windows() -> bool {
    // SAFETY: takes nothing.
    unsafe { AXIsProcessTrusted() != 0 }
}

/// Shows macOS's own prompt, which leads to System Settings.
pub fn ask_to_move_windows() {
    use rune_objc::cf::{
        CFDictionaryCreate, kCFAllocatorDefault, kCFBooleanTrue, kCFTypeDictionaryKeyCallBacks,
        kCFTypeDictionaryValueCallBacks,
    };
    // SAFETY: the key is a constant string, and the dictionary lives until the call returns.
    unsafe {
        let (key, value) = (kAXTrustedCheckOptionPrompt.cast(), kCFBooleanTrue.cast());
        let (keys, values) = (&raw const kCFTypeDictionaryKeyCallBacks, &raw const kCFTypeDictionaryValueCallBacks);
        let options = CFDictionaryCreate(kCFAllocatorDefault, &key, &value, 1, keys, values);
        let options = CfRef::from_create_rule(options).unwrap();
        AXIsProcessTrustedWithOptions(options.as_type_ref());
    }
}

/// A value, or the error in place of it.
fn copy(element: &CfRef<CFType>, name: &str) -> Result<CfRef<CFType>, i32> {
    let mut value = ptr::null();
    // SAFETY: the element and the name are live, and the caller owns the copied value.
    unsafe {
        let error = AXUIElementCopyAttributeValue(element.as_ptr(), CFString::from_str(name).as_ptr(), &mut value);
        CfRef::from_create_rule(value).filter(|_| error == 0).ok_or(error)
    }
}

fn is_true(element: &CfRef<CFType>, name: &str) -> bool {
    copy(element, name).is_ok_and(|value| {
        // SAFETY: the type is checked first.
        value.type_id() == unsafe { CFBooleanGetTypeID() } && unsafe { value.cast::<CFBoolean>() }.value()
    })
}

fn text(element: &CfRef<CFType>, name: &str) -> Option<String> {
    let value = copy(element, name).ok()?;
    // SAFETY: the type is checked first.
    (value.type_id() == unsafe { CFStringGetTypeID() }).then(|| unsafe { value.cast::<CFString>() }.to_string_utf8())
}

#[derive(Clone)]
pub struct AppWindow {
    process: i32,
    element: CfRef<CFType>,
}

impl PartialEq for AppWindow {
    fn eq(&self, other: &AppWindow) -> bool {
        self.element.cf_equal(&other.element)
    }
}

impl AppWindow {
    fn set(&self, name: &str, kind: u32, value: *const c_void) {
        // SAFETY: `value` points to a point or a size, as `kind` says.
        unsafe {
            let value = CfRef::from_create_rule(AXValueCreate(kind, value)).unwrap();
            AXUIElementSetAttributeValue(self.element.as_ptr(), CFString::from_str(name).as_ptr(), value.as_ptr());
        }
    }
}

impl OtherWindow for AppWindow {
    fn process(&self) -> i32 {
        self.process
    }

    fn read(&self) -> Reading {
        let (position, size) = match (copy(&self.element, "AXPosition"), copy(&self.element, "AXSize")) {
            (Ok(position), Ok(size)) => (position, size),
            (Err(CANNOT_COMPLETE), _) | (_, Err(CANNOT_COMPLETE)) => {
                // Also what a quit app returns.
                let app = NSRunningApplication::with_process_identifier(self.process);
                return if app.is_some_and(|app| !app.is_terminated()) { Reading::Away } else { Reading::Gone };
            }
            _ => return Reading::Gone,
        };
        if is_true(&self.element, "AXFullScreen") || is_true(&self.element, "AXMinimized") {
            return Reading::Away;
        }
        let mut origin = NSPoint { x: 0.0, y: 0.0 };
        let mut extent = NSSize { width: 0.0, height: 0.0 };
        // SAFETY: a position holds a point and a size holds a size.
        unsafe {
            AXValueGetValue(position.as_ptr(), POINT, (&raw mut origin).cast());
            AXValueGetValue(size.as_ptr(), SIZE, (&raw mut extent).cast());
        }
        Reading::Frame(Rect::new(origin.x as f32, origin.y as f32, extent.width as f32, extent.height as f32))
    }

    /// Sets the size twice, because an app can limit it to what fits at the old position.
    fn move_to(&self, frame: Rect) {
        let origin = NSPoint { x: frame.x.into(), y: frame.y.into() };
        let size = NSSize { width: frame.width.into(), height: frame.height.into() };
        self.set("AXSize", SIZE, (&raw const size).cast());
        self.set("AXPosition", POINT, (&raw const origin).cast());
        self.set("AXSize", SIZE, (&raw const size).cast());
    }
}

pub struct OtherApps;

fn app_element(process: i32) -> CfRef<CFType> {
    // SAFETY: the caller owns the element.
    unsafe { CfRef::from_create_rule(AXUIElementCreateApplication(process)) }.unwrap()
}

impl Desktop for OtherApps {
    type Window = AppWindow;

    fn front_app(&self) -> Option<i32> {
        let workspace = NSWorkspace::shared_workspace();
        // SAFETY: the workspace is live, and the app is retained before use.
        let app = unsafe {
            let app: *mut NSRunningApplication = msg_send![workspace.as_objc_ptr(), frontmostApplication];
            Retained::retain_raw(app)
        };
        app.map(|app| app.process_identifier())
    }

    /// None for full-screen windows, dialogs, and apps without a window.
    fn focused_window(&self, process: i32) -> Option<AppWindow> {
        let app = app_element(process);
        let element = copy(&app, "AXFocusedWindow").or_else(|_| copy(&app, "AXMainWindow")).ok()?;
        if text(&element, "AXSubrole")? != "AXStandardWindow" {
            return None;
        }
        let mut can_move = 0;
        // SAFETY: the element and the name are live.
        unsafe {
            AXUIElementIsAttributeSettable(element.as_ptr(), CFString::from_str("AXPosition").as_ptr(), &mut can_move);
        }
        (can_move != 0).then_some(AppWindow { process, element })
    }

    fn windows(&self, process: i32) -> Vec<AppWindow> {
        use rune_objc::cf::{CFArrayGetCount, CFArrayGetTypeID, CFArrayGetValueAtIndex};
        let Ok(list) = copy(&app_element(process), "AXWindows") else { return Vec::new() };
        // SAFETY: the type is checked first, and every element is retained.
        unsafe {
            if list.type_id() != CFArrayGetTypeID() {
                return Vec::new();
            }
            let count = CFArrayGetCount(list.as_ptr().cast());
            let elements = (0..count).map(|index| CFArrayGetValueAtIndex(list.as_ptr().cast(), index).cast());
            elements.filter_map(|element| CfRef::from_get_rule(element)).map(|element| AppWindow { process, element }).collect()
        }
    }

    fn usable_areas(&self) -> Vec<Rect> {
        screens().into_iter().map(|screen| screen.usable).collect()
    }
}

// Where the app is, for moving it to Applications.

/// Where macOS found an app that it runs from a hidden place. None when it runs from where it is.
pub fn original_place(app: &Path) -> Option<PathBuf> {
    use rune_objc::foundation::NSURL;
    type IsMoved = unsafe extern "C" fn(*const c_void, *mut bool, *mut *const c_void) -> u8;
    type Original = unsafe extern "C" fn(*const c_void, *mut *const c_void) -> *mut NSURL;
    // Not in Apple's headers, although apps have used them since macOS 10.12, so they are looked up.
    let find = |name: &CStr| unsafe {
        let security = libc::dlopen(c"/System/Library/Frameworks/Security.framework/Security".as_ptr(), libc::RTLD_LAZY);
        let found = if security.is_null() { ptr::null_mut() } else { libc::dlsym(security, name.as_ptr()) };
        (!found.is_null()).then_some(found)
    };
    let is_moved = find(c"SecTranslocateIsTranslocatedURL")?;
    let original = find(c"SecTranslocateCreateOriginalPathForURL")?;
    let url = NSURL::file_url_with_path(&rune_objc::NSString::from_str(app.to_str()?))?;
    let url = url.as_objc_ptr().cast::<c_void>();
    // SAFETY: both take a CFURL, which NSURL can stand in for. The second one returns a URL that the caller owns.
    unsafe {
        let (is_moved, original) = (std::mem::transmute::<*mut c_void, IsMoved>(is_moved), std::mem::transmute::<*mut c_void, Original>(original));
        let mut answer = false;
        if is_moved(url, &mut answer, ptr::null_mut()) == 0 || !answer {
            return None;
        }
        let original = Retained::from_retained(original(url, ptr::null_mut()))?;
        let path: *const rune_objc::runtime::AnyObject = msg_send![original.as_objc_ptr(), path];
        Some(rune_objc::NSString::retain_ptr(path)?.to_string_utf8().into())
    }
}

pub fn has_attribute(file: &Path, name: &str) -> bool {
    let (Ok(file), Ok(name)) = (CString::new(file.as_os_str().as_bytes()), CString::new(name)) else { return false };
    // SAFETY: with no buffer, this only returns the size.
    unsafe { libc::getxattr(file.as_ptr(), name.as_ptr(), ptr::null_mut(), 0, 0, 0) >= 0 }
}

pub fn can_write(folder: &Path) -> bool {
    let Ok(folder) = CString::new(folder.as_os_str().as_bytes()) else { return false };
    // SAFETY: only reads the path.
    unsafe { libc::access(folder.as_ptr(), libc::W_OK) == 0 }
}

/// Whether Term is running more than once.
pub fn has_other_copies() -> bool {
    let id = rune_objc::NSString::from_str("com.mattmiranda55.term");
    NSRunningApplication::with_bundle_identifier(&id).to_vec().len() > 1
}

pub fn trash(file: &Path) -> std::io::Result<()> {
    use rune_objc::foundation::NSURL;
    use rune_objc::runtime::{AnyObject, BOOL};
    let url = file.to_str().and_then(|file| NSURL::file_url_with_path(&rune_objc::NSString::from_str(file)));
    let url = url.ok_or(std::io::ErrorKind::InvalidInput)?;
    // SAFETY: both results are optional.
    let is_done: BOOL = unsafe {
        let files: *mut AnyObject = msg_send![rune_objc::class!(NSFileManager), defaultManager];
        let nothing = ptr::null_mut::<*mut AnyObject>();
        msg_send![files, trashItemAtURL: url.as_objc_ptr(), resultingItemURL: nothing, error: nothing]
    };
    let place = file.parent().unwrap_or(file).display();
    if rune_objc::runtime::from_objc_bool(is_done) { Ok(()) } else { Err(std::io::Error::other(format!("macOS did not let Term change {place}."))) }
}
