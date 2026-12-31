//! Which style sheets, or which scripts, some chapters have links to, and in
//! which order.

use std::collections::BTreeMap;

use eframe::egui::{Button, Context, Ui};
use studio_book::{Attached, Book, Kind, path};

use super::{Dialog, list};
use crate::Studio;
use crate::lang::Words;

pub struct Attach {
    kind: Kind,
    chapters: Vec<String>,
    /// Each file, and whether it is to have a link.
    files: Vec<(Attached, bool)>,
    selected: usize,
}

impl Attach {
    pub fn new(book: &Book, kind: Kind, chapters: Vec<String>) -> Attach {
        let is_in_all = |file: Attached| {
            let is_in_all = file.count == chapters.len();
            (file, is_in_all)
        };
        let files = book.attachable(kind, &chapters).into_iter().map(is_in_all).collect();
        Attach { kind, chapters, files, selected: 0 }
    }

    fn chosen(&self) -> Vec<String> {
        let chosen = self.files.iter().filter(|(_, is_chosen)| *is_chosen);
        chosen.map(|(file, _)| file.path.clone()).collect()
    }
}

impl Dialog for Attach {
    fn title(&self) -> &'static str {
        if self.kind == Kind::Style { "Link Stylesheets..." } else { "Link Javascripts..." }
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        let names: Vec<&str> = self.chapters.iter().map(|path| path::name(path)).collect();
        match names[..] {
            [name] => ui.label(name),
            _ => {
                let said = words.with("Selected files: %1", &names.len().to_string());
                ui.label(said).on_hover_text(names.join("\n"))
            }
        };
        ui.horizontal(|ui| {
            let last = self.files.len().saturating_sub(1);
            for (label, can, to) in [
                ("Move Up", self.selected > 0, self.selected.wrapping_sub(1)),
                ("Move Down", self.selected < last, self.selected + 1),
            ] {
                if ui.add_enabled(can, Button::new(words.get(label))).clicked() {
                    self.files.swap(self.selected, to);
                    self.selected = to;
                }
            }
        });
        ui.add_space(4.0);
        let Attach { files, selected, chapters, .. } = self;
        list(ui, "attached", files.len(), |ui, place| {
            let (file, is_chosen) = &mut files[place];
            ui.horizontal(|ui| {
                let mark = ui.checkbox(is_chosen, "").accessible_name(&file.path);
                let row = ui.add(Button::selectable(place == *selected, &file.path));
                if row.clicked() || mark.clicked() {
                    *selected = place;
                }
                // To mark it adds it to the others, and to leave it takes it
                // from the ones that have it.
                if file.count > 0 && file.count < chapters.len() {
                    let count = file.count.to_string();
                    ui.weak(words.with("Linked now in %1 of them", &count));
                }
            });
        });
        let last = "The last ones prevail over the first. The files left out lose their links.";
        ui.weak(words.get(match self.kind {
            Kind::Style => last,
            _ => "They run in this order. The files left out lose their links.",
        }));
    }

    fn accept(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        let (kind, chapters, chosen) = (self.kind, &self.chapters, self.chosen());
        studio.alter(ctx, &BTreeMap::new(), |book| book.attach(kind, chapters, &chosen))
    }
}
