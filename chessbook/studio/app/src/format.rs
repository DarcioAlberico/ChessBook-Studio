//! The commands that format what is being written and put things in it, and the
//! ones that go where a tag leads.

use eframe::egui::{
    Button, Checkbox, Color32, Context, Key, KeyboardShortcut, Modifiers, Painter, Pos2, Rect,
    Response, RichText, Role, Sense, Stroke, Ui, WidgetInfo, pos2, vec2,
};
use studio_book::format::{self, Case, Edit, List, Pointer};
use studio_book::{Book, Kind, definition, path};

use crate::dialogs::{Anchor, Clips, Insert, Opened, Roles};
use crate::editor::Cursor;
use crate::keys::{self, Keys};
use crate::lang::Words;
use crate::open::Open;
use crate::pages::Link;
use crate::saved::Kept;
use crate::search::fill;
use crate::{
    CTRL, CTRL_ALT, CTRL_SHIFT, Command, Entry, SHELVES, Studio, entry, plain, show_entries,
};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Act {
    /// Makes the block this element.
    Block(&'static str),
    /// Puts the selection in this element, or takes it out.
    Toggle(&'static str),
    Align(&'static str),
    List(List),
    Indent,
    Outdent,
    Direction(Option<&'static str>),
    Strip,
    Unwrap,
    Case(Case),
    File,
    Characters,
    Id,
    Link,
    Close,
    /// Puts in the clip of a row of the list.
    Clip(usize),
    /// Or the one with a number, which the keys have.
    Numbered(usize),
    /// What is for who listens to the book: a clip, or what an element is for.
    Aria,
    Role,
    /// Goes where the tag at the cursor leads.
    Follow,
    /// Keeps the place of the cursor to go back to.
    Remember,
    Back,
}

const fn act(label: &'static str, act: Act) -> Entry {
    plain(label, Command::Format(act))
}

const fn key(label: &'static str, act: Act, modifiers: Modifiers, key: Key) -> Entry {
    entry(label, Command::Format(act), modifiers, key)
}

pub const HEADINGS: [Entry; 7] = [
    key("Heading 1", Act::Block("h1"), CTRL, Key::Num1),
    key("Heading 2", Act::Block("h2"), CTRL, Key::Num2),
    key("Heading 3", Act::Block("h3"), CTRL, Key::Num3),
    key("Heading 4", Act::Block("h4"), CTRL, Key::Num4),
    key("Heading 5", Act::Block("h5"), CTRL, Key::Num5),
    key("Heading 6", Act::Block("h6"), CTRL, Key::Num6),
    key("Normal", Act::Block("p"), CTRL, Key::Num7),
];

/// In groups, with a line between them in the menu.
pub const FORMAT: [&[Entry]; 5] = [
    &[
        key("Bold", Act::Toggle("b"), CTRL, Key::B),
        key("Italic", Act::Toggle("i"), CTRL, Key::I),
        key("Underline", Act::Toggle("u"), CTRL, Key::U),
        act("Strikethrough", Act::Toggle("del")),
        act("Subscript", Act::Toggle("sub")),
        act("Superscript", Act::Toggle("sup")),
    ],
    &[
        act("Align Left", Act::Align("left")),
        key("Center", Act::Align("center"), CTRL, Key::E),
        act("Align Right", Act::Align("right")),
        key("Justify", Act::Align("justify"), CTRL, Key::J),
    ],
    &[
        key("Bulleted List", Act::List(List::Bulleted), CTRL_SHIFT, Key::L),
        act("Numbered List", Act::List(List::Numbered)),
        // Sigil's keys for it mark a text here, as they do in Sigil's menu of
        // searches.
        act("Decrease Indent", Act::Outdent),
        key("Increase Indent", Act::Indent, CTRL_ALT, Key::M),
    ],
    &[
        act("Text Direction LTR", Act::Direction(Some("ltr"))),
        act("Text Direction RTL", Act::Direction(Some("rtl"))),
        act("Text Direction Default", Act::Direction(None)),
    ],
    &[key("Remove Formatting", Act::Strip, CTRL, Key::Space), act("Remove Tag Pair", Act::Unwrap)],
];

pub const CASES: [Entry; 4] = [
    key("Lowercase", Act::Case(Case::Lower), CTRL_ALT, Key::L),
    key("Uppercase", Act::Case(Case::Upper), CTRL_ALT, Key::U),
    act("Titlecase", Act::Case(Case::Title)),
    act("Capitalize", Act::Case(Case::Sentence)),
];

pub const INSERT: [Entry; 5] = [
    key("File...", Act::File, CTRL_SHIFT, Key::I),
    act("Special Character...", Act::Characters),
    act("ID...", Act::Id),
    act("Link...", Act::Link),
    key("Closing Tag", Act::Close, CTRL, Key::Period),
];

/// Only for a book of EPUB 3.
pub const LISTENED: [Entry; 2] = [act("Aria Clip...", Act::Aria), act("Role...", Act::Role)];

/// The first ones have keys.
macro_rules! clips {
    ($($number:literal $($key:ident)?),*) => {
        [$(Entry {
            label: concat!("Clip ", $number),
            command: Command::Format(Act::Numbered($number)),
            keys: clips!(@keys $($key)?),
        }),*]
    };
    (@keys) => { None };
    (@keys $key:ident) => { Some(KeyboardShortcut::new(CTRL_ALT, Key::$key)) };
}

#[rustfmt::skip]
pub const CLIPS: [Entry; 60] = clips![
    1 Num1, 2 Num2, 3 Num3, 4 Num4, 5 Num5, 6 Num6, 7 Num7, 8 Num8, 9 Num9, 10 Num0,
    11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26, 27, 28, 29, 30,
    31, 32, 33, 34, 35, 36, 37, 38, 39, 40, 41, 42, 43, 44, 45, 46, 47, 48,
    49, 50, 51, 52, 53, 54, 55, 56, 57, 58, 59, 60
];

pub const PLACES: [Entry; 3] = [
    key("Go To Link Or Style", Act::Follow, Modifiers::NONE, Key::F3),
    key("Bookmark Location", Act::Remember, CTRL_ALT, Key::B),
    key("Back", Act::Back, CTRL, Key::Backslash),
];

/// Every command here that may have keys.
const CLOSED: &str = "That cannot be done at this position.";
const NO_FILE: &str = "You cannot insert a file at this position.";
const NO_TAG: &str = "You must be in an opening HTML tag to use this feature.";

/// How the user has the formatting.
pub struct Manner {
    /// Whether what becomes a heading keeps its attributes.
    pub keeps_attributes: bool,
    pub hides_buttons: bool,
}

impl Default for Manner {
    fn default() -> Manner {
        Manner { keeps_attributes: true, hides_buttons: false }
    }
}

impl Studio {
    pub(crate) fn format_menu(&mut self, ui: &mut Ui, has_text: bool) -> Option<Command> {
        let (words, keys) = (&self.words, &self.keys);
        let mut chosen = None;
        ui.menu_button(words.get("Heading"), |ui| {
            chosen = show_entries(ui, words, keys, &HEADINGS, |_| has_text);
            ui.separator();
            let label = words.get("Preserve Existing Attributes");
            ui.checkbox(&mut self.manner.keeps_attributes, label);
        });
        for entries in FORMAT {
            chosen = show_entries(ui, words, keys, entries, |_| has_text).or(chosen);
            ui.separator();
        }
        ui.menu_button(words.get("Change Case"), |ui| {
            chosen = show_entries(ui, words, keys, &CASES, |_| has_text).or(chosen);
        });
        chosen
    }

    pub(crate) fn insert_menu(
        &mut self,
        ui: &mut Ui,
        has_text: bool,
        is_epub3: bool,
    ) -> Option<Command> {
        let (words, keys) = (&self.words, &self.keys);
        let mut chosen = show_entries(ui, words, keys, &INSERT, |_| has_text);
        chosen = show_entries(ui, words, keys, &LISTENED, |_| has_text && is_epub3).or(chosen);
        ui.separator();
        ui.menu_button(words.get("Clips"), |ui| {
            chosen = clips(ui, keys, &mut self.saved.clips, has_text).or(chosen);
        });
        show_entries(ui, words, keys, &SHELVES, |_| true).or(chosen)
    }

    /// The most used of the commands, a click away.
    pub(crate) fn format_buttons(&self, ui: &mut Ui) -> Option<Command> {
        let mut chosen = None;
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (place, entry) in HEADINGS.iter().enumerate() {
                let face = if place == 6 { "P".into() } else { format!("H{}", place + 1) };
                chosen = self.text_button(ui, entry, RichText::new(face)).or(chosen);
            }
            ui.separator();
            let faces = [
                RichText::new("B").strong(),
                RichText::new("I").italics(),
                RichText::new("U").underline(),
                RichText::new("S").strikethrough(),
                RichText::new("x₂"),
                RichText::new("x²"),
            ];
            for (entry, face) in FORMAT[0].iter().zip(faces) {
                chosen = self.text_button(ui, entry, face).or(chosen);
            }
            for entries in [FORMAT[1], FORMAT[2]] {
                ui.separator();
                for entry in entries {
                    let response = drawn_button(ui, entry);
                    chosen = self.told(response, entry).or(chosen);
                }
            }
            ui.separator();
            for (entry, face) in INSERT.iter().zip(["🖼", "Ω", "ID", "<a>", "</>"]) {
                chosen = self.text_button(ui, entry, RichText::new(face)).or(chosen);
            }
        });
        chosen
    }

    fn text_button(&self, ui: &mut Ui, entry: &Entry, face: RichText) -> Option<Command> {
        let button = Button::new(face).frame_when_inactive(false).min_size(vec2(SIDE, SIDE));
        self.told(ui.add(button), entry)
    }

    /// Has a button say what it does, and gives that if it was clicked.
    fn told(&self, button: Response, entry: &Entry) -> Option<Command> {
        let name = self.words.get(entry.label);
        let mut told = name.to_string();
        if let Some(keys) = self.keys.of(entry.command) {
            told += &format!(" ({})", keys::told(&button.ctx, keys));
        }
        let button = button.on_hover_text(told).accessible_name(name);
        button.clicked().then_some(entry.command)
    }

    pub(crate) fn format(&mut self, ctx: &Context, act: Act) {
        self.status.clear();
        match act {
            Act::Back => return self.go_back(ctx),
            Act::Follow => return self.follow_tag(ctx),
            Act::Characters => {
                self.shows_characters = true;
                return;
            }
            _ => {}
        }
        let Some(open) = &mut self.open else { return };
        let is_epub3 = open.book.package().is_epub3();
        let path = open.active_path().unwrap_or_default().to_string();
        let is_tagged = open.book.kind(&path) != Kind::Style;
        let Some(editor) = open.editor() else { return };
        let (text, cursor) = (editor.text(), editor.cursor());
        let selected = cursor.range();
        let refusal = match act {
            Act::Close => format::close(text, cursor.head).err(),
            _ => None,
        };
        let edit = match act {
            Act::Block(name) => format::block(text, selected, name, self.manner.keeps_attributes),
            Act::Toggle(name) => format::toggle(text, selected, name),
            Act::Align(side) => format::declare(text, selected, "text-align", side),
            Act::List(kind) => format::list(text, selected, kind),
            Act::Indent => format::indent_more(text, selected),
            Act::Outdent => format::indent_less(text, selected),
            Act::Direction(direction) if is_epub3 && is_tagged => {
                format::set(text, selected, "dir", direction)
            }
            Act::Direction(direction) => {
                format::declare(text, selected, "direction", direction.unwrap_or("inherit"))
            }
            Act::Strip => format::strip(text, selected),
            Act::Unwrap => format::unwrap(text, cursor.head),
            Act::Case(case) => format::change_case(text, selected, case),
            Act::Close => format::close(text, cursor.head).ok(),
            Act::Clip(place) => return self.paste_clip(ctx, |clips| clips.at(place)),
            Act::Numbered(number) => {
                return self.paste_clip(ctx, |clips| clips.numbered(number));
            }
            Act::File => {
                // Asked before the user chooses one for nothing.
                if format::insert(text, selected, "").is_none() {
                    self.status = self.words.get(NO_FILE).into();
                } else {
                    self.dialog = Some(Opened::new(Insert::new(&open.book)));
                }
                return;
            }
            Act::Id | Act::Link => {
                let key = if act == Act::Id { "id" } else { "href" };
                let present = format::named(text, selected.clone(), key);
                let is_new = present.is_none();
                // Any value would do to know whether there may be one.
                if is_new && format::name(text, selected, key, "a").is_none() {
                    self.status = self.words.get(Anchor::refusal(key)).into();
                } else {
                    let present = present.unwrap_or_default();
                    let anchor = Anchor::new(&open.book, &path, key, present);
                    self.dialog = Some(Opened::new(anchor));
                }
                return;
            }
            Act::Aria if is_epub3 => {
                if format::insert(text, selected, "").is_none() {
                    self.say("You cannot insert an aria clip at this position.");
                } else {
                    let selected = editor.selected().to_string();
                    let own = || self.words.clone();
                    let language = crate::spelling::language(&open.book);
                    let of_book = Words::known(&language).unwrap_or_else(own);
                    let dialog = Clips::new(&self.words, of_book, &selected);
                    self.dialog = Some(Opened::new(dialog));
                }
                return;
            }
            Act::Role if is_epub3 => {
                match format::opened(text, cursor.head) {
                    Some(tag) => {
                        let dialog = Roles::new(&self.words, tag);
                        self.dialog = Some(Opened::new(dialog));
                    }
                    None => self.say("You cannot insert an aria role at this position."),
                }
                return;
            }
            Act::Remember => {
                self.origins.push((path, cursor));
                self.status = self.words.get("Location bookmarked.").into();
                return;
            }
            Act::Back | Act::Follow | Act::Characters | Act::Aria | Act::Role => return,
        };
        self.make_edit(ctx, edit, refusal.unwrap_or(CLOSED));
    }

    /// Makes a change in the file being edited, or says in the status line why
    /// there is none.
    pub(crate) fn make_edit(&mut self, ctx: &Context, edit: Option<Edit>, refusal: &str) -> bool {
        let Some(editor) = self.open.as_mut().and_then(Open::editor) else { return false };
        ctx.memory_mut(|memory| memory.request_focus(editor.id()));
        let Some(Edit { range, new, selected }) = edit else {
            self.status = self.words.get(refusal).into();
            return false;
        };
        let cursor = Cursor { anchor: selected.start, head: selected.end };
        editor.replace_found(range, &new, cursor);
        true
    }

    /// Puts a text in the place of the selection.
    pub(crate) fn put_in(&mut self, ctx: &Context, new: &str) {
        let Some(editor) = self.open.as_mut().and_then(Open::editor) else { return };
        let range = editor.cursor().range();
        let after = range.start + new.len();
        let edit = Edit { range, new: new.into(), selected: after..after };
        self.make_edit(ctx, Some(edit), "");
    }

    pub(crate) fn paste_clip(
        &mut self,
        ctx: &Context,
        find: impl FnOnce(&mut Kept) -> Result<Option<(String, String)>, String>,
    ) {
        let (name, text) = match find(&mut self.saved.clips) {
            Ok(Some(clip)) => clip,
            Ok(None) => {
                self.status = self.words.get("There is no clip with this number.").into();
                return;
            }
            Err(problem) => {
                self.status = problem;
                return;
            }
        };
        let Some(editor) = self.open.as_mut().and_then(Open::editor) else { return };
        let new = fill(&text, editor.selected());
        self.put_in(ctx, &new);
        self.status = self.words.with("Pasted clip entry %1.", &name);
    }

    fn go_back(&mut self, ctx: &Context) {
        let Some(open) = &mut self.open else { return };
        while let Some((path, cursor)) = self.origins.pop() {
            if !open.book.contains(&path) {
                continue;
            }
            open.show_file(ctx, &path);
            if let Some(editor) = open.editor() {
                editor.go(cursor);
                ctx.memory_mut(|memory| memory.request_focus(editor.id()));
            }
            return;
        }
    }

    fn follow_tag(&mut self, ctx: &Context) {
        let Some(open) = &mut self.open else { return };
        let Some(path) = open.active_path().map(str::to_string) else { return };
        let Some(editor) = open.editor() else { return };
        let origin = (path.clone(), editor.cursor());
        let Some(pointer) = format::pointer(editor.text(), origin.1.head) else {
            self.status = self.words.get(NO_TAG).into();
            return;
        };
        match pointer {
            Pointer::Link(address) => self.follow(ctx, link(&path, &address)),
            Pointer::Style { element, class } => {
                let text = editor.text().to_string();
                let own = format::own_definition(&text, &element, &class);
                let place = own.map(|at| (path, at));
                let place = place
                    .or_else(|| outer_definition(&open.book, &origin.0, &text, &element, &class));
                if let Some((path, at)) = place {
                    open.show_file(ctx, &path);
                    if let Some(editor) = open.editor() {
                        editor.go(Cursor::at(at));
                    }
                } else {
                    let name =
                        if class.is_empty() { element } else { format!("{element}.{class}") };
                    let said = "No CSS style for %1 was found in the linked stylesheets.";
                    self.status = self.words.with(said, &name);
                }
            }
        }
        let Some(open) = &mut self.open else { return };
        let path = open.active_path().map(str::to_string);
        if let Some(editor) = open.editor() {
            ctx.memory_mut(|memory| memory.request_focus(editor.id()));
            if (path, editor.cursor()) != (Some(origin.0.clone()), origin.1) {
                self.origins.push(origin);
            }
        } else {
            // A picture has no cursor.
            self.origins.push(origin);
        }
    }
}

/// Where a link written in a file leads.
pub(crate) fn link(from: &str, address: &str) -> Link {
    let (file, mark) = address.split_once('#').unwrap_or((address, ""));
    let mark = path::decode(mark);
    if file.is_empty() {
        return Link::File(from.into(), mark);
    }
    match path::resolve(path::folder(from), file) {
        Some(file) => Link::File(file, mark),
        None => Link::Outside(address.into()),
    }
}

/// Where the sheets of a chapter say how an element looks. One that names what
/// is looked for is better than one that only comes near.
fn outer_definition(
    book: &Book,
    chapter: &str,
    text: &str,
    element: &str,
    class: &str,
) -> Option<(String, usize)> {
    let sheets: Vec<String> = book.sheets(chapter, text).collect();
    [false, true].into_iter().find_map(|is_loose| {
        sheets.iter().find_map(|sheet| {
            let css = book.text(sheet)?;
            Some((sheet.clone(), definition(&css, element, class, is_loose)?))
        })
    })
}

/// The clips under one another as their groups are.
fn clips(ui: &mut Ui, keys: &Keys, kept: &mut Kept, has_text: bool) -> Option<Command> {
    let rows = match kept.rows() {
        Ok(rows) => rows,
        Err(problem) => {
            ui.label(problem);
            return None;
        }
    };
    let mut number = 0;
    let numbers: Vec<Option<usize>> = rows
        .iter()
        .map(|row| {
            let is_numbered = row.depth == 0 && !row.item.is_group;
            number += usize::from(is_numbered);
            is_numbered.then_some(number)
        })
        .collect();
    branch_of_clips(ui, keys, rows, &numbers, 0..rows.len(), has_text)
}

fn branch_of_clips(
    ui: &mut Ui,
    keys: &Keys,
    rows: &crate::saved::Rows,
    numbers: &[Option<usize>],
    range: std::ops::Range<usize>,
    has_text: bool,
) -> Option<Command> {
    let mut chosen = None;
    let mut at = range.start;
    while at < range.end {
        let own = crate::outline::branch(rows, at);
        let item = &rows[at].item;
        if item.is_group {
            ui.menu_button(&item.name, |ui| {
                chosen =
                    branch_of_clips(ui, keys, rows, numbers, at + 1..own.end, has_text).or(chosen);
            });
        } else {
            let mut button = Button::new(&item.name);
            let own_keys =
                numbers[at].and_then(|number| keys.of(Command::Format(Act::Numbered(number))));
            if let Some(own) = own_keys {
                button = button.shortcut_text(keys::told(ui.ctx(), own));
            }
            let button = ui.add_enabled(has_text, button);
            if button.on_hover_text(&item.texts[0]).clicked() {
                chosen = Some(Command::Format(Act::Clip(at)));
                ui.close();
            }
        }
        at = own.end;
    }
    chosen
}

/// The side of the buttons.
const SIDE: f32 = 24.0;

/// A button for what no letter stands for.
fn drawn_button(ui: &mut Ui, entry: &Entry) -> Response {
    let (rect, response) = ui.allocate_exact_size(vec2(SIDE, SIDE), Sense::click());
    response.widget_info(|| WidgetInfo::labeled(Role::Button, true, entry.label));
    let visuals = ui.style().interact(&response);
    let painter = ui.painter();
    if response.hovered() || response.has_focus() {
        painter.rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);
    }
    if let Command::Format(act) = entry.command {
        draw(painter, rect.shrink(6.0), act, visuals.fg_stroke.color);
    }
    response
}

fn draw(painter: &Painter, rect: Rect, act: Act, colour: Color32) {
    let stroke = Stroke::new(1.5, colour);
    let line = |row: usize, from: f32, to: f32| {
        let y = rect.top() + rect.height() * row as f32 / 3.0;
        let x = |share: f32| rect.left() + rect.width() * share;
        painter.line_segment([pos2(x(from), y), pos2(x(to), y)], stroke);
    };
    let arrow = |points: [Pos2; 3]| {
        painter.line_segment([points[0], points[1]], stroke);
        painter.line_segment([points[1], points[2]], stroke);
    };
    // The share of the width that every other line has.
    const SHORT: f32 = 0.6;
    match act {
        Act::Align(side) => {
            for row in 0..4 {
                let length = if row % 2 == 0 || side == "justify" { 1.0 } else { SHORT };
                let start = match side {
                    "right" => 1.0 - length,
                    "center" => (1.0 - length) / 2.0,
                    _ => 0.0,
                };
                line(row, start, start + length);
            }
        }
        Act::List(kind) => {
            for row in [0, 1, 2, 3].into_iter().step_by(1 + usize::from(kind == List::Numbered)) {
                line(row, 0.35, 1.0);
            }
            for row in 0..4 {
                let y = rect.top() + rect.height() * row as f32 / 3.0;
                if kind == List::Bulleted {
                    painter.circle_filled(pos2(rect.left() + 1.0, y), 1.5, colour);
                }
            }
            if kind == List::Numbered {
                for (row, digit) in [(0, "1"), (2, "2")] {
                    let y = rect.top() + rect.height() * row as f32 / 3.0;
                    let font = eframe::egui::FontId::proportional(8.5);
                    let place = pos2(rect.left() + 1.0, y);
                    painter.text(place, eframe::egui::Align2::CENTER_CENTER, digit, font, colour);
                }
            }
        }
        _ => {
            line(0, 0.0, 1.0);
            line(3, 0.0, 1.0);
            line(1, 0.5, 1.0);
            line(2, 0.5, 1.0);
            let (left, middle) = (rect.left(), rect.center().y);
            let (tip, tail) =
                if act == Act::Indent { (left + 4.0, left) } else { (left, left + 4.0) };
            arrow([pos2(tail, middle - 3.0), pos2(tip, middle), pos2(tail, middle + 3.0)]);
        }
    }
}

/// A box to have the buttons or not.
pub fn buttons_box(ui: &mut Ui, words: &Words, manner: &mut Manner) {
    let mut shown = !manner.hides_buttons;
    if ui.add(Checkbox::new(&mut shown, words.get("Formatting Buttons"))).changed() {
        manner.hides_buttons = !shown;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_link_is_read_from_where_it_is_written() {
        let from = "O/Text/a b.xhtml";
        for (address, expected) in [
            ("#x%C3%A9", Link::File(from.into(), "xé".into())),
            ("b%20c.xhtml#d", Link::File("O/Text/b c.xhtml".into(), "d".into())),
            ("../Styles/e.css", Link::File("O/Styles/e.css".into(), String::new())),
            ("https://a.b/c#d", Link::Outside("https://a.b/c#d".into())),
            ("mailto:a@b.c", Link::Outside("mailto:a@b.c".into())),
        ] {
            assert_eq!(link(from, address), expected);
        }
    }
}
