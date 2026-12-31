//! What the Finder and the Dock ask of a program: to open files, and to quit. The
//! library of the window answers neither, and quitting would lose the changes.

use std::ffi::CStr;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use eframe::egui::Context;
use objc2::runtime::{AnyClass, AnyObject, Imp, Sel};
use objc2::{MainThreadMarker, ffi, sel};
use objc2_app_kit::NSApplication;
use objc2_foundation::{NSArray, NSURL};

#[derive(Default)]
struct Asked {
    files: Vec<PathBuf>,
    quits: bool,
    /// Whom to wake, once there is a window.
    ctx: Option<Context>,
}

static ASKED: Mutex<Option<Asked>> = Mutex::new(None);

fn asked() -> MutexGuard<'static, Option<Asked>> {
    ASKED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Notes what was asked, and tells whether there is a window to do it.
fn note(act: impl FnOnce(&mut Asked)) -> bool {
    let mut asked = asked();
    let asked = asked.get_or_insert_default();
    act(asked);
    if let Some(ctx) = &asked.ctx {
        ctx.request_repaint();
    }
    asked.ctx.is_some()
}

extern "C-unwind" fn open(_: &AnyObject, _: Sel, _: &AnyObject, urls: &NSArray<NSURL>) {
    note(|asked| asked.files.extend(urls.iter().filter_map(|url| url.to_file_path())));
}

/// Answers `NSTerminateCancel`, for the window closes by itself, and asks about
/// the changes first. Without one there is nothing to lose: `NSTerminateNow`.
extern "C-unwind" fn quit(_: &AnyObject, _: Sel, _: &AnyObject) -> usize {
    usize::from(!note(|asked| asked.quits = true))
}

/// Has the program told of what is asked. The library of the window must have
/// started, and no other may take the place of what it has listening.
pub fn listen() {
    let Some(main) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(main);
    let Some(delegate) = app.delegate() else { return };
    let object: &AnyObject = (*delegate).as_ref();
    let class = std::ptr::from_ref::<AnyClass>(object.class()).cast_mut();
    let add = |name: Sel, method: Imp, types: &CStr| {
        // SAFETY: the class is there for good, and `types` says what `method` takes.
        unsafe { ffi::class_addMethod(class, name, method, types.as_ptr()) };
    };
    type Open = extern "C-unwind" fn(&AnyObject, Sel, &AnyObject, &NSArray<NSURL>);
    type Quit = extern "C-unwind" fn(&AnyObject, Sel, &AnyObject) -> usize;
    // SAFETY: a method is kept as a function of no kind, and called as its own.
    let (open, quit) =
        unsafe { (std::mem::transmute::<Open, Imp>(open), std::mem::transmute::<Quit, Imp>(quit)) };
    add(sel!(application:openURLs:), open, c"v@:@@");
    add(sel!(applicationShouldTerminate:), quit, c"Q@:@");
    // What it answers to is looked at when it is given.
    app.setDelegate(Some(&delegate));
}

/// The files to open, and whether to quit, since this was last called.
pub fn take(ctx: &Context) -> (Vec<PathBuf>, bool) {
    let mut asked = asked();
    let asked = asked.get_or_insert_default();
    if asked.ctx.is_none() {
        asked.ctx = Some(ctx.clone());
    }
    (std::mem::take(&mut asked.files), std::mem::take(&mut asked.quits))
}
