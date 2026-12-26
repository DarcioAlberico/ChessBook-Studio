//! The table of contents, entry by entry.

use std::collections::BTreeMap;
use std::ops::Range;

use eframe::egui::{Button, ComboBox, Context, Ui};
use studio_book::contents::{Entry, Target};
use studio_book::{Book, Kind, path};

use super::{Dialog, field, list};
use crate::Studio;
use crate::lang::Words;

pub struct Contents {
    rows: Vec<Row>,
    selected: usize,
    /// The ids of the file last asked about.
    ids: (String, Vec<String>),
}

/// An entry, under the last one before it that is less deep.
#[derive(Clone, Debug, Default, PartialEq)]
struct Row {
    depth: usize,
    title: String,
    target: Option<Target>,
}

#[derive(Clone, Copy, Debug)]
enum Act {
    Left,
    Right,
    Up,
    Down,
    AddAbove,
    AddBelow,
    Delete,
}

const ACTS: [(&str, Act); 7] = [
    ("Move Left", Act::Left),
    ("Move Right", Act::Right),
    ("Move Up", Act::Up),
    ("Move Down", Act::Down),
    ("Add Above", Act::AddAbove),
    ("Add Below", Act::AddBelow),
    ("Delete", Act::Delete),
];

impl Contents {
    pub fn new(book: &Book) -> Contents {
        let mut rows = Vec::new();
        flatten(book.contents(), 0, &mut rows);
        Contents { rows, selected: 0, ids: Default::default() }
    }

    /// Does something to the selected entry, or gives `false` when it cannot be
    /// done. What is under the entry goes with it.
    fn act(&mut self, act: Act) -> bool {
        let at = self.selected;
        let Some(depth) = self.rows.get(at).map(|row| row.depth) else {
            let adds = matches!(act, Act::AddAbove | Act::AddBelow);
            if adds {
                self.rows.push(Row::default());
            }
            return adds;
        };
        let own = branch(&self.rows, at);
        match act {
            Act::Left if depth > 0 => {
                self.rows[own].iter_mut().for_each(|row| row.depth -= 1);
            }
            Act::Right if at > 0 && self.rows[at - 1].depth >= depth => {
                self.rows[own].iter_mut().for_each(|row| row.depth += 1);
            }
            Act::Up => {
                let before = self.rows[..at].iter().rposition(|row| row.depth <= depth);
                let Some(before) = before.filter(|it| self.rows[*it].depth == depth) else {
                    return false;
                };
                self.rows[before..own.end].rotate_left(at - before);
                self.selected = before;
            }
            Act::Down => {
                let next = own.end;
                if self.rows.get(next).is_none_or(|row| row.depth != depth) {
                    return false;
                }
                let end = branch(&self.rows, next).end;
                self.rows[at..end].rotate_left(own.len());
                self.selected = at + end - next;
            }
            Act::AddAbove => self.rows.insert(at, Row { depth, ..Row::default() }),
            Act::AddBelow => {
                self.rows.insert(own.end, Row { depth, ..Row::default() });
                self.selected = own.end;
            }
            Act::Delete => {
                self.rows.drain(own);
                self.selected = at.min(self.rows.len().saturating_sub(1));
            }
            _ => return false,
        }
        true
    }

    fn can(&self, act: Act) -> bool {
        let (rows, selected) = (self.rows.clone(), self.selected);
        Contents { rows, selected, ids: Default::default() }.act(act)
    }
}

/// An entry and what is under it.
fn branch(rows: &[Row], at: usize) -> Range<usize> {
    let under = rows[at + 1..].iter().take_while(|row| row.depth > rows[at].depth).count();
    at..at + 1 + under
}

fn flatten(entries: Vec<Entry>, depth: usize, rows: &mut Vec<Row>) {
    for Entry { title, target, children } in entries {
        rows.push(Row { depth, title, target });
        flatten(children, depth + 1, rows);
    }
}

/// The rows as entries, without the ones left blank.
fn nest(rows: &[Row]) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut at = 0;
    while at < rows.len() {
        let own = branch(rows, at);
        let Row { title, target, .. } = &rows[at];
        let children = nest(&rows[at + 1..own.end]);
        let title = match (title.trim(), target) {
            ("", Some(target)) => path::name(&target.path),
            (title, _) => title,
        };
        if title.is_empty() {
            // What is under it is worth keeping.
            entries.extend(children);
        } else {
            entries.push(Entry { title: title.into(), target: target.clone(), children });
        }
        at = own.end;
    }
    entries
}

impl Dialog for Contents {
    fn title(&self) -> &'static str {
        "Edit Table Of Contents"
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, book: Option<&Book>) {
        let Some(book) = book else { return };
        let mut acted = None;
        ui.horizontal_wrapped(|ui| {
            for (label, act) in ACTS {
                if ui.add_enabled(self.can(act), Button::new(words.get(label))).clicked() {
                    acted = Some(act);
                }
            }
        });
        if let Some(act) = acted {
            self.act(act);
        }
        ui.add_space(4.0);
        list(ui, "contents", self.rows.len(), |ui, place| {
            let Row { depth, title, target } = &self.rows[place];
            ui.horizontal(|ui| {
                ui.add_space(*depth as f32 * 20.0);
                let title = if title.is_empty() { "…" } else { title };
                let row = ui.add(Button::selectable(place == self.selected, title));
                if row.clicked() {
                    self.selected = place;
                }
                if let Some(Target { path, id }) = target {
                    let mark = if id.is_empty() { "" } else { "#" };
                    ui.weak(format!("{}{mark}{id}", path::name(path)));
                }
            });
        });
        ui.separator();
        let Some(Row { title, target, .. }) = self.rows.get_mut(self.selected) else { return };
        ui.horizontal(|ui| {
            let label = words.get("TOC Entry");
            ui.label(label);
            let width = ui.available_width() - 8.0;
            field(ui, ("contents", self.selected), label, title, width);
        });
        ui.horizontal(|ui| {
            let label = words.get("Target");
            ui.label(label);
            pick_target(ui, words, book, target, &mut self.ids);
        });
    }

    fn accept(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        let title = studio.words.get("Table of Contents").to_string();
        let entries = nest(&self.rows);
        studio.alter(ctx, &BTreeMap::new(), |book| book.set_contents(&entries, &title))?;
        studio.say("Table Of Contents edited.");
        Ok(())
    }
}

/// Has the user pick a chapter and an element of it.
fn pick_target(
    ui: &mut Ui,
    words: &Words,
    book: &Book,
    target: &mut Option<Target>,
    ids: &mut (String, Vec<String>),
) {
    let present = target.as_ref().map_or("", |target| path::name(&target.path));
    let combo = ComboBox::from_id_salt("target file").width(260.0).selected_text(present);
    let combo = combo.show_ui(ui, |ui| {
        let listing = book.listing();
        let chapters = listing.iter().filter(|(kind, _)| *kind == Kind::Chapter);
        for path in chapters.flat_map(|(_, files)| files) {
            let is_it = target.as_ref().is_some_and(|target| target.path == *path);
            if ui.selectable_label(is_it, path::name(path)).on_hover_text(*path).clicked() {
                *target = Some(Target::file(path));
            }
        }
    });
    combo.response.accessible_name(words.get("Target"));
    if let Some(target) = target {
        pick_id(ui, words, book, target, ids);
    }
}

/// Has the user pick an element of a file, or the whole of it.
pub fn pick_id(
    ui: &mut Ui,
    words: &Words,
    book: &Book,
    target: &mut Target,
    ids: &mut (String, Vec<String>),
) {
    if ids.0 != target.path {
        *ids = (target.path.clone(), book.ids(&target.path));
    }
    let whole = words.get("(top of the file)");
    let present = if target.id.is_empty() { whole } else { &target.id };
    let combo = ComboBox::from_id_salt("target id").width(260.0).selected_text(present);
    let combo = combo.show_ui(ui, |ui| {
        let mut chosen = None;
        if ui.selectable_label(target.id.is_empty(), whole).clicked() {
            chosen = Some(String::new());
        }
        for id in &ids.1 {
            if ui.selectable_label(target.id == *id, id).clicked() {
                chosen = Some(id.clone());
            }
        }
        chosen
    });
    combo.response.accessible_name(words.get("ID in the file"));
    if let Some(id) = combo.inner.flatten() {
        target.id = id;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `a`, with `b` and under it `c`, then `d`.
    fn contents(rows: &str) -> Contents {
        let row = |text: &str| {
            let title = text.trim_start_matches('.');
            Row { depth: text.len() - title.len(), title: title.into(), target: None }
        };
        Contents {
            rows: rows.split_whitespace().map(row).collect(),
            selected: 0,
            ids: Default::default(),
        }
    }

    fn text(contents: &Contents) -> String {
        let row = |row: &Row| format!("{}{}", ".".repeat(row.depth), row.title);
        contents.rows.iter().map(row).collect::<Vec<_>>().join(" ")
    }

    #[test]
    fn an_entry_moves_with_what_is_under_it() {
        for (at, act, expected, selected) in [
            (1, Act::Left, "a b .c d", 1),
            (1, Act::Up, "", 1),
            (1, Act::Down, "", 1),
            (3, Act::Up, "d a .b ..c", 0),
            (0, Act::Down, "d a .b ..c", 1),
            (3, Act::Right, "a .b ..c .d", 3),
            (1, Act::Right, "", 1),
            (0, Act::Left, "", 0),
            (0, Act::Delete, "d", 0),
            (3, Act::Delete, "a .b ..c", 2),
            (1, Act::AddAbove, "a . .b ..c d", 1),
            (1, Act::AddBelow, "a .b ..c . d", 3),
        ] {
            let mut contents = contents("a .b ..c d");
            contents.selected = at;
            let is_done = contents.act(act);
            assert_eq!(is_done, !expected.is_empty(), "{at} {act:?}");
            let expected = if is_done { expected } else { "a .b ..c d" };
            assert_eq!((text(&contents).as_str(), contents.selected), (expected, selected));
        }
        let mut none = contents("");
        assert!(!none.act(Act::Up) && none.act(Act::AddBelow));
        assert_eq!(none.rows.len(), 1);
    }

    #[test]
    fn what_is_left_blank_is_not_written() {
        let mut contents = contents("a .b ..c d .");
        contents.rows[1].title.clear();
        let entries = nest(&contents.rows);
        assert_eq!(entries[0].children[0].title, "c");
        assert_eq!((entries.len(), entries[1].children.len()), (2, 0));
        contents.rows[1].target = Some(Target::file("O/x.xhtml"));
        assert_eq!(nest(&contents.rows)[0].children[0].title, "x.xhtml");
        let mut rows = Vec::new();
        flatten(nest(&contents.rows), 0, &mut rows);
        assert_eq!(rows.len(), 4);
    }
}
