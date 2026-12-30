//! The automation lists: which ones there are, and what one of them does.

use std::path::{Path, PathBuf};

use eframe::egui::{Button, Context, ScrollArea, TextEdit, Ui};
use studio_book::Book;

use super::plugins::slots;
use super::{Dialog, Opened, field};
use crate::automate::{self, Automation, TOOLS, list_name, lists, parameter_of};
use crate::lang::Words;
use crate::table::{self, Column};
use crate::{Question, Studio};

#[derive(Clone, Copy, PartialEq)]
enum Asked {
    New,
    Rename,
    Edit,
    Remove,
}

/// The lists there are.
pub struct Lists {
    user: PathBuf,
    names: Vec<String>,
    chosen: Option<usize>,
    /// The name being written, and what for.
    naming: Option<(Asked, String)>,
    asked: Option<Asked>,
    quick: Vec<String>,
    /// Whether one may be gone, once the user has said so.
    is_old: bool,
}

impl Lists {
    pub fn new(user: &Path, automation: &Automation) -> Lists {
        Lists {
            user: user.to_path_buf(),
            names: lists(user),
            chosen: None,
            naming: None,
            asked: None,
            quick: automation.quick(),
            is_old: false,
        }
    }

    fn renew(&mut self, chosen: &str) {
        self.names = lists(&self.user);
        self.chosen = self.names.iter().position(|name| name == chosen);
    }

    /// Makes a list or gives another name to one.
    fn take_name(&mut self, asked: Asked, text: &str, words: &Words) -> Result<(), String> {
        let name = list_name(text);
        if name.is_empty() {
            return Err(words.get("Name cannot be empty").into());
        }
        let old = self.chosen.and_then(|chosen| self.names.get(chosen)).cloned();
        let lower = name.to_lowercase();
        let is_other = |it: &&String| asked == Asked::New || Some(*it) != old.as_ref();
        if self.names.iter().filter(is_other).any(|it| it.to_lowercase() == lower) {
            return Err(words.get("Name cannot be duplicate").into());
        }
        match (asked, old) {
            (Asked::Rename, Some(old)) => {
                let (from, to) =
                    (automate::file(&self.user, &old), automate::file(&self.user, &name));
                std::fs::rename(&from, to)
                    .map_err(|error| format!("{}: {error}", from.display()))?;
                for quick in self.quick.iter_mut().filter(|quick| **quick == old) {
                    quick.clone_from(&name);
                }
            }
            _ => automate::write(&self.user, &name, &[])?,
        }
        self.renew(&name);
        Ok(())
    }

    fn keep_quick(&self, studio: &mut Studio) {
        if self.quick != studio.automation.quick() {
            studio.automation.quick = Some(self.quick.clone());
        }
    }
}

impl Dialog for Lists {
    fn title(&self) -> &'static str {
        "Manage Automation Lists"
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        let height = (ui.ctx().content_rect().height() - 420.0).clamp(90.0, 300.0);
        ScrollArea::vertical()
            .max_height(height)
            .min_scrolled_height(height)
            .auto_shrink(false)
            .show(ui, |ui| {
                for (index, name) in self.names.iter().enumerate() {
                    let label = ui.selectable_label(self.chosen == Some(index), name);
                    if label.clicked() {
                        self.chosen = Some(index);
                    }
                    if label.double_clicked() {
                        self.asked = Some(Asked::Edit);
                    }
                }
            });
        ui.horizontal(|ui| {
            let has_one = self.chosen.is_some();
            for (label, asked, is_usable) in [
                ("New", Asked::New, true),
                ("Rename", Asked::Rename, has_one),
                ("Edit", Asked::Edit, has_one),
                ("Remove", Asked::Remove, has_one),
            ] {
                if ui.add_enabled(is_usable, Button::new(words.get(label))).clicked() {
                    self.asked = Some(asked);
                }
            }
        });
        if let Some((asked, text)) = &mut self.naming {
            ui.horizontal(|ui| {
                let name = words.get("List Identifier");
                ui.label(name);
                field(ui, "list name", name, text, 320.0);
                if ui.button(words.get("Apply")).clicked() {
                    self.asked = Some(*asked);
                }
            });
        }
        ui.separator();
        ui.label(words.get("Quick Launch Lists"));
        let names: Vec<&str> = self.names.iter().map(String::as_str).collect();
        slots(ui, words, "quick lists", &mut self.quick, &names);
    }

    fn follow_up(&mut self, studio: &mut Studio, _: &Context) -> Result<(), String> {
        if self.is_old && studio.question.is_none() {
            self.is_old = false;
            self.renew("");
        }
        let Some(asked) = self.asked.take() else { return Ok(()) };
        let chosen = self.chosen.and_then(|chosen| self.names.get(chosen)).cloned();
        match asked {
            Asked::New | Asked::Rename => {
                match self.naming.take() {
                    Some((present, text)) if present == asked => {
                        let done = self.take_name(asked, &text, &studio.words);
                        if done.is_err() {
                            self.naming = Some((asked, text));
                        }
                        return done;
                    }
                    _ => {
                        let start = if asked == Asked::New { None } else { chosen };
                        self.naming = Some((asked, start.unwrap_or_default()));
                    }
                }
                Ok(())
            }
            Asked::Edit => {
                let Some(name) = chosen else { return Ok(()) };
                let lines = automate::read(&self.user, &name)?;
                let plugins = studio.plugins.found().iter();
                let plugins = plugins.map(|it| (it.name.clone(), it.description.clone())).collect();
                self.keep_quick(studio);
                studio.dialog = Some(Opened::new(ListEditor::new(name, lines, plugins)));
                Ok(())
            }
            Asked::Remove => {
                let Some(name) = chosen else { return Ok(()) };
                let text = "The automation list %1 will be removed, for Sigil too.\n\
                            This action cannot be reversed.";
                studio.question = Some(Question::Discard {
                    places: vec![automate::file(&self.user, &name)],
                    text: studio.words.with(text, &name),
                });
                self.is_old = true;
                Ok(())
            }
        }
    }

    fn accept(&mut self, studio: &mut Studio, _: &Context) -> Result<(), String> {
        self.keep_quick(studio);
        Ok(())
    }
}

const COLUMNS: [Column; 1] = [("Command", 1.0)];

/// What one of them does, step by step.
pub struct ListEditor {
    name: String,
    lines: Vec<String>,
    chosen: usize,
    /// The tools and the plugins, each with what it does.
    offered: Vec<(String, String)>,
    offer: usize,
}

impl ListEditor {
    fn new(name: String, lines: Vec<String>, plugins: Vec<(String, String)>) -> ListEditor {
        let tools = TOOLS.map(|(name, does)| (name.to_string(), does.to_string()));
        let offered = tools.into_iter().chain(plugins).collect();
        ListEditor { name, lines, chosen: 0, offered, offer: 0 }
    }

    /// Puts what is offered after the chosen line.
    fn add(&mut self, words: &Words) {
        let Some((name, _)) = self.offered.get(self.offer) else { return };
        let line = match parameter_of(name) {
            Some(parameter) => format!("{name} {}", words.get(parameter)),
            None => name.clone(),
        };
        let place = (self.chosen + 1).min(self.lines.len());
        self.lines.insert(place, line);
        self.chosen = place;
    }

    fn show_offered(&mut self, ui: &mut Ui, words: &Words, height: f32) {
        table::head(ui, words, &[("Tools and plugins", 1.0)]);
        table::rows(ui, "offered", height, self.offered.len(), |ui, index| {
            let (name, does) = &self.offered[index];
            let row = table::row(ui, &COLUMNS, &[name], self.offer == index, None);
            let row = row.on_hover_text(words.get(does));
            if row.clicked() {
                self.offer = index;
            }
            if row.double_clicked() {
                self.offer = index;
                self.add(words);
            }
        });
        ui.horizontal(|ui| {
            if ui.button(words.get("Add")).clicked() {
                self.add(words);
            }
        });
        let does = self.offered.get(self.offer).map_or("", |(_, does)| does.as_str());
        ui.label(words.get(does));
    }

    fn show_lines(&mut self, ui: &mut Ui, words: &Words, height: f32) {
        table::head(ui, words, &COLUMNS);
        table::rows(ui, "commands", height, self.lines.len(), |ui, index| {
            let texts = [self.lines[index].as_str()];
            if table::row(ui, &COLUMNS, &texts, self.chosen == index, None).clicked() {
                self.chosen = index;
            }
        });
        ui.horizontal(|ui| self.change(ui, words));
        if let Some(line) = self.lines.get_mut(self.chosen) {
            // What some need is written here.
            let line = TextEdit::singleline(line).desired_width(f32::INFINITY);
            ui.add(line).accessible_name(words.get("Command"));
        }
    }

    fn change(&mut self, ui: &mut Ui, words: &Words) {
        let (chosen, last) = (self.chosen, self.lines.len().saturating_sub(1));
        let has_one = chosen < self.lines.len();
        let button = |ui: &mut Ui, label: &str, is_usable: bool| {
            ui.add_enabled(is_usable, Button::new(words.get(label))).clicked()
        };
        if button(ui, "Move Up", has_one && chosen > 0) {
            self.lines.swap(chosen, chosen - 1);
            self.chosen -= 1;
        }
        if button(ui, "Move Down", has_one && chosen < last) {
            self.lines.swap(chosen, chosen + 1);
            self.chosen += 1;
        }
        if button(ui, "Remove", has_one) {
            self.lines.remove(chosen);
            self.chosen = chosen.min(self.lines.len().saturating_sub(1));
        }
    }
}

impl Dialog for ListEditor {
    fn title(&self) -> &'static str {
        "Automate List Editor"
    }

    fn width(&self) -> f32 {
        1000.0
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        ui.label(&self.name);
        let height = (ui.ctx().content_rect().height() - 340.0).clamp(120.0, 420.0);
        ui.columns(2, |columns| {
            let [left, right] = columns else { return };
            // They are alike, and are told apart by this.
            left.push_id("offered", |ui| self.show_offered(ui, words, height));
            right.push_id("lines", |ui| self.show_lines(ui, words, height));
        });
    }

    fn accept(&mut self, studio: &mut Studio, _: &Context) -> Result<(), String> {
        self.lines.retain(|line| !line.trim().is_empty());
        if self.lines.is_empty() {
            return Err(studio.words.get("Cannot save an empty automation list.").into());
        }
        automate::write(&studio.plugins.user, &self.name, &self.lines)?;
        studio.dialog = Some(Opened::new(Lists::new(&studio.plugins.user, &studio.automation)));
        Ok(())
    }
}
