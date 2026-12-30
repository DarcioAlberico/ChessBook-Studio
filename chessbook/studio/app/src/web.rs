//! The web view, for who asks things of it. On Linux it is of GTK, which wants a
//! loop of its own: it lives on a thread beside the one of the window, and what is
//! asked of it goes there.

pub use system::Page;

/// Has the window be one that a page can be inside of. On Linux that is one of X11,
/// which every Wayland takes too.
pub fn for_the_page(options: &mut eframe::NativeOptions) {
    #[cfg(target_os = "linux")]
    if std::env::var_os("DISPLAY").is_some_and(|display| !display.is_empty()) {
        use winit::platform::x11::EventLoopBuilderExtX11;
        options.event_loop_builder = Some(Box::new(|builder| _ = builder.with_x11()));
    }
    #[cfg(not(target_os = "linux"))]
    let _ = options;
}

#[cfg(not(target_os = "linux"))]
mod system {
    use std::path::PathBuf;

    use eframe::EmbeddedViews;
    use wry::{Rect, WebContext, WebView, WebViewBuilder};

    pub struct Page {
        view: WebView,
        /// Lives as long as the page does.
        _context: WebContext,
    }

    impl Page {
        /// Makes one in the window, which keeps what it has to in `folder`.
        pub fn open(
            window: &EmbeddedViews,
            folder: Option<PathBuf>,
            dress: impl for<'a> FnOnce(WebViewBuilder<'a>) -> WebViewBuilder<'a>,
        ) -> Result<Page, String> {
            let mut context = WebContext::new(folder);
            let page = dress(WebViewBuilder::new_with_web_context(&mut context));
            let view = page.build_as_child(window).map_err(|error| error.to_string())?;
            Ok(Page { view, _context: context })
        }

        pub fn ask(&self, act: impl FnOnce(&WebView) -> wry::Result<()>) -> Result<(), String> {
            act(&self.view).map_err(|error| error.to_string())
        }

        /// Puts it there, or hides it.
        pub fn put(&self, place: Option<Rect>) {
            // One that cannot be moved now is moved by the next change.
            if let Some(place) = place {
                let _ = self.view.set_bounds(place);
            }
            let _ = self.view.set_visible(place.is_some());
            if place.is_none() {
                self.leave();
            }
        }

        pub fn enter(&self) {
            let _ = self.view.focus();
        }

        pub fn leave(&self) {
            let _ = self.view.focus_parent();
        }

        /// Shows the dialog to print it. The page itself tells when it is gone.
        pub fn print(&self, _: impl Fn() + 'static) -> bool {
            self.view.print().is_ok()
        }
    }
}

#[cfg(target_os = "linux")]
mod system {
    use std::cell::{Cell, RefCell};
    use std::collections::HashMap;
    use std::path::PathBuf;
    use std::rc::Rc;
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::sync::mpsc::channel;
    use std::thread;
    use std::time::Duration;

    use eframe::EmbeddedViews;
    use gdkx11::X11Window;
    use gtk::gdk::{self, EventMask};
    use gtk::glib::{MainContext, Priority, Propagation};
    use gtk::prelude::*;
    use webkit2gtk::{PrintOperation, PrintOperationExt, PrintOperationResponse};
    use wry::raw_window_handle::{
        HandleError, HasWindowHandle, RawWindowHandle, WindowHandle, XlibWindowHandle,
    };
    use wry::{Rect, WebContext, WebView, WebViewBuilder, WebViewExtUnix};
    use x11rb::protocol::xproto::{ConnectionExt, InputFocus};
    use x11rb::{CURRENT_TIME, connection::Connection};

    /// How long the thread of GTK may take to answer.
    const PATIENCE: Duration = Duration::from_secs(20);

    /// The page, which stays on the thread of GTK, by a number of its own.
    pub struct Page(u64);

    /// What is on that thread.
    struct Held {
        view: WebView,
        /// Lives as long as the page does.
        _context: WebContext,
        /// The window it is in.
        parent: Parent,
        /// Whether the keyboard is of the page.
        listens: Cell<bool>,
    }

    thread_local! {
        static HELD: RefCell<HashMap<u64, Rc<Held>>> = RefCell::default();
    }

    /// The window of the program, which outlives the page.
    #[derive(Clone, Copy)]
    struct Parent(XlibWindowHandle);

    impl HasWindowHandle for Parent {
        fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
            // SAFETY: the window only goes away after the pages in it.
            Ok(unsafe { WindowHandle::borrow_raw(RawWindowHandle::Xlib(self.0)) })
        }
    }

    /// Sees that GTK runs.
    fn start() -> Result<(), String> {
        static STARTED: OnceLock<Result<(), String>> = OnceLock::new();
        let start = || {
            let (sender, receiver) = channel();
            let run = move || {
                // As the window is.
                gdk::set_allowed_backends("x11");
                let started = gtk::init().map_err(|error| error.to_string());
                let runs = started.is_ok();
                let _ = sender.send(started);
                if runs {
                    gtk::main();
                }
            };
            let thread = thread::Builder::new().name("page".into()).spawn(run);
            thread.map_err(|error| error.to_string())?;
            receiver.recv().unwrap_or_else(|error| Err(error.to_string()))
        };
        STARTED.get_or_init(start).clone()
    }

    fn post(act: impl FnOnce() + Send + 'static) {
        MainContext::default().invoke_with_priority(Priority::DEFAULT, act);
    }

    fn wait<T: Send + 'static>(act: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
        let (sender, receiver) = channel();
        post(move || {
            let _ = sender.send(act());
        });
        receiver.recv_timeout(PATIENCE).map_err(|error| error.to_string())
    }

    impl Page {
        pub fn open(
            window: &EmbeddedViews,
            folder: Option<PathBuf>,
            dress: impl for<'a> FnOnce(WebViewBuilder<'a>) -> WebViewBuilder<'a> + Send + 'static,
        ) -> Result<Page, String> {
            static MADE: AtomicU64 = AtomicU64::new(0);
            let parent = match window.window_handle().map(|handle| handle.as_raw()) {
                Ok(RawWindowHandle::Xlib(parent)) => Parent(parent),
                Ok(_) => return Err("it needs X11 or XWayland".into()),
                Err(error) => return Err(error.to_string()),
            };
            start()?;
            let number = MADE.fetch_add(1, Ordering::Relaxed);
            wait(move || {
                let mut context = WebContext::new(folder);
                let page = dress(WebViewBuilder::new_with_web_context(&mut context));
                let view = page.build_as_child(&parent).map_err(|error| error.to_string())?;
                let web = view.webview();
                let held = Held { view, _context: context, parent, listens: Cell::new(false) };
                held.listen(false);
                HELD.with_borrow_mut(|all| all.insert(number, Rc::new(held)));
                // A click takes the keyboard to where it is.
                web.connect_button_press_event(move |_, _| {
                    with(number, Held::enter);
                    Propagation::Proceed
                });
                Ok(Page(number))
            })?
        }

        /// Nobody waits for it to be done.
        pub fn ask(
            &self,
            act: impl FnOnce(&WebView) -> wry::Result<()> + Send + 'static,
        ) -> Result<(), String> {
            let number = self.0;
            post(move || {
                with(number, |held| {
                    let _ = act(&held.view);
                });
            });
            Ok(())
        }

        pub fn put(&self, place: Option<Rect>) {
            let number = self.0;
            post(move || with(number, |held| held.put(place)));
        }

        pub fn enter(&self) {
            let number = self.0;
            post(move || with(number, Held::enter));
        }

        pub fn leave(&self) {
            let number = self.0;
            post(move || with(number, Held::leave));
        }

        pub fn print(&self, done: impl Fn() + Send + 'static) -> bool {
            let number = self.0;
            post(move || {
                with(number, |held| {
                    let print = PrintOperation::new(&held.view.webview());
                    let done = Rc::new(done);
                    let printed = done.clone();
                    print.connect_finished(move |_| printed());
                    let answer = print.run_dialog(None::<&gtk::Window>);
                    if answer == PrintOperationResponse::Cancel {
                        done();
                    }
                });
            });
            true
        }
    }

    impl Drop for Page {
        fn drop(&mut self) {
            let number = self.0;
            // The window may be about to go, and it has to be there still.
            let _ = wait(move || drop(HELD.with_borrow_mut(|all| all.remove(&number))));
        }
    }

    /// It is not kept borrowed: a dialog has the loop go on inside `act`.
    fn with(number: u64, act: impl FnOnce(&Held)) {
        if let Some(held) = HELD.with_borrow(|all| all.get(&number).cloned()) {
            act(&held);
        }
    }

    impl Held {
        fn put(&self, place: Option<Rect>) {
            if let Some(place) = place {
                let _ = self.view.set_bounds(place);
            }
            let _ = self.view.set_visible(place.is_some());
            // It could not have the keyboard while it was hidden.
            if place.is_some() && self.listens.get() {
                self.enter();
            } else if place.is_none() {
                self.leave();
            }
        }

        fn enter(&self) {
            self.listen(true);
            let _ = self.view.focus();
            self.give_keyboard(true);
        }

        fn leave(&self) {
            if self.listens.get() {
                self.listen(false);
                self.give_keyboard(false);
            }
        }

        /// X11 gives the keys to what is under the pointer inside the window that
        /// has the keyboard. The page lets them go up to the window, or typing
        /// would stop when the pointer is over the page.
        fn listen(&self, listens: bool) {
            self.listens.set(listens);
            let keys = EventMask::KEY_PRESS_MASK | EventMask::KEY_RELEASE_MASK;
            if let Some(window) = self.view.webview().window() {
                let events = window.events();
                window.set_events(if listens { events | keys } else { events - keys });
            }
        }

        /// To the page, or back to the window if the page has it. GTK only asks
        /// this of the window manager, which knows nothing of a window in another.
        fn give_keyboard(&self, to_page: bool) {
            let own = self.view.webview().window().and_then(|it| it.downcast::<X11Window>().ok());
            let Some(own) = own.and_then(|window| u32::try_from(window.xid()).ok()) else { return };
            let Ok(parent) = u32::try_from(self.parent.0.window) else { return };
            if let Some(display) = gdk::Display::default() {
                display.sync();
            }
            thread_local! {
                static SERVER: Option<x11rb::rust_connection::RustConnection> =
                    x11rb::connect(None).ok().map(|(server, _)| server);
            }
            SERVER.with(|server| {
                let Some(server) = server else { return };
                let present = server.get_input_focus().ok().and_then(|it| it.reply().ok());
                let is_here = present.is_some_and(|present| present.focus == own);
                let target = match (to_page, is_here) {
                    (true, false) => own,
                    (false, true) => parent,
                    _ => return,
                };
                // One that is not in sight is refused it, which is no harm.
                let _ = server.set_input_focus(InputFocus::PARENT, target, CURRENT_TIME);
                let _ = server.flush();
            });
        }
    }
}
