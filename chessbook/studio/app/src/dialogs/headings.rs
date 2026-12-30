//! Which headings make the table of contents, and at what level.

use std::collections::BTreeMap;

use eframe::egui::{ComboBox, Context, Ui};
use studio_book::Book;
use studio_book::contents::Heading;

use super::{Dialog, field, list};
use crate::Studio;
use crate::lang::Words;

pub struct Headings {
    headings: Vec<Heading>,
    only_listed: bool,
}

impl Headings {
    pub fn new(book: &Book) -> Headings {
        Headings { headings: book.headings(), only_listed: false }
    }

    /// The level down to which every heading is listed and no other, if there is
    /// one.
    fn depth(&self) -> Option<u8> {
        (0..=6).find(|depth| self.headings.iter().all(|it| it.is_listed == (it.level <= *depth)))
    }
}

impl Dialog for Headings {
    fn title(&self) -> &'static str {
        "Generate Table Of Contents"
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        if self.headings.is_empty() {
            ui.label(words.get("The chapters have no headings (h1 to h6)."));
            return;
        }
        ui.horizontal(|ui| {
            let depth = self.depth();
            let name = |depth: u8| match depth {
                0 => words.get("None").to_string(),
                depth => words.with("Up to level %1", &depth.to_string()),
            };
            let label = ui.label(words.get("Include"));
            let present = depth.map_or(words.get("Chosen one by one").to_string(), name);
            let combo = ComboBox::from_id_salt("depth").selected_text(present);
            let combo = combo.show_ui(ui, |ui| {
                for choice in 0..=6 {
                    if ui.selectable_label(depth == Some(choice), name(choice)).clicked() {
                        for heading in &mut self.headings {
                            heading.is_listed = heading.level <= choice;
                        }
                    }
                }
            });
            combo.response.labelled_by(label.id);
            ui.checkbox(&mut self.only_listed, words.get("Show TOC items only"));
        });
        ui.add_space(4.0);
        let shown: Vec<usize> = (0..self.headings.len())
            .filter(|place| !self.only_listed || self.headings[*place].is_listed)
            .collect();
        list(ui, "headings", shown.len(), |ui, row| {
            let place = shown[row];
            let heading = &mut self.headings[place];
            ui.horizontal(|ui| {
                ui.add_space(f32::from(heading.level - 1) * 20.0);
                ui.checkbox(&mut heading.is_listed, "").accessible_name(&heading.title);
                let combo = ComboBox::from_id_salt(("level", place))
                    .width(48.0)
                    .selected_text(format!("h{}", heading.level));
                let combo = combo.show_ui(ui, |ui| {
                    for level in 1..=6 {
                        ui.selectable_value(&mut heading.level, level, format!("h{level}"));
                    }
                });
                combo.response.accessible_name(words.get("Level"));
                let width = ui.available_width() - 8.0;
                let name = words.get("TOC Entry");
                field(ui, ("heading", place), name, &mut heading.title, width)
                    .on_hover_text(&heading.path);
            });
        });
    }

    fn accept(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        let title = studio.words.written("Table of Contents").to_string();
        studio.alter(ctx, &BTreeMap::new(), |book| book.set_headings(&self.headings, &title))?;
        studio.say("Table Of Contents generated.");
        Ok(())
    }
}
