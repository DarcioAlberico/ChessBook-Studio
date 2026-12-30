//! The table of contents, entry by entry.

use std::collections::BTreeMap;

use eframe::egui::{Button, ComboBox, Context, Ui};
use studio_book::contents::{Entry, Target};
use studio_book::{Book, Kind, path};

use super::{Dialog, field, list};
use crate::Studio;
use crate::lang::Words;
use crate::outline::{Act, Item, Outline, Row, branch};

pub struct Contents {
    outline: Outline<Line>,
    /// The ids of the file last asked about.
    ids: (String, Vec<String>),
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Line {
    title: String,
    target: Option<Target>,
}

impl Item for Line {}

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
        Contents { outline: Outline::new(rows), ids: Default::default() }
    }
}

fn flatten(entries: Vec<Entry>, depth: usize, rows: &mut Vec<Row<Line>>) {
    for Entry { title, target, children } in entries {
        rows.push(Row { depth, item: Line { title, target } });
        flatten(children, depth + 1, rows);
    }
}

/// The rows as entries, without the ones left blank.
fn nest(rows: &[Row<Line>]) -> Vec<Entry> {
    let mut entries = Vec::new();
    let mut at = 0;
    while at < rows.len() {
        let own = branch(rows, at);
        let Line { title, target } = &rows[at].item;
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
                if ui.add_enabled(self.outline.can(act), Button::new(words.get(label))).clicked() {
                    acted = Some(act);
                }
            }
        });
        if let Some(act) = acted {
            self.outline.act(act);
        }
        ui.add_space(4.0);
        let Outline { rows, selected } = &mut self.outline;
        list(ui, "contents", rows.len(), |ui, place| {
            let Row { depth, item: Line { title, target } } = &rows[place];
            ui.horizontal(|ui| {
                ui.add_space(*depth as f32 * 20.0);
                let title = if title.is_empty() { "…" } else { title };
                let row = ui.add(Button::selectable(place == *selected, title));
                if row.clicked() {
                    *selected = place;
                }
                if let Some(Target { path, id }) = target {
                    let mark = if id.is_empty() { "" } else { "#" };
                    ui.weak(format!("{}{mark}{id}", path::name(path)));
                }
            });
        });
        ui.separator();
        let selected = *selected;
        let Some(Line { title, target }) = self.outline.selected() else { return };
        ui.horizontal(|ui| {
            let label = words.get("TOC Entry");
            ui.label(label);
            let width = ui.available_width() - 8.0;
            field(ui, ("contents", selected), label, title, width);
        });
        ui.horizontal(|ui| {
            let label = words.get("Target");
            ui.label(label);
            pick_target(ui, words, book, target, &mut self.ids);
        });
    }

    fn accept(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        let title = studio.words.written("Table of Contents").to_string();
        let entries = nest(&self.outline.rows);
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

    /// `a`, with `b` and under it `c`, then `d`, is `a .b ..c d`.
    fn rows(rows: &str) -> Vec<Row<Line>> {
        let row = |text: &str| {
            let title = text.trim_start_matches('.');
            let item = Line { title: title.into(), target: None };
            Row { depth: text.len() - title.len(), item }
        };
        rows.split_whitespace().map(row).collect()
    }

    #[test]
    fn what_is_left_blank_is_not_written() {
        let mut rows = rows("a .b ..c d .");
        rows[1].item.title.clear();
        let entries = nest(&rows);
        assert_eq!(entries[0].children[0].title, "c");
        assert_eq!((entries.len(), entries[1].children.len()), (2, 0));
        rows[1].item.target = Some(Target::file("O/x.xhtml"));
        assert_eq!(nest(&rows)[0].children[0].title, "x.xhtml");
        let mut again = Vec::new();
        flatten(nest(&rows), 0, &mut again);
        assert_eq!(again.len(), 4);
    }
}
