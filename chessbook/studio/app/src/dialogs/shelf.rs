//! The clips, or the searches, that the user keeps.

use eframe::egui::{Button, Checkbox, Context, ScrollArea, TextEdit, Ui};
use studio_book::Book;

use super::{Dialog, field, list_beside};
use crate::find::{Act as Finding, Search};
use crate::lang::Words;
use crate::outline::{Act, Outline, Row, branch};
use crate::saved::{Rows, Saved, Shelf};
use crate::{Ask, Studio};

pub struct Keeper {
    shelf: Shelf,
    outline: Outline<Saved>,
    /// The rows as they were read, to know whether there is something to save.
    old: Rows,
    filter: String,
    /// The options that a search without its own would have.
    present: Search,
    asked: Option<Asked>,
    /// What to do once it is saved and closed.
    then: Option<Then>,
    said: String,
}

#[derive(Clone, Copy, PartialEq)]
enum Asked {
    Import,
    Export { is_all: bool },
    Count,
    ReplaceAll,
}

#[derive(Clone, Copy, PartialEq)]
enum Then {
    Paste,
    Load,
    Find,
}

const ACTS: [(&str, Act); 5] = [
    ("Move Left", Act::Left),
    ("Move Right", Act::Right),
    ("Move Up", Act::Up),
    ("Move Down", Act::Down),
    ("Delete", Act::Delete),
];

/// How many letters of a text a clip is called by.
const LONGEST_NAME: usize = 40;

/// The group for what comes from a file, in English.
const IMPORTED: &str = "Imported";

impl Keeper {
    pub fn new(shelf: Shelf, rows: Rows, present: Search) -> Keeper {
        Keeper {
            shelf,
            outline: Outline::new(rows.clone()),
            old: rows,
            filter: String::new(),
            present,
            asked: None,
            then: None,
            said: String::new(),
        }
    }

    /// Adds the present search, to be given a name.
    pub fn with_present(mut self, name: &str) -> Keeper {
        let Search { query, replacement, .. } = &self.present;
        let texts = [query.text.clone(), replacement.clone(), self.present.write_options("")];
        self.outline
            .rows
            .push(Row { depth: 0, item: Saved { name: name.into(), is_group: false, texts } });
        self.outline.selected = self.outline.rows.len() - 1;
        self
    }

    /// Adds a clip of this text, to be given another name.
    pub fn with_clip(mut self, text: &str) -> Keeper {
        let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
        let name = line.chars().take(LONGEST_NAME).collect();
        let texts = [text.to_string(), String::new(), String::new()];
        self.outline.rows.push(Row { depth: 0, item: Saved { name, is_group: false, texts } });
        self.outline.selected = self.outline.rows.len() - 1;
        self
    }

    /// Adds an entry in the chosen group, or after the chosen entry.
    fn add(&mut self, item: Saved) {
        let Outline { rows, selected } = &mut self.outline;
        let (at, depth) = match rows.get(*selected) {
            Some(row) => (branch(rows, *selected).end, row.depth + usize::from(row.item.is_group)),
            None => (rows.len(), 0),
        };
        rows.insert(at, Row { depth, item });
        *selected = at;
        // Or it could be out of sight.
        self.filter.clear();
    }

    /// The rows with what the filter says, with the groups they are in and what
    /// they have in them.
    fn shown(&self) -> Vec<usize> {
        let rows = &self.outline.rows;
        let filter = self.filter.to_lowercase();
        let mut is_shown = vec![filter.is_empty(); rows.len()];
        for (at, Row { item, .. }) in rows.iter().enumerate() {
            let mut texts = std::iter::once(&item.name).chain(&item.texts[..2]);
            if !filter.is_empty() && texts.any(|text| text.to_lowercase().contains(&filter)) {
                is_shown[branch(rows, at)].fill(true);
                let mut depth = rows[at].depth;
                for above in (0..at).rev() {
                    if rows[above].depth < depth {
                        depth = rows[above].depth;
                        is_shown[above] = true;
                    }
                }
            }
        }
        (0..rows.len()).filter(|at| is_shown[*at]).collect()
    }

    /// The chosen entry, or the ones in the chosen group.
    fn picked(&self) -> Vec<&Saved> {
        let rows = &self.outline.rows;
        if rows.is_empty() {
            return Vec::new();
        }
        let own = &rows[branch(rows, self.outline.selected)];
        own.iter().map(|row| &row.item).filter(|item| !item.is_group).collect()
    }

    fn search(&self, saved: &Saved) -> Search {
        let mut search = self.present.clone();
        let [find, replace, options] = &saved.texts;
        search.query.text.clone_from(find);
        search.replacement.clone_from(replace);
        search.read_options(options);
        search
    }

    /// Counts what each chosen search finds, or replaces it, in their order.
    fn go_through(&self, studio: &mut Studio, ctx: &Context, replaces: bool) -> String {
        let picked: Vec<_> = self.picked();
        let picked = picked.into_iter().filter(|saved| !saved.texts[0].is_empty());
        let mut lines = Vec::new();
        let mut whole = 0;
        for saved in picked {
            let search = self.search(saved);
            let done = if replaces {
                studio.replace_every(ctx, &search)
            } else {
                studio.count_every(&search)
            };
            lines.push(match done {
                Ok(count) => {
                    whole += count;
                    format!("{}: {count}", saved.name)
                }
                Err(problem) => format!("{}: {problem}", saved.name),
            });
        }
        let said = match (lines.is_empty(), replaces) {
            (true, _) => "No searches selected",
            (_, true) => "Replacements made: %1",
            (_, false) => "Matches found: %1",
        };
        lines.insert(0, studio.words.with(said, &whole.to_string()));
        lines.join("\n")
    }

    /// `name` is the one of the group.
    fn import(&mut self, rows: Rows, name: &str) {
        if rows.is_empty() {
            return;
        }
        let group = Saved { name: name.into(), is_group: true, ..Saved::default() };
        let own = &mut self.outline.rows;
        self.outline.selected = own.len();
        own.push(Row { depth: 0, item: group });
        own.extend(rows.into_iter().map(|row| Row { depth: row.depth + 1, ..row }));
        self.filter.clear();
    }

    fn show_buttons(&mut self, ui: &mut Ui, words: &Words) {
        ui.horizontal_wrapped(|ui| {
            for (label, is_group) in [("Add Entry", false), ("Add Group", true)] {
                if ui.button(words.get(label)).clicked() {
                    self.add(Saved { is_group, ..Saved::default() });
                }
            }
            let copy = self.outline.selected().filter(|item| !item.is_group).cloned();
            let button = Button::new(words.get("Duplicate"));
            if ui.add_enabled(copy.is_some(), button).clicked()
                && let Some(copy) = copy
            {
                self.add(copy);
            }
            // Where a row goes is not plain while others are out of sight.
            let is_whole = self.filter.is_empty();
            for (label, act) in ACTS {
                let can = (is_whole || act == Act::Delete) && self.outline.can(act);
                if ui.add_enabled(can, Button::new(words.get(label))).clicked() {
                    self.outline.act(act);
                }
            }
            ui.separator();
            for (label, asked) in [
                ("Import...", Asked::Import),
                ("Export...", Asked::Export { is_all: false }),
                ("Export All...", Asked::Export { is_all: true }),
            ] {
                if ui.button(words.get(label)).clicked() {
                    self.asked = Some(asked);
                }
            }
        });
    }

    fn show_entry(&mut self, ui: &mut Ui, words: &Words) {
        let selected = self.outline.selected;
        let present = self.present.clone();
        let Some(item) = self.outline.selected() else { return };
        let wide = |ui: &Ui| ui.available_width() - 8.0;
        ui.horizontal(|ui| {
            let label = words.get("Name");
            ui.label(label);
            let width = wide(ui);
            field(ui, ("saved name", selected), label, &mut item.name, width);
        });
        if item.is_group {
            return;
        }
        let [first, second, options] = &mut item.texts;
        if self.shelf == Shelf::Clips {
            let label = words.get("Text");
            ui.label(label);
            ScrollArea::vertical().id_salt("clip text").max_height(110.0).show(ui, |ui| {
                let text = TextEdit::multiline(first)
                    .id_salt(("clip text", selected))
                    .code_editor()
                    .lock_focus(false)
                    .desired_rows(4)
                    .desired_width(f32::INFINITY);
                ui.add(text).accessible_name(label);
            });
            ui.weak(words.get("\\1 stands for the selected text."));
            return;
        }
        for (label, text) in [("Find", first), ("Replace", second)] {
            ui.horizontal(|ui| {
                let label = words.get(label);
                ui.label(label);
                let width = wide(ui);
                // Another name than the fields of the panel have.
                field(ui, ("saved", label, selected), label, text, width);
            });
        }
        ui.push_id("saved options", |ui| {
            ui.horizontal_wrapped(|ui| {
                let mut has_own = !options.trim().is_empty();
                let label = words.get("With its own options");
                if ui.add(Checkbox::new(&mut has_own, label)).changed() {
                    *options = if has_own { present.write_options("") } else { String::new() };
                }
                if has_own {
                    let mut search = present;
                    search.read_options(options);
                    let before = search.clone();
                    search.show_options(ui, words);
                    if search != before {
                        *options = search.write_options(options);
                    }
                }
            });
        });
    }

    fn show_uses(&mut self, ui: &mut Ui, words: &Words, book: Option<&Book>) {
        let is_entry = self.outline.selected().is_some_and(|item| !item.is_group);
        let has_book = book.is_some();
        ui.horizontal_wrapped(|ui| {
            let uses: &[(&str, Then)] = match self.shelf {
                Shelf::Clips => &[("Paste Clip", Then::Paste)],
                Shelf::Searches => &[("Load Search", Then::Load), ("Find Next", Then::Find)],
            };
            for (label, then) in uses {
                let button = Button::new(words.get(label));
                if ui.add_enabled(is_entry && has_book, button).clicked() {
                    self.then = Some(*then);
                }
            }
            if self.shelf == Shelf::Searches {
                for (label, asked) in
                    [("Count All", Asked::Count), ("Replace All", Asked::ReplaceAll)]
                {
                    if ui.add_enabled(has_book, Button::new(words.get(label))).clicked() {
                        self.asked = Some(asked);
                    }
                }
            }
        });
    }
}

impl Dialog for Keeper {
    fn title(&self) -> &'static str {
        match self.shelf {
            Shelf::Clips => "Clip Editor",
            Shelf::Searches => "Saved Searches",
        }
    }

    fn width(&self) -> f32 {
        860.0
    }

    fn wants_to_be_accepted(&mut self) -> bool {
        self.then.is_some()
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, book: Option<&Book>) {
        ui.horizontal(|ui| {
            let name = words.get("Filter");
            ui.label(name);
            field(ui, "saved filter", name, &mut self.filter, 240.0);
        });
        self.show_buttons(ui, words);
        ui.add_space(4.0);
        let shown = self.shown();
        let Outline { rows, selected } = &mut self.outline;
        // The entry itself takes more room than in the other dialogs, and the
        // text of a clip the most.
        let rest = if self.shelf == Shelf::Clips { 440.0 } else { 410.0 };
        list_beside(ui, rest, "saved", shown.len(), |ui, place| {
            let at = shown[place];
            let Row { depth, item } = &rows[at];
            ui.horizontal(|ui| {
                ui.add_space(*depth as f32 * 20.0);
                let name = if item.name.is_empty() { "…" } else { &item.name };
                let mark = if item.is_group { "📁 " } else { "" };
                let button = Button::selectable(at == *selected, format!("{mark}{name}"));
                let row = ui.add(button).accessible_name(name);
                if row.clicked() {
                    *selected = at;
                }
                // Only the first line, and not all of a long one.
                let text: String =
                    item.texts[0].lines().next().unwrap_or("").chars().take(70).collect();
                ui.weak(text);
            });
        });
        ui.separator();
        self.show_entry(ui, words);
        self.show_uses(ui, words, book);
        if !self.said.is_empty() {
            ScrollArea::vertical().id_salt("said").max_height(70.0).show(ui, |ui| {
                ui.label(&self.said);
            });
        }
    }

    fn follow_up(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        let Some(asked) = self.asked.take() else { return Ok(()) };
        self.said.clear();
        match asked {
            Asked::Count => self.said = self.go_through(studio, ctx, false),
            Asked::ReplaceAll => self.said = self.go_through(studio, ctx, true),
            Asked::Import => {
                if let Some(path) = (studio.ask)(&studio.words, Ask::Entries).pop() {
                    self.import(self.shelf.read_file(&path)?, studio.words.get(IMPORTED));
                }
            }
            Asked::Export { is_all } => {
                let name = match self.shelf {
                    Shelf::Clips => "clips.ini",
                    Shelf::Searches => "searches.ini",
                };
                let Some(path) = (studio.ask)(&studio.words, Ask::SaveEntries(name)).pop() else {
                    return Ok(());
                };
                let rows = &self.outline.rows;
                let mut rows = if is_all || rows.is_empty() {
                    rows.clone()
                } else {
                    rows[branch(rows, self.outline.selected)].to_vec()
                };
                let depth = rows.first().map_or(0, |row| row.depth);
                rows.iter_mut().for_each(|row| row.depth -= depth);
                self.shelf.write_file(&path, &rows)?;
            }
        }
        ctx.request_repaint();
        Ok(())
    }

    fn accept(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        let then = self.then.take();
        if self.outline.rows != self.old {
            let saved = studio.saved.of(self.shelf).save(self.outline.rows.clone());
            saved.map_err(|problem| studio.words.get(&problem).to_string())?;
        }
        let (Some(then), Some(item)) = (then, self.picked().first().copied()) else {
            return Ok(());
        };
        if then == Then::Paste {
            let clip = (item.name.clone(), item.texts[0].clone());
            studio.paste_clip(ctx, |_| Ok(Some(clip)));
            return Ok(());
        }
        studio.find.take(self.search(item));
        studio.find.show_again();
        if then == Then::Find {
            let search = studio.find.search();
            studio.search(ctx, Finding::Next, search);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn keeper(rows: &[(usize, &str)]) -> Keeper {
        let row = |(depth, name): &(usize, &str)| {
            let is_group = name.ends_with('/');
            let name = name.trim_end_matches('/').to_string();
            let texts = [format!("<{name}>"), String::new(), String::new()];
            Row { depth: *depth, item: Saved { name, is_group, texts } }
        };
        let rows = rows.iter().map(row).collect();
        Keeper::new(Shelf::Searches, rows, Search::default())
    }

    #[test]
    fn a_new_entry_goes_in_the_chosen_group() {
        let mut keeper = keeper(&[(0, "A/"), (1, "b"), (0, "c")]);
        keeper.add(Saved { name: "n".into(), ..Saved::default() });
        assert_eq!((keeper.outline.selected, keeper.outline.rows[2].depth), (2, 1));
        keeper.outline.selected = 3;
        keeper.add(Saved { is_group: true, ..Saved::default() });
        assert_eq!((keeper.outline.selected, keeper.outline.rows[4].depth), (4, 0));
        let mut empty = self::keeper(&[]);
        empty.add(Saved::default());
        assert_eq!(empty.outline.rows.len(), 1);
    }

    #[test]
    fn what_is_filtered_comes_with_its_groups() {
        let mut keeper = keeper(&[(0, "A/"), (1, "B/"), (2, "c"), (1, "d"), (0, "e")]);
        for (filter, shown) in [("", &[0, 1, 2, 3, 4][..]), ("C", &[0, 1, 2]), ("b", &[0, 1, 2])] {
            keeper.filter = filter.into();
            assert_eq!(keeper.shown(), shown, "{filter}");
        }
    }

    #[test]
    fn a_group_is_all_its_searches() {
        let mut keeper = keeper(&[(0, "A/"), (1, "B/"), (2, "c"), (1, "d"), (0, "e")]);
        let names = |keeper: &Keeper| {
            keeper.picked().iter().map(|item| item.name.clone()).collect::<Vec<_>>()
        };
        assert_eq!(names(&keeper), ["c", "d"]);
        keeper.outline.selected = 4;
        assert_eq!(names(&keeper), ["e"]);
    }
}
