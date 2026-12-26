//! The page of a chapter, drawn by the system's web view inside the window.

use eframe::egui::{Context, EmbeddedView, FullOutput, Id, Ui};

use studio_book::markup::Place;

use crate::pages::{Link, Pages};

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
    /// Ctrl+S and Ctrl+F, which the web view receives when the page has the
    /// keyboard.
    Save,
    Find,
}

/// What the script of the page says.
#[derive(Debug, PartialEq)]
enum Message {
    /// The page is there to be scrolled.
    Ready,
    Event(Event),
}

impl Message {
    fn read(text: &str) -> Option<Message> {
        let (name, rest) = text.split_once(' ').unwrap_or((text, ""));
        Some(Message::Event(match name {
            "ready" => return Some(Message::Ready),
            "save" => Event::Save,
            "find" => Event::Find,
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

pub struct Preview {
    pub pages: Pages,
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

    pub fn arrange(&self, _: &Context, _: &FullOutput) {}
}

#[cfg(any(windows, target_os = "macos"))]
mod web {
    use std::borrow::Cow;
    use std::cell::Cell;
    use std::sync::mpsc::{Receiver, Sender, channel};
    use std::sync::{Arc, Mutex, PoisonError};

    use eframe::egui::{Context, Rect};
    use wry::dpi::{LogicalPosition, LogicalSize};
    use wry::http::{Request, Response, StatusCode, header};
    use wry::{NewWindowResponse, WebContext, WebView, WebViewBuilder};

    use super::{Event, Message, SCRIPT};
    use crate::pages::{self, Link, Pages};

    pub struct View {
        page: Option<WebView>,
        /// Lives as long as the page does.
        context: Option<WebContext>,
        /// The chapter the page may show, for a link to another to open it in
        /// the editor instead.
        current: Arc<Mutex<String>>,
        place: Cell<Option<Rect>>,
        sender: Sender<Message>,
        receiver: Receiver<Message>,
    }

    impl Default for View {
        fn default() -> View {
            let (sender, receiver) = channel();
            View {
                page: None,
                context: None,
                current: Arc::default(),
                place: Cell::new(None),
                sender,
                receiver,
            }
        }
    }

    impl View {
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
            let page = WebViewBuilder::new_with_web_context(context)
                .with_custom_protocol("book".into(), move |_, request| answer(&pages, &request))
                .with_initialization_script(SCRIPT)
                .with_ipc_handler(move |request| {
                    if let Some(message) = Message::read(request.body()) {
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
                .with_background_color((255, 255, 255, 255))
                .with_focused(false)
                .with_visible(false)
                .with_url(address)
                .build_as_child(window)?;
            self.place.set(None);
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

    fn answer(pages: &Pages, request: &Request<Vec<u8>>) -> Response<Cow<'static, [u8]>> {
        let file = pages.file(request.uri().path());
        let status = if file.is_some() { StatusCode::OK } else { StatusCode::NOT_FOUND };
        let (media_type, data) = file.map_or(("text/plain".into(), Vec::new()), |file| {
            (file.media_type, file.data.to_vec())
        });
        Response::builder()
            .status(status)
            .header(header::CONTENT_TYPE, media_type)
            .header(header::CONTENT_SECURITY_POLICY, pages::POLICY)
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
        assert_eq!(Message::read("spot 1.0.12 2 15"), spot(&[1, 0, 12], Some((2, 15))));
        assert_eq!(Message::read("spot 1"), spot(&[1], None));
        assert_eq!(Message::read("spot "), spot(&[], None));
        assert_eq!(Message::read("spot x"), None);
        assert_eq!(Message::read("mark a b"), Some(Message::Event(Event::Mark("a b".into()))));
        assert_eq!(Message::read("ready"), Some(Message::Ready));
        assert_eq!(Message::read("other"), None);
    }
}
