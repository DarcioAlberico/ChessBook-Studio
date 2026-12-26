//! ChessBook Studio, the editor: the window and what its commands do.
//!
//! Copyright (C) 2026 ChessBook Studio contributors.
//! Licensed under the GNU General Public License v3 or later.

mod editor;
mod highlight;
pub mod lang;
mod pages;
mod preview;
mod tab;

use std::path::{Path, PathBuf};
use std::time::Duration;

use eframe::egui::{
    Align, Button, CentralPanel, CollapsingHeader, Context, FullOutput, Id, Key, KeyboardShortcut,
    Layout, MenuBar, Modal, Modifiers, Panel, ScrollArea, Ui, ViewportCommand,
    containers::menu::MenuButton,
};
use studio_book::{Book, Kind, OpenError};

use lang::Words;
use pages::Link;
use preview::{Event, Preview};
use tab::Tab;

pub const NAME: &str = "ChessBook Studio";

const OPEN: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::O);
const SAVE: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::S);
const SAVE_AS: KeyboardShortcut =
    KeyboardShortcut::new(Modifiers::COMMAND.plus(Modifiers::SHIFT), Key::S);
const CLOSE_TAB: KeyboardShortcut = KeyboardShortcut::new(Modifiers::COMMAND, Key::W);

/// How long the user stops typing before the page is drawn again.
const PAUSE: Duration = Duration::from_millis(400);

pub struct Studio {
    pub words: Words,
    /// Asks for the file to open or, given the present one, to save as.
    pub ask: Box<Asking>,
    open: Option<Open>,
    /// How many books were opened so far.
    shelf: u64,
    hidden_files: bool,
    hidden_page: bool,
    preview: Preview,
    question: Option<Question>,
    status: String,
    /// What the window is called now.
    title: String,
    leaving: bool,
}

/// Shows a file dialog and gives what the user picked.
pub type Asking = dyn Fn(&Words, Ask) -> Option<PathBuf>;

pub enum Ask<'a> {
    Open,
    SaveAs(&'a Path),
}

struct Open {
    book: Book,
    path: PathBuf,
    tabs: Vec<Tab>,
    active: usize,
    /// The chapter or drawing last looked at, which the page keeps while a
    /// style sheet is edited.
    page: Option<String>,
    /// Where in the page a link that was followed leads.
    mark: String,
    /// When the text last changed, in the clock of the interface.
    changed_at: f64,
}

enum Question {
    /// Something to read and close.
    Notice(String),
    /// Whether to save before doing something.
    Unsaved(Next),
}

#[derive(Clone)]
enum Next {
    Open(PathBuf),
    Exit,
}

#[derive(Clone, Copy, PartialEq)]
enum Command {
    Open,
    Save,
    SaveAs,
    CloseTab,
    Exit,
}

impl Default for Studio {
    fn default() -> Studio {
        Studio {
            words: Words::system(),
            ask: Box::new(ask),
            open: None,
            shelf: 0,
            hidden_files: false,
            hidden_page: false,
            preview: Preview::default(),
            question: None,
            status: String::new(),
            title: String::new(),
            leaving: false,
        }
    }
}

fn ask(words: &Words, ask: Ask) -> Option<PathBuf> {
    let dialog = rfd::FileDialog::new().add_filter("EPUB", &["epub"]);
    match ask {
        Ask::Open => dialog.set_title(words.get("Open File")).pick_file(),
        Ask::SaveAs(present) => dialog
            .set_title(words.get("Save As"))
            .set_directory(present.parent().unwrap_or(Path::new("")))
            .set_file_name(present.file_name().unwrap_or_default().to_string_lossy())
            .save_file(),
    }
}

impl eframe::App for Studio {
    fn logic(&mut self, ctx: &Context, _: &mut eframe::Frame) {
        self.mind_closing(ctx);
    }

    fn ui(&mut self, ui: &mut Ui, frame: &mut eframe::Frame) {
        self.show(ui);
        self.refresh_page(ui.ctx(), frame.embedded_views());
    }

    fn output_hook(&mut self, ctx: &Context, output: &mut FullOutput) {
        self.preview.arrange(ctx, output);
    }
}

impl Studio {
    pub fn book(&self) -> Option<&Book> {
        self.open.as_ref().map(|open| &open.book)
    }

    /// Opens a book in place of the present one, whose changes are lost.
    pub fn open(&mut self, path: &Path) {
        let notice = match Book::open(path) {
            Ok(book) => {
                let notice = book.problem().map(str::to_string);
                self.shelf += 1;
                self.preview = Preview::default();
                self.status.clear();
                self.open = Some(Open {
                    book,
                    path: path.to_path_buf(),
                    tabs: Vec::new(),
                    active: 0,
                    page: None,
                    mark: String::new(),
                    changed_at: 0.0,
                });
                notice
            }
            Err(OpenError::Protected) => Some(
                self.words
                    .get(
                        "The creator of this file has encrypted it with DRM. \
                         Sigil cannot open such files.",
                    )
                    .replace("Sigil", NAME),
            ),
            Err(OpenError::Unreadable(reason)) => {
                let reason = format!("{}\n{reason}", path.display());
                Some(self.words.with("Cannot open EPUB: %1", &reason))
            }
        };
        self.question = notice.map(Question::Notice);
    }

    /// Whether the book is now on disk as it is here.
    fn save(&mut self, path: Option<PathBuf>) -> bool {
        let Some(open) = &mut self.open else { return true };
        let path = path.unwrap_or_else(|| open.path.clone());
        match open.book.save(&path) {
            Ok(()) => {
                self.status = self.words.with("Saved: %1", &path.display().to_string());
                open.path = path;
                true
            }
            Err(reason) => {
                let reason = self.words.with("Cannot save EPUB: %1", &reason);
                self.question = Some(Question::Notice(reason));
                false
            }
        }
    }

    fn run(&mut self, ctx: &Context, command: Command) {
        match command {
            Command::Open => {
                if let Some(path) = (self.ask)(&self.words, Ask::Open) {
                    self.go_on(ctx, Next::Open(path));
                }
            }
            Command::Save => {
                self.save(None);
            }
            Command::SaveAs => {
                let Some(open) = &self.open else { return };
                if let Some(path) = (self.ask)(&self.words, Ask::SaveAs(&open.path)) {
                    self.save(Some(path));
                }
            }
            Command::CloseTab => {
                if let Some(open) = &mut self.open {
                    open.close(open.active);
                }
            }
            Command::Exit => self.go_on(ctx, Next::Exit),
        }
    }

    /// Does what would lose the changes of the present book, asking first if
    /// there are any.
    fn go_on(&mut self, ctx: &Context, next: Next) {
        if self.book().is_some_and(Book::is_modified) {
            self.question = Some(Question::Unsaved(next));
        } else {
            self.go(ctx, next);
        }
    }

    fn go(&mut self, ctx: &Context, next: Next) {
        match next {
            Next::Open(path) => self.open(&path),
            Next::Exit => {
                self.leaving = true;
                ctx.send_viewport_cmd(ViewportCommand::Close);
            }
        }
    }

    /// Asks about unsaved changes when the window is told to close. A minimized
    /// window is told so too, and nothing is drawn in one: this is not to wait
    /// for [`Studio::show`].
    pub fn mind_closing(&mut self, ctx: &Context) {
        let closing = ctx.input(|input| input.viewport().close_requested()) && !self.leaving;
        if closing && self.book().is_some_and(Book::is_modified) {
            self.question = Some(Question::Unsaved(Next::Exit));
            for command in [
                ViewportCommand::CancelClose,
                ViewportCommand::Minimized(false),
                ViewportCommand::Focus,
            ] {
                ctx.send_viewport_cmd(command);
            }
        }
    }

    /// The whole window but the page, which needs the real one.
    pub fn show(&mut self, ui: &mut Ui) {
        let ctx = ui.ctx().clone();
        let mut command = None;
        if self.question.is_none() {
            // The longer first, for the shorter would take it too.
            let shortcuts = [
                (SAVE_AS, Command::SaveAs),
                (SAVE, Command::Save),
                (OPEN, Command::Open),
                (CLOSE_TAB, Command::CloseTab),
            ];
            command = shortcuts
                .into_iter()
                .find(|(keys, _)| ctx.input_mut(|input| input.consume_shortcut(keys)))
                .map(|(_, command)| command);
            let dropped = ctx.input(|input| {
                input.raw.dropped_files.first().map(|file| file.path().to_path_buf())
            });
            if let Some(path) = dropped {
                self.go_on(&ctx, Next::Open(path));
            }
        }
        for event in self.preview.events() {
            match event {
                Event::Save => command = Some(Command::Save),
                Event::Follow(link) => self.follow(ui, link),
            }
        }

        Panel::top("menu").show(ui, |ui| command = self.menu(ui).or(command));
        Panel::bottom("status").show(ui, |ui| self.status_line(ui));
        if !self.hidden_files && self.open.is_some() {
            Panel::left("files").default_size(260.0).show(ui, |ui| self.files(ui));
        }
        if !self.hidden_page && self.open.is_some() {
            let half = ui.available_width() / 2.0;
            Panel::right("page").default_size(half).show(ui, |ui| self.page(ui));
        }
        CentralPanel::default().show(ui, |ui| self.source(ui));
        self.ask_question(&ctx);

        if let Some(command) = command {
            self.run(&ctx, command);
        }
        let title = self.present_title();
        if self.title != title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    fn present_title(&self) -> String {
        let Some(open) = &self.open else { return NAME.into() };
        let name = open.path.file_name().unwrap_or_default().to_string_lossy();
        let mark = if open.book.is_modified() { "*" } else { "" };
        format!("{name}{mark} - {NAME}")
    }

    fn menu(&mut self, ui: &mut Ui) -> Option<Command> {
        let mut chosen = None;
        let has_book = self.open.is_some();
        let words = &self.words;
        MenuBar::new().ui(ui, |ui| {
            MenuButton::new(words.get("File")).ui(ui, |ui| {
                let entries = [
                    ("Open...", Some(OPEN), Command::Open, true),
                    ("Save", Some(SAVE), Command::Save, has_book),
                    ("Save As...", Some(SAVE_AS), Command::SaveAs, has_book),
                    ("Close Tab", Some(CLOSE_TAB), Command::CloseTab, has_book),
                    ("Exit", None, Command::Exit, true),
                ];
                for (label, keys, command, enabled) in entries {
                    let keys = keys.map(|keys| ui.ctx().format_shortcut(&keys));
                    let button =
                        Button::new(words.get(label)).shortcut_text(keys.unwrap_or_default());
                    if ui.add_enabled(enabled, button).clicked() {
                        chosen = Some(command);
                    }
                }
            });
            MenuButton::new(words.get("View")).ui(ui, |ui| {
                for (label, hidden) in
                    [("Book Browser", &mut self.hidden_files), ("Preview", &mut self.hidden_page)]
                {
                    let mut shown = !*hidden;
                    if ui.checkbox(&mut shown, words.get(label)).changed() {
                        *hidden = !shown;
                    }
                }
            });
        });
        chosen
    }

    fn status_line(&self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            let problem = self.book().and_then(Book::problem);
            match problem {
                Some(problem) => ui.colored_label(ui.visuals().error_fg_color, problem),
                None => ui.label(&self.status),
            };
            let place = self.open.as_ref().and_then(|open| open.tabs.get(open.active)?.place());
            if let Some(place) = place {
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    let line = self.words.with("Line %1, column %2", &place.line.to_string());
                    ui.label(line.replace("%2", &place.column.to_string()));
                });
            }
        });
    }

    fn files(&mut self, ui: &mut Ui) {
        let Some(open) = &mut self.open else { return };
        ui.strong(self.words.get("Book Browser"));
        ui.separator();
        let active = open.tabs.get(open.active).map(|tab| tab.path.clone());
        let mut chosen = None;
        ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            for (title, kinds) in GROUPS {
                let listing = open.book.listing();
                let files: Vec<&str> = listing
                    .iter()
                    .filter(|(kind, _)| kinds.contains(kind))
                    .flat_map(|(_, files)| files.iter().copied())
                    .collect();
                if files.is_empty() {
                    continue;
                }
                let heading = format!("{} ({})", self.words.get(title), files.len());
                let group = CollapsingHeader::new(heading)
                    .id_salt(title)
                    .default_open(kinds.contains(&Kind::Chapter));
                group.show(ui, |ui| {
                    for path in files {
                        let is_active = active.as_deref() == Some(path);
                        let name = studio_book::path::name(path);
                        if ui.selectable_label(is_active, name).on_hover_text(path).clicked() {
                            chosen = Some(path.to_string());
                        }
                    }
                });
            }
        });
        if let Some(path) = chosen {
            open.show_file(ui, &path, self.shelf);
        }
    }

    fn source(&mut self, ui: &mut Ui) {
        let Some(open) = &mut self.open else {
            ui.centered_and_justified(|ui| {
                ui.weak(self.words.get("Open a book to begin, or drop one here."))
            });
            return;
        };
        let (mut chosen, mut closed) = (None, None);
        ScrollArea::horizontal().id_salt("tabs").show(ui, |ui| {
            ui.horizontal(|ui| {
                for (index, tab) in open.tabs.iter().enumerate() {
                    let name = studio_book::path::name(&tab.path);
                    let label =
                        ui.selectable_label(index == open.active, name).on_hover_text(&tab.path);
                    if label.clicked() {
                        chosen = Some(index);
                    }
                    let close = ui.small_button("×").on_hover_text(self.words.get("Close Tab"));
                    if close.clicked() || label.middle_clicked() {
                        closed = Some(index);
                    }
                }
            });
        });
        ui.separator();
        if let Some(index) = chosen {
            open.active = index;
        }
        if let Some(index) = closed {
            open.close(index);
        }
        let Some(tab) = open.tabs.get_mut(open.active) else { return };
        if matches!(open.book.kind(&tab.path), Kind::Chapter | Kind::Drawing) {
            open.page = Some(tab.path.clone());
        }
        if tab.show(ui, &self.words) {
            open.changed_at = ui.input(|input| input.time);
            open.book.set_text(&tab.path, tab.text());
        }
    }

    fn page(&self, ui: &mut Ui) {
        ui.strong(self.words.get("Preview"));
        ui.separator();
        if self.open.as_ref().is_some_and(|open| open.page.is_some()) {
            self.preview.place(ui);
        } else {
            ui.centered_and_justified(|ui| {
                ui.weak(self.words.get("Open a chapter to see its page."))
            });
        }
    }

    /// Has the page show the present chapter as it is, once the user pauses.
    fn refresh_page(&mut self, ctx: &Context, window: &eframe::EmbeddedViews) {
        let Some(open) = &mut self.open else { return };
        let Some(path) = &open.page else { return };
        let revision = open.book.revision();
        if self.hidden_page || !self.preview.is_behind(path, revision) {
            return;
        }
        let since = ctx.input(|input| input.time) - open.changed_at;
        let left = PAUSE.as_secs_f64() - since;
        if left > 0.0 && self.preview.shows(path) {
            ctx.request_repaint_after_secs(left as f32);
            return;
        }
        self.preview.pages.update(&open.book);
        let mark = std::mem::take(&mut open.mark);
        if let Err(reason) = self.preview.load(ctx, window, path, &mark, revision) {
            self.status = self.words.with("The preview is not available: %1", &reason);
        }
    }

    fn follow(&mut self, ui: &Ui, link: Link) {
        let Some(open) = &mut self.open else { return };
        match link {
            Link::File(path, mark) if open.book.contains(&path) => {
                open.show_file(ui, &path, self.shelf);
                open.mark = mark;
                self.status.clear();
            }
            Link::File(path, _) => self.status = self.words.with("The book has no file %1", &path),
            Link::Outside(address) => {
                self.status = self.words.with("Link outside the book: %1", &address);
            }
        }
    }

    fn ask_question(&mut self, ctx: &Context) {
        let Some(question) = &self.question else { return };
        let text = match question {
            Question::Notice(text) => text.as_str(),
            Question::Unsaved(_) => {
                self.words.get("The document has been modified.\nDo you want to save your changes?")
            }
        };
        let buttons: &[&str] = match question {
            Question::Notice(_) => &["Close"],
            Question::Unsaved(_) => &["Save", "Don't Save", "Cancel"],
        };
        let mut pressed = None;
        let modal = Modal::new(Id::unique("question")).show(ctx, |ui| {
            ui.set_max_width(480.0);
            ui.label(text);
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                for &label in buttons {
                    if ui.button(self.words.get(label)).clicked() {
                        pressed = Some(label);
                    }
                }
            });
        });
        if pressed.is_none() && !modal.should_close() {
            return;
        }
        if let Some(Question::Unsaved(next)) = self.question.take()
            && (pressed == Some("Don't Save") || pressed == Some("Save") && self.save(None))
        {
            self.go(ctx, next);
        }
    }
}

/// The headings of the files, as in Sigil.
const GROUPS: [(&str, &[Kind]); 8] = [
    ("Text", &[Kind::Chapter]),
    ("Styles", &[Kind::Style]),
    ("Images", &[Kind::Image, Kind::Drawing]),
    ("Fonts", &[Kind::Font]),
    ("Audio", &[Kind::Audio]),
    ("Video", &[Kind::Video]),
    ("Scripts", &[Kind::Script]),
    ("Misc", &[Kind::Other, Kind::Package, Kind::Contents]),
];

impl Open {
    fn show_file(&mut self, ui: &Ui, path: &str, shelf: u64) {
        self.active = self.tabs.iter().position(|tab| tab.path == path).unwrap_or_else(|| {
            self.tabs.push(Tab::new(ui, &self.book, path, shelf));
            self.tabs.len() - 1
        });
    }

    fn close(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.tabs.remove(index);
            if self.active > index || self.active == self.tabs.len() {
                self.active = self.active.saturating_sub(1);
            }
        }
    }
}
