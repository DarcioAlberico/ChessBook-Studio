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

        /// Writes it as a PDF, for `done` to have.
        #[cfg(windows)]
        pub fn write_pdf(
            &self,
            options: sigil_chess::json::Value,
            done: impl FnOnce(Result<Vec<u8>, String>) + 'static,
        ) {
            use wry::WebViewExtWindows;
            crate::pdf::write(self.view.webview(), options, Box::new(done));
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
    use wry::raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use wry::{Rect, WebContext, WebView, WebViewBuilder, WebViewBuilderExtUnix, WebViewExtUnix};
    use x11rb::protocol::xproto::{ConnectionExt, InputFocus};
    use x11rb::rust_connection::RustConnection;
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
        /// The window of GTK it fills, which is inside the one of the program.
        window: gtk::Window,
        parent: u32,
        /// Whether the keyboard is of the page.
        listens: Cell<bool>,
    }

    thread_local! {
        static HELD: RefCell<HashMap<u64, Rc<Held>>> = RefCell::default();
    }

    /// What asks the server itself for what GTK has no word for.
    fn server<T>(ask: impl FnOnce(&RustConnection) -> Option<T>) -> Option<T> {
        thread_local! {
            static SERVER: Option<RustConnection> =
                x11rb::connect(None).ok().map(|(server, _)| server);
        }
        // It is another connection, and has to know the windows of the first.
        gdk::Display::default()?.sync();
        SERVER.with(|server| ask(server.as_ref()?))
    }

    /// Only to be asked of a window: it would make one of any other widget.
    fn number_of(window: &gtk::Window) -> Option<u32> {
        window.window()?.downcast::<X11Window>().ok()?.xid().try_into().ok()
    }

    /// A window for the page. The window manager leaves one of this kind alone, and
    /// GTK has it be as large as it is told.
    fn window_in(parent: u32) -> Option<gtk::Window> {
        let window = gtk::Window::new(gtk::WindowType::Popup);
        window.realize();
        let own = number_of(&window)?;
        server(|server| server.reparent_window(own, parent, 0, 0).ok()?.check().ok())?;
        Some(window)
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
                Ok(RawWindowHandle::Xlib(parent)) => {
                    u32::try_from(parent.window).map_err(|error| error.to_string())?
                }
                Ok(_) => return Err("it needs X11 or XWayland".into()),
                Err(error) => return Err(error.to_string()),
            };
            start()?;
            let number = MADE.fetch_add(1, Ordering::Relaxed);
            wait(move || {
                let mut context = WebContext::new(folder);
                let page = dress(WebViewBuilder::new_with_web_context(&mut context));
                let window = window_in(parent).ok_or("the page cannot be put in the window")?;
                let view = page.build_gtk(&window).map_err(|error| error.to_string())?;
                let web = view.webview();
                web.realize();
                let listens = Cell::new(false);
                let held = Held { view, _context: context, window, parent, listens };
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
                let scale = self.window.scale_factor().into();
                let (start, size) =
                    (place.position.to_logical(scale), place.size.to_logical::<i32>(scale));
                self.window.move_(start.x, start.y);
                self.window.resize(size.width.max(1), size.height.max(1));
                let _ = self.view.set_visible(true);
                self.window.show();
            } else {
                self.window.hide();
            }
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
            if let Some(window) = self.window.window() {
                let events = window.events();
                window.set_events(if listens { events | keys } else { events - keys });
            }
        }

        /// To the page, or back to the window if the page has it. GTK only asks
        /// this of the window manager, which knows nothing of a window in another.
        fn give_keyboard(&self, to_page: bool) {
            let Some(own) = number_of(&self.window) else { return };
            server(|server| {
                let present = server.get_input_focus().ok()?.reply().ok()?.focus;
                let target = match (to_page, present == own) {
                    (true, false) => own,
                    (false, true) => self.parent,
                    _ => return None,
                };
                // One that is not in sight is refused it, which is no harm.
                let _ = server.set_input_focus(InputFocus::PARENT, target, CURRENT_TIME);
                server.flush().ok()
            });
        }
    }

    impl Drop for Held {
        fn drop(&mut self) {
            // SAFETY: nobody else has it, and the page lets go of what is in it.
            unsafe { self.window.destroy() };
        }
    }
}
