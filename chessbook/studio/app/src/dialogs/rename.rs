//! New names for several files at once, made by an expression.

use std::collections::BTreeMap;

use eframe::egui::{Context, Grid, Ui};
use studio_book::{Book, path};

use super::{Dialog, field, list_beside};
use crate::Studio;
use crate::lang::Words;
use crate::search::{Mode, Query, join};

/// What no name may have, for it is in a link.
const NOT_IN_NAMES: &str = ":/?#[]@";

pub struct Rename {
    files: Vec<String>,
    find: String,
    replacement: String,
}

impl Rename {
    pub fn new(files: Vec<String>) -> Rename {
        Rename { files, find: String::new(), replacement: String::new() }
    }

    /// The new path of each file that gets another, or what is wrong with the
    /// expression.
    fn moves(&self) -> Result<BTreeMap<String, String>, String> {
        if self.find.is_empty() {
            return Ok(BTreeMap::new());
        }
        let query = Query { text: self.find.clone(), mode: Mode::Regex, ..Query::default() };
        let finder = query.compile()?;
        let mut moves = BTreeMap::new();
        for file in &self.files {
            let name = path::name(file);
            let changes = finder.changes(name, 0..name.len(), &self.replacement)?;
            let Some(changed) = join(name, &changes, 0) else { continue };
            let mut new = name.to_string();
            new.replace_range(changed.range, &changed.new);
            new.retain(|letter| !NOT_IN_NAMES.contains(letter));
            if new != name {
                moves.insert(file.clone(), format!("{}{new}", path::folder(file)));
            }
        }
        Ok(moves)
    }
}

impl Dialog for Rename {
    fn title(&self) -> &'static str {
        "RegEx Rename"
    }

    fn can_accept(&self) -> bool {
        self.moves().is_ok_and(|moves| !moves.is_empty())
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        Grid::new("rename").num_columns(2).show(ui, |ui| {
            for (label, text) in [("Find", &mut self.find), ("Replace", &mut self.replacement)] {
                let label = words.get(label);
                ui.label(label);
                field(ui, ("rename", label), label, text, 420.0);
                ui.end_row();
            }
        });
        ui.weak(words.get("The folder of each file stays, and the extension is part of the name."));
        ui.separator();
        let moves = self.moves();
        if let Err(problem) = &moves {
            ui.colored_label(ui.visuals().error_fg_color, problem);
        }
        let moves = moves.unwrap_or_default();
        list_beside(ui, 380.0, "renamed", self.files.len(), |ui, place| {
            let file = &self.files[place];
            ui.columns(2, |columns| {
                columns[0].label(path::name(file)).on_hover_text(file);
                match moves.get(file) {
                    Some(new) => columns[1].strong(path::name(new)).on_hover_text(new),
                    None => columns[1].weak(path::name(file)),
                };
            });
        });
    }

    fn accept(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        let moves = self.moves()?;
        studio.alter(ctx, &moves, |book| book.move_files(&moves))?;
        studio.status = studio.words.with("Files renamed: %1", &moves.len().to_string());
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_change_and_the_folders_do_not() {
        let files = ["T/cap1.xhtml", "T/cap12.xhtml", "S/1.css"].map(String::from);
        let mut rename = Rename::new(files.into());
        assert!(rename.moves().unwrap().is_empty());
        (rename.find, rename.replacement) = (r"cap(\d+)".into(), r"T/parte-\1#".into());
        let moves: Vec<_> = rename.moves().unwrap().into_iter().collect();
        let expected =
            [("T/cap1.xhtml", "T/Tparte-1.xhtml"), ("T/cap12.xhtml", "T/Tparte-12.xhtml")];
        assert_eq!(moves, expected.map(|(old, new)| (old.to_string(), new.to_string())));
        rename.find = "(".into();
        assert!(rename.moves().is_err() && !rename.can_accept());
    }
}
