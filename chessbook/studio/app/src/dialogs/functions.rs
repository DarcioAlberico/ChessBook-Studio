//! The functions in Python that a search may have for its replacement.

use eframe::egui::{Button, ComboBox, Context, ScrollArea, TextEdit, Ui};
use studio_book::Book;

use super::{Dialog, field};
use crate::Studio;
use crate::functions::{self, EMPTY, Functions as All};
use crate::lang::Words;

pub struct Functions {
    all: All,
    /// As they are in the file.
    old: All,
    chosen: String,
    /// The name of a new one, while it is written.
    naming: Option<String>,
    refusal: Option<&'static str>,
    /// The one that was asked to go, until the user says so again.
    going: bool,
}

impl Functions {
    pub fn new(all: All, present: Option<&str>) -> Functions {
        let present = present.filter(|name| all.contains_key(*name));
        let chosen = present.map(str::to_string).or(all.keys().next().cloned());
        Functions {
            old: all.clone(),
            all,
            chosen: chosen.unwrap_or_default(),
            naming: None,
            refusal: None,
            going: false,
        }
    }

    fn add(&mut self) {
        let Some(name) = self.naming.as_deref().map(str::trim) else { return };
        self.refusal = if name.is_empty() || name.contains('>') {
            Some("Name cannot be empty")
        } else if self.all.contains_key(name) {
            Some("Name cannot be duplicate")
        } else {
            self.chosen = name.to_string();
            self.all.insert(self.chosen.clone(), EMPTY.into());
            self.naming = None;
            None
        };
    }

    fn choose(&mut self, ui: &mut Ui, words: &Words) {
        ui.horizontal(|ui| {
            let label = ui.label(words.get("Function"));
            let list = ComboBox::from_id_salt("function").width(280.0);
            let list = list.selected_text(self.chosen.as_str()).show_ui(ui, |ui| {
                for name in self.all.keys() {
                    if ui.selectable_label(*name == self.chosen, name).clicked() {
                        (self.chosen, self.going) = (name.clone(), false);
                    }
                }
            });
            list.response.labelled_by(label.id);
            if ui.button(words.get("New")).clicked() {
                (self.naming, self.refusal) = (Some(String::new()), None);
            }
            let has_one = self.all.contains_key(&self.chosen);
            if ui.add_enabled(has_one, Button::new(words.get("Delete"))).clicked() {
                self.going = true;
            }
        });
        if self.going {
            ui.horizontal(|ui| {
                let said = words.get("Are you sure you want to delete the function?:");
                ui.label(format!("{said} {}", self.chosen));
                if ui.button(words.get("Remove")).clicked() {
                    self.all.remove(&self.chosen);
                    self.chosen = self.all.keys().next().cloned().unwrap_or_default();
                    self.going = false;
                }
                self.going &= !ui.button(words.get("Keep")).clicked();
            });
        }
        if let Some(name) = &mut self.naming {
            let mut is_named = false;
            ui.horizontal(|ui| {
                let label = words.get("Input Function Name");
                ui.label(label);
                field(ui, "function name", label, name, 280.0);
                is_named = ui.button(words.get("Add")).clicked();
            });
            if is_named {
                self.add();
            }
        }
        if let Some(refusal) = self.refusal {
            ui.colored_label(ui.visuals().error_fg_color, words.get(refusal));
        }
    }
}

impl Dialog for Functions {
    fn title(&self) -> &'static str {
        "Python Function Replace"
    }

    fn accept_label(&self) -> Option<&'static str> {
        Some("Use")
    }

    fn can_accept(&self) -> bool {
        self.all.contains_key(&self.chosen) || self.all != self.old
    }

    fn width(&self) -> f32 {
        900.0
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        self.choose(ui, words);
        let height = (ui.ctx().content_rect().height() - 340.0).clamp(120.0, 480.0);
        ScrollArea::vertical()
            .max_height(height)
            .min_scrolled_height(height)
            .auto_shrink(false)
            .show(ui, |ui| {
                if let Some(code) = self.all.get_mut(&self.chosen) {
                    let code = TextEdit::multiline(code).code_editor().desired_rows(20);
                    let code = ui.add(code.desired_width(f32::INFINITY));
                    code.accessible_name(words.get("Code"));
                }
            });
    }

    fn accept(&mut self, studio: &mut Studio, _: &Context) -> Result<(), String> {
        if self.all != self.old {
            functions::write(&studio.plugins.user, &self.all)?;
        }
        if self.all.contains_key(&self.chosen) {
            studio.find.replacement = functions::call(&self.chosen);
            studio.find.show_again();
        }
        Ok(())
    }
}
