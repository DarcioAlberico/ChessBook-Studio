//! The Book Browser: the files of the book, which of them are selected, and what
//! is done to them.

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::path::PathBuf;

use eframe::egui::accesskit::Action;
use eframe::egui::collapsing_header::CollapsingState;
use eframe::egui::{
    Button, CollapsingHeader, Context, Id, Key, Modal, Modifiers, RichText, ScrollArea, Sense,
    TextEdit, Ui, text::CCursor, text_selection::CCursorRange,
};
use studio_book::{Book, Hiding, Kind, Refusal, check_folder, path, renamed};

use crate::dialogs::{Attach, Info, Meaning, Opened, Rename};
use crate::keys::Keys;
use crate::lang::Words;
use crate::open::Open;
use crate::prefs::Preferences;
use crate::{Ask, Command, Entry, Question, Studio, entry, plain, select_all_of, show_entries};

/// What is done to the selected files, or beside them.
#[derive(Clone, Copy, PartialEq)]
pub enum Act {
    AddBlank(Kind),
    AddExisting,
    AddCopy,
    Rename,
    Move,
    Up,
    Down,
    Sort,
    SelectAll,
    Hide(Option<Hiding>),
    Merge,
    /// Which style sheets or scripts the chapters have links to.
    Attach(Kind),
    Meaning,
    CoverImage,
    ViewImage,
    Info,
    Delete,
    /// New names made by an expression.
    RenameAll,
    /// Writes them out of the book.
    Export,
    /// Opens one in another program: one of the last ones, or one to be chosen.
    OpenWith(Option<usize>),
    ForgetPrograms,
}

const CTRL_SHIFT: Modifiers = crate::CTRL_SHIFT;
const CTRL_ALT: Modifiers = crate::CTRL_ALT;

pub const BOOK: [Entry; 22] = [
    plain("Add Blank HTML File", Command::Files(Act::AddBlank(Kind::Chapter))),
    plain("Add Blank Stylesheet", Command::Files(Act::AddBlank(Kind::Style))),
    plain("Add Blank Javascript", Command::Files(Act::AddBlank(Kind::Script))),
    plain("Add Blank SVG Image", Command::Files(Act::AddBlank(Kind::Drawing))),
    plain("Add Existing Files...", Command::Files(Act::AddExisting)),
    entry("Add Copy", Command::Files(Act::AddCopy), CTRL_SHIFT, Key::Y),
    entry("Rename...", Command::Files(Act::Rename), CTRL_ALT, Key::R),
    plain("RegEx Rename...", Command::Files(Act::RenameAll)),
    plain("Move...", Command::Files(Act::Move)),
    plain("Move Up", Command::Files(Act::Up)),
    plain("Move Down", Command::Files(Act::Down)),
    plain("Sort", Command::Files(Act::Sort)),
    plain("Select All", Command::Files(Act::SelectAll)),
    entry("Merge", Command::Files(Act::Merge), crate::CTRL, Key::M),
    plain("Link Stylesheets...", Command::Files(Act::Attach(Kind::Style))),
    plain("Link Javascripts...", Command::Files(Act::Attach(Kind::Script))),
    plain("Add Semantics...", Command::Files(Act::Meaning)),
    plain("Cover Image", Command::Files(Act::CoverImage)),
    plain("View Image...", Command::Files(Act::ViewImage)),
    plain("Get Info...", Command::Files(Act::Info)),
    plain("Save Files As...", Command::Files(Act::Export)),
    entry("Delete", Command::Files(Act::Delete), Modifiers::NONE, Key::Delete),
];

const HIDINGS: [(&str, Option<Hiding>); 3] = [
    ("None", None),
    ("Use Adobe's Method", Some(Hiding::Adobe)),
    ("Use IDPF's Method", Some(Hiding::Idpf)),
];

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

/// How many files a question names one by one.
const NAMED: usize = 10;

/// The chapters being dragged to another place.
struct Dragged(Vec<String>);

/// The question of a new name or folder.
pub struct Naming {
    files: Vec<String>,
    text: String,
    is_move: bool,
    refusal: Option<Refusal>,
    is_new: bool,
    /// Whether the user was writing, and goes back to it.
    from_text: bool,
}

/// Whether something can be done to `files`.
fn can(book: &Book, files: &[String], act: Act) -> bool {
    let all = |is_so: &dyn Fn(&str) -> bool| !files.is_empty() && files.iter().all(|it| is_so(it));
    let is_chapter = |path: &str| book.kind(path) == Kind::Chapter;
    match act {
        Act::AddBlank(Kind::Script) => book.package().is_epub3(),
        Act::AddBlank(_) | Act::AddExisting => true,
        Act::AddCopy => files.len() == 1 && all(&|it| is_chapter(it) || is_style(book, it)),
        Act::Rename | Act::RenameAll | Act::Move => all(&|it| !book.is_fixed(it)),
        Act::Delete => all(&|it| !book.is_fixed(it) && book.opf() != Some(it)),
        Act::Up | Act::Down => all(&|it| book.package().spine.iter().any(|entry| entry == it)),
        Act::Merge => can(book, files, Act::Up),
        Act::Meaning => all(&is_chapter),
        Act::Attach(kind) => all(&is_chapter) && book.paths().any(|it| book.kind(it) == kind),
        Act::ViewImage => {
            files.len() == 1 && all(&|it| matches!(book.kind(it), Kind::Image | Kind::Drawing))
        }
        Act::CoverImage => {
            can(book, files, Act::ViewImage) && book.package().item(&files[0]).is_some()
        }
        Act::Sort => files.len() > 1 && can(book, files, Act::Up),
        Act::SelectAll | Act::Export | Act::Info => !files.is_empty(),
        Act::OpenWith(_) | Act::ForgetPrograms => files.len() == 1,
        Act::Hide(_) => all(&|it| book.kind(it) == Kind::Font),
    }
}

fn is_style(book: &Book, path: &str) -> bool {
    book.kind(path) == Kind::Style
}

/// The entries of the menu of the files.
pub fn menu(
    ui: &mut Ui,
    words: &Words,
    keys: &Keys,
    preferences: &Preferences,
    open: &Open,
) -> Option<Command> {
    let (book, files) = (&open.book, open.selection());
    let mut chosen = show_entries(ui, words, keys, &BOOK, |command| match command {
        Command::Files(act) => can(book, &files, act),
        _ => true,
    });
    if let [file] = &files[..] {
        ui.menu_button(words.get("Open With"), |ui| {
            let programs = preferences.programs(book.kind(file));
            for (place, program) in programs.iter().enumerate() {
                let name = program.file_stem().unwrap_or_default().to_string_lossy();
                if ui.button(name).on_hover_text(program.display().to_string()).clicked() {
                    chosen = Some(Command::Files(Act::OpenWith(Some(place))));
                    ui.close();
                }
            }
            for (label, act) in [
                ("Other Application...", Act::OpenWith(None)),
                ("Clear Editor List", Act::ForgetPrograms),
            ] {
                let is_usable = act != Act::ForgetPrograms || !programs.is_empty();
                if ui.add_enabled(is_usable, Button::new(words.get(label))).clicked() {
                    chosen = Some(Command::Files(act));
                    ui.close();
                }
            }
        });
    }
    if can(book, &files, Act::Hide(None)) {
        let present = book.hiding(&files[0]);
        let is_shared = files.iter().all(|path| book.hiding(path) == present);
        ui.menu_button(words.get("Font Obfuscation"), |ui| {
            for (label, hiding) in HIDINGS {
                if ui.radio(is_shared && present == hiding, words.get(label)).clicked() {
                    chosen = Some(Command::Files(Act::Hide(hiding)));
                    ui.close();
                }
            }
        });
    }
    chosen
}

impl Studio {
    /// The panel.
    pub(crate) fn files(&mut self, ui: &mut Ui) -> Option<Command> {
        let open = self.open.as_mut()?;
        ui.strong(self.words.get("Book Browser"));
        ui.separator();
        let active = open.active_path().map(str::to_string);
        let is_revealing = std::mem::take(&mut open.reveals);
        let takes_keyboard = std::mem::take(&mut open.takes_keyboard);
        let (mut command, mut clicked, mut opened, mut dropped) = (None, None, None, None);
        ScrollArea::both().auto_shrink(false).show(ui, |ui| {
            let listing = open.book.listing();
            for (title, kinds) in GROUPS {
                let files: Vec<&str> = listing
                    .iter()
                    .filter(|(kind, _)| kinds.contains(kind))
                    .flat_map(|(_, files)| files.iter().copied())
                    .collect();
                if files.is_empty() {
                    continue;
                }
                let is_selected = |path: &str| open.selected.iter().any(|it| it == path);
                let heading = format!("{} ({})", self.words.get(title), files.len());
                let shows = is_revealing && files.iter().any(|path| is_selected(path));
                let group = CollapsingHeader::new(heading)
                    .id_salt(title)
                    .default_open(kinds.contains(&Kind::Chapter))
                    .open(shows.then_some(true));
                let group = group.show(ui, |ui| {
                    for path in files {
                        let shown =
                            if self.preferences.has_full_paths { path } else { path::name(path) };
                        let mut name = RichText::new(shown);
                        if active.as_deref() == Some(path) {
                            name = name.strong();
                        }
                        let row = Button::selectable(is_selected(path), name);
                        let is_chapter = kinds.contains(&Kind::Chapter);
                        let sense =
                            if is_chapter { Sense::click_and_drag() } else { Sense::click() };
                        let row = ui.add(row.sense(sense)).on_hover_text(path);
                        let modifiers = ui.input(|input| input.modifiers);
                        if row.clicked() {
                            row.request_focus();
                            clicked = Some((path.to_string(), modifiers));
                            if !modifiers.command && !modifiers.shift {
                                opened = Some(path.to_string());
                            }
                        }
                        if row.secondary_clicked() && !is_selected(path) {
                            clicked = Some((path.to_string(), Modifiers::NONE));
                        }
                        if row.has_focus()
                            && ui.input_mut(|it| it.consume_key(Modifiers::NONE, Key::Delete))
                        {
                            if !is_selected(path) {
                                clicked = Some((path.to_string(), Modifiers::NONE));
                            }
                            command = Some(Command::Files(Act::Delete));
                        }
                        if row.drag_started() {
                            let mut files = open.selection();
                            if !is_selected(path) {
                                clicked = Some((path.to_string(), Modifiers::NONE));
                                files = vec![path.to_string()];
                            }
                            files.retain(|path| open.book.kind(path) == Kind::Chapter);
                            row.dnd_set_drag_payload(Dragged(files));
                        }
                        if is_chapter && row.dnd_hover_payload::<Dragged>().is_some() {
                            let pointer = ui.input(|input| input.pointer.latest_pos());
                            let after = pointer.is_some_and(|it| it.y > row.rect.center().y);
                            let y = if after { row.rect.bottom() } else { row.rect.top() };
                            let stroke = ui.visuals().selection.stroke;
                            ui.painter().hline(row.rect.x_range(), y, stroke);
                            if let Some(dragged) = row.dnd_release_payload::<Dragged>() {
                                dropped = Some((dragged, path.to_string(), after));
                            }
                        }
                        if shows && open.selected.first().is_some_and(|it| it == path) {
                            row.scroll_to_me(None);
                            if takes_keyboard {
                                row.request_focus();
                            }
                        }
                        row.context_menu(|ui| {
                            command = menu(ui, &self.words, &self.keys, &self.preferences, open)
                                .or(command);
                        });
                    }
                });
                open_if_asked(ui, group.header_response.id);
            }
        });
        if let Some((path, modifiers)) = clicked {
            open.select(&path, modifiers);
        }
        if let Some(path) = opened {
            open.show_file(ui.ctx(), &path);
        }
        if let Some((dragged, target, after)) = dropped {
            let order = carried(&open.book.package().spine, &dragged.0, &target, after);
            self.reorder(ui.ctx(), &order);
        }
        command
    }

    pub(crate) fn manage(&mut self, ctx: &Context, act: Act) {
        let Some(open) = &mut self.open else { return };
        let files = open.selection();
        if !can(&open.book, &files, act) {
            return;
        }
        let spine = &open.book.package().spine;
        match act {
            Act::AddBlank(kind) => {
                let after = open.present_chapter();
                let is_epub3 = open.book.package().is_epub3();
                let text = self.blank_text(kind, is_epub3);
                self.add(ctx, |book| book.add_blank_as(kind, after.as_deref(), text.as_deref()));
            }
            Act::RenameAll => self.dialog = Some(Opened::new(Rename::new(files))),
            Act::Export => self.write_files(ctx, &files),
            Act::OpenWith(known) => self.open_with(ctx, &files[0], known),
            Act::ForgetPrograms => {
                let kind = open.book.kind(&files[0]);
                self.forget_programs(kind);
            }
            Act::AddCopy => self.add(ctx, |book| book.add_copy(&files[0])),
            Act::AddExisting => {
                let sources = (self.ask)(&self.words, Ask::Add);
                self.add_existing(ctx, sources);
            }
            Act::Rename | Act::Move => {
                let is_move = act == Act::Move;
                let text = if is_move {
                    path::folder(&files[0]).trim_end_matches('/').to_string()
                } else {
                    path::name(&files[0]).to_string()
                };
                let writer = open.editor().map(|editor| editor.id());
                let from_text = writer.is_some() && ctx.memory(|memory| memory.focused()) == writer;
                self.naming =
                    Some(Naming { files, text, is_move, refusal: None, is_new: true, from_text });
            }
            Act::Up => {
                let order = raised(spine.clone(), &files);
                self.reorder(ctx, &order);
            }
            Act::Down => {
                let mut order = raised(spine.iter().rev().cloned().collect(), &files);
                order.reverse();
                self.reorder(ctx, &order);
            }
            Act::Sort => self.question = Some(Question::Sort(sorted(spine, &files))),
            Act::SelectAll => open.select_alike(),
            Act::Hide(hiding) => {
                let done = open.change(ctx, &BTreeMap::new(), |book| {
                    files.iter().try_for_each(|path| book.hide(path, hiding))
                });
                self.explain(done);
            }
            Act::Merge => match open.book.to_merge(&files) {
                Ok(files) => {
                    let text = format!("{}\n{}", self.words.undoable(MERGE), list(&files));
                    self.question = Some(Question::Merge { files, text });
                }
                Err(refusal) => self.explain(Err(refusal)),
            },
            Act::Meaning => {
                self.dialog = Some(Opened::new(Meaning::new(&open.book, files)));
            }
            Act::Attach(kind) => {
                self.dialog = Some(Opened::new(Attach::new(&open.book, kind, files)));
            }
            Act::ViewImage => self.view_image(&files[0]),
            Act::Info => {
                let info = Info::new(&open.book, &self.speller, &self.words, &files);
                self.dialog = Some(Opened::new(info));
            }
            Act::CoverImage => {
                let done =
                    open.change(ctx, &BTreeMap::new(), |book| book.set_cover_image(&files[0]));
                if done.is_ok() {
                    self.status = self.words.with("Cover image: %1", path::name(&files[0]));
                }
                self.explain(done);
            }
            Act::Delete => self.ask_to_delete(files),
        }
    }

    pub(crate) fn ask_to_delete(&mut self, files: Vec<String>) {
        let Some(open) = &self.open else { return };
        if let refused @ Err(_) = open.book.check_removal(&files) {
            return self.explain(refused);
        }
        let mut text = self.words.undoable(DELETE);
        text.push_str(&list(&files));
        let linking = open.book.linking_to(&files);
        if !linking.is_empty() {
            text.push_str("\n\n");
            text.push_str(self.words.get("These files still have links to them:"));
            text.push_str(&list(&linking));
        }
        self.question = Some(Question::Delete { files, text });
    }

    /// Adds files from disk, asking first whether to replace the ones the book
    /// has.
    pub(crate) fn add_existing(&mut self, ctx: &Context, sources: Vec<PathBuf>) {
        let Some(open) = &self.open else { return };
        let present = open.book.replaceable(&sources);
        if present.is_empty() {
            self.import(ctx, &sources, true);
        } else {
            let text = format!("{}{}", self.words.get(REPLACE), list(&present));
            self.question = Some(Question::Replace { sources, text });
        }
    }

    pub(crate) fn import(&mut self, ctx: &Context, sources: &[PathBuf], replace: bool) {
        let Some(open) = &mut self.open else { return };
        if sources.is_empty() {
            return;
        }
        let after = open.present_chapter();
        let done = open
            .change(ctx, &BTreeMap::new(), |book| book.import(sources, after.as_deref(), replace));
        let done = done.map(|paths| {
            self.status = self.words.with("Files added: %1", &paths.len().to_string());
            let chapter = paths.iter().find(|path| open.book.kind(path) == Kind::Chapter);
            if let Some(chapter) = chapter {
                open.show_file(ctx, chapter);
            }
            open.reveal(paths);
        });
        self.explain(done);
    }

    fn add(&mut self, ctx: &Context, act: impl FnOnce(&mut Book) -> Result<String, Refusal>) {
        let Some(open) = &mut self.open else { return };
        let done = open.change(ctx, &BTreeMap::new(), act).map(|path| {
            open.show_file(ctx, &path);
            open.reveal(vec![path]);
        });
        self.explain(done);
    }

    pub(crate) fn delete(&mut self, ctx: &Context, files: &[String]) {
        let Some(open) = &mut self.open else { return };
        let next = open.next_to(files);
        let done = open.change(ctx, &BTreeMap::new(), |book| book.remove(files)).map(|()| {
            if open.selected.is_empty() {
                open.selected.extend(next);
            }
        });
        self.explain(done);
    }

    pub(crate) fn reorder(&mut self, ctx: &Context, order: &[String]) {
        let Some(open) = &mut self.open else { return };
        let done = open.change(ctx, &BTreeMap::new(), |book| book.reorder(order));
        self.explain(done);
    }

    /// Says why something was not done.
    fn explain(&mut self, done: Result<(), Refusal>) {
        if let Err(refusal) = done {
            self.question = Some(Question::Notice(self.refused(&refusal)));
        }
    }

    pub(crate) fn refused(&self, refusal: &Refusal) -> String {
        self.words.with(refusal.message(), &self.words.told(&refusal.value()))
    }

    pub(crate) fn ask_name(&mut self, ctx: &Context) {
        let Some(mut naming) = self.naming.take() else { return };
        let Some(open) = &mut self.open else { return };
        let words = &self.words;
        let (mut accepted, mut cancelled) = (false, false);
        let modal = Modal::new(Id::unique("naming")).show(ctx, |ui| {
            ui.set_width(420.0);
            ui.strong(words.get(if naming.is_move { "Move" } else { "Rename" }));
            ui.label(list(&naming.files).trim_start());
            ui.add_space(8.0);
            let label = ui.label(words.get(match (naming.is_move, naming.files.len()) {
                (true, _) => "Folder",
                (false, 1) => "Name",
                (false, _) => "Name of the first, which numbers the others",
            }));
            let id = Id::unique("new name");
            let field = TextEdit::singleline(&mut naming.text).id(id).desired_width(f32::INFINITY);
            let field = ui.add(field).labelled_by(label.id);
            if std::mem::take(&mut naming.is_new) {
                select_all_of(ctx, id, naming.text.chars().count());
                // The extension is seldom what is to change.
                if !naming.is_move
                    && let Some(dot) = naming.text.rfind('.').filter(|dot| *dot > 0)
                {
                    let end = naming.text[..dot].chars().count();
                    let range = CCursorRange::two(CCursor::new(0), CCursor::new(end));
                    crate::find::select_in(ctx, id, range);
                }
            }
            if field.changed() {
                naming.refusal = None;
            }
            accepted = field.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
            if naming.is_move {
                ScrollArea::vertical().max_height(140.0).show(ui, |ui| {
                    for folder in open.book.folders() {
                        let folder = folder.trim_end_matches('/');
                        let name =
                            if folder.is_empty() { words.get("(top of the book)") } else { folder };
                        if ui.selectable_label(naming.text == folder, name).clicked() {
                            naming.text = folder.to_string();
                            naming.refusal = None;
                        }
                    }
                });
            }
            if let Some(refusal) = &naming.refusal {
                let refusal = words.with(refusal.message(), &words.told(&refusal.value()));
                ui.colored_label(ui.visuals().error_fg_color, refusal);
            } else if !naming.text.is_ascii() {
                ui.weak(words.get("Some readers cannot open files with letters like these."));
            }
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                accepted |= ui.button(words.get("OK")).clicked();
                cancelled = ui.button(words.get("Cancel")).clicked();
            });
        });
        if accepted {
            let done = naming.moves().and_then(|moves| {
                open.change(ctx, &moves, |book| book.move_files(&moves))?;
                open.reveals = true;
                Ok(())
            });
            naming.refusal = done.err();
            // For another try.
            if naming.refusal.is_some() {
                ctx.memory_mut(|memory| memory.request_focus(Id::unique("new name")));
            }
        }
        if cancelled || modal.should_close() || accepted && naming.refusal.is_none() {
            self.back_to_text |= naming.from_text;
            ctx.request_repaint();
        } else {
            self.naming = Some(naming);
        }
    }
}

impl Naming {
    /// The new path of each file.
    fn moves(&self) -> Result<BTreeMap<String, String>, Refusal> {
        if !self.is_move {
            return Ok(renamed(&self.files, &self.text));
        }
        let folder = check_folder(&self.text)?;
        let to = |path: &String| (path.clone(), format!("{folder}{}", path::name(path)));
        Ok(self.files.iter().map(to).collect())
    }
}

/// Opens or closes a group for a screen reader, whose request egui leaves
/// unanswered.
pub(crate) fn open_if_asked(ui: &Ui, group: Id) {
    for (action, is_open) in [(Action::Expand, true), (Action::Collapse, false)] {
        if ui.input(|input| input.has_accesskit_action_request(group, action))
            && let Some(mut state) = CollapsingState::load(ui.ctx(), group)
        {
            state.set_open(is_open);
            state.store(ui.ctx());
            ui.ctx().request_repaint();
        }
    }
}

const DELETE: &str =
    "Are you sure you want to delete the files listed below?\nThis action cannot be reversed.";
const MERGE: &str =
    "Are you sure you want to merge the selected files?\nThis action cannot be reversed.";
const REPLACE: &str = "The book already has these files. Do you want to replace them?";

pub(crate) fn list(files: &[impl AsRef<str>]) -> String {
    let mut text: String =
        files.iter().take(NAMED).map(|path| format!("\n    {}", path.as_ref())).collect();
    if files.len() > NAMED {
        text.push_str(&format!("\n    … (+{})", files.len() - NAMED));
    }
    text
}

/// `order` with `files` beside `target`, or last when it is not there.
fn carried(order: &[String], files: &[String], target: &str, after: bool) -> Vec<String> {
    let is_carried = |path: &String| files.contains(path);
    if files.iter().any(|path| path == target) {
        return order.to_vec();
    }
    let mut new: Vec<String> = order.iter().filter(|path| !is_carried(path)).cloned().collect();
    let place = new.iter().position(|path| path == target);
    let place = place.map_or(new.len(), |place| place + usize::from(after));
    new.splice(place..place, files.iter().cloned());
    new
}

/// `order` with each of `files` one place earlier.
fn raised(mut order: Vec<String>, files: &[String]) -> Vec<String> {
    for place in 1..order.len() {
        if files.contains(&order[place]) && !files.contains(&order[place - 1]) {
            order.swap(place - 1, place);
        }
    }
    order
}

/// `order` with `files` by name in the places they have.
fn sorted(order: &[String], files: &[String]) -> Vec<String> {
    let mut by_name = files.to_vec();
    by_name.sort_by(|one, other| compare(one, other));
    let mut by_name = by_name.into_iter();
    let place = |path: &String| {
        if files.contains(path) { by_name.next() } else { None }.unwrap_or_else(|| path.clone())
    };
    order.iter().map(place).collect()
}

/// By name, where 10 comes after 9.
fn compare(one: &str, other: &str) -> Ordering {
    fn parts(path: &str) -> Vec<(String, u64)> {
        let mut parts = Vec::new();
        let mut rest = path;
        while !rest.is_empty() {
            let digits = rest.find(|letter: char| letter.is_ascii_digit()).unwrap_or(rest.len());
            let (text, after) = rest.split_at(digits);
            let end = after.find(|letter: char| !letter.is_ascii_digit()).unwrap_or(after.len());
            parts.push((text.to_lowercase(), after[..end].parse().unwrap_or(0)));
            rest = &after[end..];
        }
        parts
    }
    parts(one).cmp(&parts(other)).then_with(|| one.cmp(other))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(files: &str) -> Vec<String> {
        files.split_whitespace().map(str::to_string).collect()
    }

    #[test]
    fn chapters_are_carried_to_a_place_together() {
        let order = all("a b c d");
        assert_eq!(carried(&order, &all("a c"), "d", false), all("b a c d"));
        assert_eq!(carried(&order, &all("a c"), "d", true), all("b d a c"));
        assert_eq!(carried(&order, &all("d"), "a", false), all("d a b c"));
        assert_eq!(carried(&order, &all("a b"), "b", true), order);
        // One that was not in the order, and a place that is not.
        assert_eq!(carried(&order, &all("e"), "f", false), all("a b c d e"));
    }

    #[test]
    fn chapters_go_up_until_the_top() {
        assert_eq!(raised(all("a b c d"), &all("b d")), all("b a d c"));
        assert_eq!(raised(all("b a d c"), &all("b d")), all("b d a c"));
        assert_eq!(raised(all("b d a c"), &all("b d")), all("b d a c"));
    }

    #[test]
    fn chapters_are_sorted_as_people_count() {
        let order = all("c10 x c9 C1");
        assert_eq!(sorted(&order, &all("c10 c9 C1")), all("C1 x c9 c10"));
    }
}
