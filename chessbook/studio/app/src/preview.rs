//! The page of a chapter, drawn by the system's web view inside the window.

use eframe::egui::{Context, EmbeddedView, FullOutput, Id, Ui};

use studio_book::markup::Place;

use crate::pages::{Link, Pages};
use crate::view::Way;

/// What the user did in the page.
#[derive(Debug, PartialEq)]
pub enum Event {
    Follow(Link),
    /// A link to a mark of the page itself, which it goes to alone.
    Mark(String),
    /// A click: the way to the element, and the child and the letter in it.
    Spot {
        path: Vec<usize>,
        node: Option<(usize, usize)>,
    },
    /// The keys of a command, as [`crate::keys`] has them for the page. The web
    /// view receives them when the page has the keyboard.
    Keys(String),
    /// The wheel with Ctrl held.
    Zoom(Way),
    /// The dialog to print is gone.
    Printed,
}

/// What the script of the page says.
#[derive(Debug, PartialEq)]
enum Message {
    /// The page is there to be scrolled.
    Ready,
    Event(Event),
}

impl Message {
    /// Only what comes with the secret is of our script: one of the book could
    /// speak too.
    #[cfg_attr(not(any(windows, target_os = "macos", test)), expect(dead_code))]
    fn read(secret: &str, text: &str) -> Option<Message> {
        let text = text.strip_prefix(secret)?;
        let (name, rest) = text.split_once(' ').unwrap_or((text, ""));
        Some(Message::Event(match name {
            "ready" => return Some(Message::Ready),
            "keys" => Event::Keys(rest.to_string()),
            "zoom" => Event::Zoom(if rest == "in" { Way::In } else { Way::Out }),
            "printed" => Event::Printed,
            "mark" => Event::Mark(rest.to_string()),
            "spot" => {
                let mut parts = rest.split(' ');
                let way = parts.next()?.split('.').filter(|step| !step.is_empty());
                let path = way.map(|step| step.parse().ok()).collect::<Option<_>>()?;
                let mut number = || parts.next()?.parse().ok();
                Event::Spot { path, node: number().zip(number()) }
            }
            _ => return None,
        }))
    }
}

/// Runs in every page whatever the policy says of the book's own scripts.
const SCRIPT: &str = include_str!("preview.js");

/// How the page looks and what it may do.
#[derive(Clone, Default)]
pub struct Dress {
    /// The rules for what the book says nothing of.
    pub style: String,
    /// The keys that are of the window.
    pub keys: Vec<String>,
    pub policy: String,
    pub is_dark: bool,
    /// The style sheet of the user, which goes after the ones of the book.
    pub sheet: String,
}

/// A text in the script.
#[cfg_attr(not(any(windows, target_os = "macos", test)), expect(dead_code))]
fn quoted(text: &str) -> String {
    let code = |unit: u16| match char::from_u32(unit.into()) {
        Some(letter) if letter.is_ascii_alphanumeric() => letter.to_string(),
        _ => format!("\\u{unit:04x}"),
    };
    format!("'{}'", text.encode_utf16().map(code).collect::<String>())
}

impl Dress {
    #[cfg_attr(not(any(windows, target_os = "macos", test)), expect(dead_code))]
    fn script(&self, secret: &str) -> String {
        let keys: Vec<String> = self.keys.iter().map(|keys| quoted(keys)).collect();
        SCRIPT
            .replace("$SECRET", &quoted(secret))
            .replace("$STYLE", &quoted(&self.style))
            .replace("$SHEET", &quoted(&self.sheet))
            .replace("$KEYS", &format!("[{}]", keys.join(",")))
    }
}

pub struct Preview {
    pub pages: Pages,
    /// What it wears was made of.
    pub worn: Option<(u64, bool)>,
    id: Id,
    shown: Option<Shown>,
    /// Whether the page came to be since it was last asked for.
    ready: bool,
    /// The element last brought into sight.
    place: Option<Place>,
    #[cfg(any(windows, target_os = "macos"))]
    view: web::View,
}

/// The page asked for: a chapter at a revision of the book.
#[derive(Clone, PartialEq)]
struct Shown {
    path: String,
    revision: u64,
}

impl Default for Preview {
    fn default() -> Preview {
        Preview {
            pages: Pages::default(),
            worn: None,
            id: Id::unique("preview"),
            shown: None,
            ready: false,
            place: None,
            #[cfg(any(windows, target_os = "macos"))]
            view: web::View::default(),
        }
    }
}

impl Preview {
    /// Has the page be another, for what it wears is part of it.
    pub fn wear(&mut self, dress: Dress, worn: (u64, bool)) {
        self.worn = Some(worn);
        (self.shown, self.ready, self.place) = (None, false, None);
        #[cfg(any(windows, target_os = "macos"))]
        {
            self.view = web::View::wearing(dress);
        }
        #[cfg(not(any(windows, target_os = "macos")))]
        drop(dress);
    }

    /// Whether `path` at `revision` is not what the page shows.
    pub fn is_behind(&self, path: &str, revision: u64) -> bool {
        self.shown.as_ref().is_none_or(|shown| shown.path != path || shown.revision != revision)
    }

    pub fn shows(&self, path: &str) -> bool {
        self.shown.as_ref().is_some_and(|shown| shown.path == path)
    }

    /// Brings an element into sight, unless that was the last thing done.
    pub fn show_place(&mut self, place: Place) {
        if self.ready && self.place.as_ref() != Some(&place) {
            self.run(&format!("showElement({:?}, {})", place.path, place.before));
            self.place = Some(place);
        }
    }

    /// Has the page be loaded again.
    pub fn forget(&mut self) {
        self.shown = None;
    }

    /// Notes that an element is in sight already.
    pub fn has_shown(&mut self, place: Place) {
        self.place = Some(place);
    }

    /// Keeps the place in the window; [`Preview::arrange`] puts the page there.
    pub fn place(&self, ui: &mut Ui) {
        ui.add(EmbeddedView::new(self.id).above());
    }
}

#[cfg(any(windows, target_os = "macos"))]
impl Preview {
    /// Loads `path`, whose files [`Preview::pages`] already has, at `mark`.
    /// Without one, the same chapter keeps its place in the page.
    pub fn load(
        &mut self,
        ctx: &Context,
        window: &eframe::EmbeddedViews,
        path: &str,
        mark: &str,
        revision: u64,
    ) -> Result<(), String> {
        let again = self.shows(path) && mark.is_empty();
        self.shown = Some(Shown { path: path.to_string(), revision });
        (self.ready, self.place) = (false, None);
        self.view.load(ctx, window, &self.pages, path, mark, again)
    }

    pub fn events(&mut self) -> Vec<Event> {
        let mut events = Vec::new();
        for message in self.view.messages() {
            match message {
                Message::Ready => self.ready = true,
                Message::Event(event) => events.push(event),
            }
        }
        events
    }

    fn run(&self, script: &str) {
        self.view.run(script);
    }

    /// Gives the keyboard back to the window.
    pub fn leave(&self) {
        self.view.leave();
    }

    /// Gives the keyboard to the page.
    pub fn enter(&self) {
        self.view.enter();
    }

    /// Opens the tools of the web view, to see what the page is made of.
    pub fn inspect(&self) {
        self.view.inspect();
    }

    /// Has the user see the dialog to print the page, if it is there already.
    pub fn print(&self) -> bool {
        self.ready && self.view.print()
    }

    pub fn zoom(&mut self, zoom: f32) {
        self.view.zoom(zoom);
    }

    /// Moves the page to where this pass kept its place, or hides it when it
    /// has none or the interface needs what is there.
    pub fn arrange(&self, ctx: &Context, output: &FullOutput) {
        let views = &output.platform_output.embedded_views;
        let place = views.iter().find(|view| view.id == self.id);
        // A question takes the clicks of the whole window, not only where it is.
        let free = place
            .filter(|place| place.egui_paint_areas.is_empty() && place.egui_input_areas.is_empty());
        self.view.arrange(free.map(|place| place.visible * ctx.zoom_factor()));
    }
}

#[cfg(not(any(windows, target_os = "macos")))]
impl Preview {
    pub fn load(
        &mut self,
        _: &Context,
        _: &eframe::EmbeddedViews,
        path: &str,
        _: &str,
        revision: u64,
    ) -> Result<(), String> {
        self.shown = Some(Shown { path: path.to_string(), revision });
        Err("not on this system yet".into())
    }

    pub fn events(&self) -> Vec<Event> {
        Vec::new()
    }

    fn run(&self, _: &str) {}

    pub fn leave(&self) {}

    pub fn enter(&self) {}

    pub fn inspect(&self) {}

    pub fn print(&self) -> bool {
        self.ready
    }

    pub fn zoom(&mut self, _: f32) {}

    pub fn arrange(&self, _: &Context, _: &FullOutput) {}
}

#[cfg(any(windows, target_os = "macos"))]
mod web {
    use std::borrow::Cow;
    use std::cell::Cell;
    use std::hash::{BuildHasher, RandomState};
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::sync::{Arc, Mutex, PoisonError};

    use eframe::egui::{Context, Rect};
    use wry::dpi::{LogicalPosition, LogicalSize};
    use wry::http::{Request, Response, StatusCode, header};
    use wry::{NewWindowResponse, WebContext, WebView, WebViewBuilder};

    use super::{Dress, Event, Message};
    use crate::pages::{self, Link, Pages};

    pub struct View {
        dress: Dress,
        page: Option<WebView>,
        /// Lives as long as the page does.
        context: Option<WebContext>,
        /// The chapter the page may show, for a link to another to open it in
        /// the editor instead.
        current: Arc<Mutex<String>>,
        place: Cell<Option<Rect>>,
        zoom: f32,
        sender: Sender<Message>,
        receiver: Receiver<Message>,
    }

    impl Default for View {
        fn default() -> View {
            let (sender, receiver) = channel();
            View {
                dress: Dress::default(),
                page: None,
                context: None,
                current: Arc::default(),
                place: Cell::new(None),
                zoom: 1.0,
                sender,
                receiver,
            }
        }
    }

    impl View {
        pub fn wearing(dress: Dress) -> View {
            View { dress, ..View::default() }
        }

        pub fn load(
            &mut self,
            ctx: &Context,
            window: &eframe::EmbeddedViews,
            pages: &Pages,
            path: &str,
            mark: &str,
            again: bool,
        ) -> Result<(), String> {
            *self.current.lock().unwrap_or_else(PoisonError::into_inner) = path.to_string();
            let address = pages::address(path, mark);
            let done = match &self.page {
                Some(page) if again => page.reload(),
                Some(page) => page.load_url(&address),
                None => self.create(ctx, window, pages, &address),
            };
            done.map_err(|error| error.to_string())
        }

        fn create(
            &mut self,
            ctx: &Context,
            window: &eframe::EmbeddedViews,
            pages: &Pages,
            address: &str,
        ) -> wry::Result<()> {
            // Beside the program is where the web view would keep its cache.
            let folder = eframe::storage_dir(crate::NAME).map(|folder| folder.join("preview"));
            let context = self.context.insert(WebContext::new(folder));
            let tell = |ctx: &Context, sender: &Sender<Message>| {
                let (ctx, sender) = (ctx.clone(), sender.clone());
                move |message| {
                    // The window that would listen is gone when this fails.
                    let _ = sender.send(message);
                    ctx.request_repaint();
                }
            };
            let (follow, follow_new, script) =
                (tell(ctx, &self.sender), tell(ctx, &self.sender), tell(ctx, &self.sender));
            let (pages, current) = (pages.clone(), self.current.clone());
            let policy = self.dress.policy.clone();
            // Nobody can guess what the hashes of this run begin with.
            let secret = format!("{:x} ", RandomState::new().hash_one(address));
            let script_of_page = self.dress.script(&secret);
            let back = if self.dress.is_dark { 30 } else { 255 };
            let page = WebViewBuilder::new_with_web_context(context)
                .with_custom_protocol("book".into(), move |_, request| {
                    answer(&pages, &policy, &request)
                })
                .with_initialization_script(script_of_page)
                .with_ipc_handler(move |request| {
                    if let Some(message) = Message::read(&secret, request.body()) {
                        script(message);
                    }
                })
                .with_navigation_handler(move |address| {
                    let link = pages::link(&address);
                    let current = current.lock().unwrap_or_else(PoisonError::into_inner);
                    let stays = matches!(&link, Link::File(path, _) if *path == *current);
                    if !stays && address != "about:blank" {
                        follow(Message::Event(Event::Follow(link)));
                    }
                    stays
                })
                .with_new_window_req_handler(move |address, _| {
                    follow_new(Message::Event(Event::Follow(pages::link(&address))));
                    NewWindowResponse::Deny
                })
                .with_download_started_handler(|_, _| false)
                .with_background_color((back, back, back, 255))
                .with_focused(false)
                .with_visible(false)
                .with_url(address)
                .build_as_child(window)?;
            self.place.set(None);
            self.zoom = 1.0;
            self.page = Some(page);
            Ok(())
        }

        pub fn messages(&self) -> Vec<Message> {
            self.receiver.try_iter().collect()
        }

        pub fn run(&self, script: &str) {
            // A page that is not there has nothing to scroll.
            let _ = self.page.as_ref().map(|page| page.evaluate_script(script));
        }

        pub fn leave(&self) {
            let _ = self.page.as_ref().map(WebView::focus_parent);
        }

        pub fn enter(&self) {
            let _ = self.page.as_ref().map(WebView::focus);
        }

        pub fn inspect(&self) {
            // On macOS it would take what Apple keeps to itself.
            #[cfg(windows)]
            let _ = self.page.as_ref().map(WebView::open_devtools);
        }

        pub fn print(&self) -> bool {
            self.page.as_ref().is_some_and(|page| page.print().is_ok())
        }

        pub fn zoom(&mut self, zoom: f32) {
            if let Some(page) = self.page.as_ref().filter(|_| self.zoom != zoom)
                && page.zoom(zoom.into()).is_ok()
            {
                self.zoom = zoom;
            }
        }

        pub fn arrange(&self, place: Option<Rect>) {
            let Some(page) = &self.page else { return };
            if self.place.get() == place {
                return;
            }
            // A page that cannot be moved now is moved by the next change.
            if let Some(place) = place {
                let _ = page.set_bounds(wry::Rect {
                    position: LogicalPosition::new(place.min.x, place.min.y).into(),
                    size: LogicalSize::new(place.width(), place.height()).into(),
                });
            }
            let _ = page.set_visible(place.is_some());
            if place.is_none() {
                let _ = page.focus_parent();
            }
            self.place.set(place);
        }
    }

    fn answer(
        pages: &Pages,
        policy: &str,
        request: &Request<Vec<u8>>,
    ) -> Response<Cow<'static, [u8]>> {
        let file = pages.file(request.uri().path());
        let status = if file.is_some() { StatusCode::OK } else { StatusCode::NOT_FOUND };
        let (media_type, data) = file.map_or(("text/plain".into(), Vec::new()), |file| {
            (file.media_type, file.data.to_vec())
        });
        Response::builder()
            .status(status)
            .header(header::CONTENT_TYPE, media_type)
            .header(header::CONTENT_SECURITY_POLICY, policy)
            .header(header::CACHE_CONTROL, "no-store")
            .body(Cow::Owned(data))
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_page_says_is_understood() {
        let spot =
            |path: &[usize], node| Some(Message::Event(Event::Spot { path: path.to_vec(), node }));
        assert_eq!(Message::read("x ", "x spot 1.0.12 2 15"), spot(&[1, 0, 12], Some((2, 15))));
        assert_eq!(Message::read("x ", "x spot 1"), spot(&[1], None));
        assert_eq!(Message::read("x ", "x spot "), spot(&[], None));
        assert_eq!(Message::read("x ", "x spot x"), None);
        assert_eq!(
            Message::read("x ", "x mark a b"),
            Some(Message::Event(Event::Mark("a b".into())))
        );
        assert_eq!(Message::read("x ", "x ready"), Some(Message::Ready));
        assert_eq!(Message::read("x ", "x other"), None);
        let keys = Some(Message::Event(Event::Keys("Ctrl+ ".into())));
        assert_eq!(Message::read("x ", "x keys Ctrl+ "), keys);
        // A script of the book does not know the secret.
        assert_eq!(Message::read("x ", "ready"), None);
    }

    #[test]
    fn nothing_of_the_dress_breaks_the_script() {
        let dress = Dress {
            style: "p{font-family:\"d'é\"}".into(),
            keys: vec!["Ctrl+\\".into(), "F3".into()],
            ..Dress::default()
        };
        let script = dress.script("s ");
        assert!(script.contains("'s\\u0020'"), "{script}");
        for name in ["$SECRET", "$STYLE", "$SHEET", "$KEYS"] {
            assert!(!script.contains(name), "{name}");
        }
        assert!(script.contains("['Ctrl\\u002b\\u005c','F3']"), "{script}");
        assert!(script.contains("d\\u0027\\u00e9\\u0022"), "{script}");
    }
}
