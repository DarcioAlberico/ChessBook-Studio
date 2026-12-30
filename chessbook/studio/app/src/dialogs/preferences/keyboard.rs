//! The page of the keys.

use eframe::egui::{Button, Event, EventFilter, KeyboardShortcut, Ui};

use crate::Entry;
use crate::dialogs::field;
use crate::keys::{self, Chosen};
use crate::lang::Words;
use crate::table::{self, Column};

const COLUMNS: [Column; 3] = [("Command", 3.0), ("Menu", 1.2), ("Shortcut", 1.4)];

#[derive(Default)]
pub struct Keyboard {
    filter: String,
    chosen: Option<&'static Entry>,
    /// The keys pressed for it, not yet its own.
    new: Option<KeyboardShortcut>,
    listens: bool,
    /// Whose keys were just taken.
    losers: Vec<&'static Entry>,
}

/// Takes what was pressed, for nobody else to do anything with it. Escape gives
/// up.
fn hear(ui: &Ui) -> Option<Option<KeyboardShortcut>> {
    let command = eframe::egui::Modifiers::COMMAND;
    let mut heard = None;
    ui.input_mut(|input| {
        input.events.retain(|event| {
            let keys = match event {
                Event::Key { key: eframe::egui::Key::Escape, pressed: true, .. } => {
                    heard = Some(None);
                    return false;
                }
                Event::Key { key, pressed: true, modifiers, .. } => {
                    if keys::is_no_key(*key) {
                        return true;
                    }
                    keys::pressed(*modifiers, *key)
                }
                // These do not come as keys.
                Event::Copy => KeyboardShortcut::new(command, eframe::egui::Key::C),
                Event::Cut => KeyboardShortcut::new(command, eframe::egui::Key::X),
                Event::Paste(_) => KeyboardShortcut::new(command, eframe::egui::Key::V),
                Event::Text(_) => return false,
                _ => return true,
            };
            heard = Some(Some(keys));
            false
        });
    });
    heard
}

impl Keyboard {
    /// Stops waiting for keys.
    pub fn rest(&mut self) {
        (self.listens, self.new) = (false, None);
        self.losers.clear();
    }

    pub fn show(&mut self, ui: &mut Ui, words: &Words, chosen: &mut Chosen, height: f32) {
        let label = words.get("Filter");
        ui.horizontal(|ui| {
            ui.label(label);
            field(ui, "filter of keys", label, &mut self.filter, 300.0);
        });
        let wanted = self.filter.trim().to_lowercase();
        let mut rows = Vec::new();
        for (menu, entries) in keys::groups() {
            for entry in entries {
                if entry.command.is_of_the_field() {
                    continue;
                }
                let own = keys::of(chosen, entry);
                let own = own.map_or(String::new(), |own| keys::told(ui.ctx(), own));
                let texts = [keys::label(words, entry), words.get(menu).to_string(), own];
                let is_wanted = texts.iter().any(|text| text.to_lowercase().contains(&wanted));
                if is_wanted || entry.label.to_lowercase().contains(&wanted) {
                    rows.push((entry, texts));
                }
            }
        }
        table::head(ui, words, &COLUMNS);
        let height = (height - 170.0).max(80.0);
        table::rows(ui, "keys", height, rows.len(), |ui, index| {
            let (entry, texts) = &rows[index];
            let texts = texts.each_ref().map(String::as_str);
            let is_chosen = self.chosen.is_some_and(|chosen| chosen.command == entry.command);
            if table::row(ui, &COLUMNS, &texts, is_chosen, None).clicked() {
                self.rest();
                self.chosen = Some(entry);
            }
        });
        ui.separator();
        self.commands(ui, words, chosen);
    }

    fn commands(&mut self, ui: &mut Ui, words: &Words, chosen: &mut Chosen) {
        if self.listens
            && let Some(heard) = hear(ui)
        {
            (self.listens, self.new) = (false, heard);
        }
        let entry = self.chosen;
        let refusal = self.new.and_then(keys::refusal);
        ui.horizontal(|ui| {
            let text = match self.new {
                _ if self.listens => words.get("Press the keys...").to_string(),
                Some(new) => keys::told(ui.ctx(), new),
                None => words.get("New keys...").to_string(),
            };
            let button = Button::new(text).selected(self.listens).min_size([180.0, 0.0].into());
            let button = ui.add_enabled(entry.is_some(), button);
            if button.clicked() {
                self.rest();
                self.listens = true;
                button.request_focus();
            } else if self.listens && !button.has_focus() && !button.gained_focus() {
                self.listens = false;
            }
            if self.listens {
                // The arrows would go to another button.
                let filter = EventFilter {
                    horizontal_arrows: true,
                    vertical_arrows: true,
                    escape: true,
                    ..EventFilter::default()
                };
                ui.memory_mut(|memory| memory.set_focus_lock_filter(button.id, filter));
            }
            let can_give = entry.is_some() && self.new.is_some() && refusal.is_none();
            if ui.add_enabled(can_give, Button::new(words.get("Assign"))).clicked()
                && let Some(entry) = entry
            {
                self.losers = keys::give(chosen, entry, self.new.take());
            }
            let own = entry.and_then(|entry| keys::of(chosen, entry));
            if ui.add_enabled(own.is_some(), Button::new(words.get("Remove"))).clicked()
                && let Some(entry) = entry
            {
                self.rest();
                keys::give(chosen, entry, None);
            }
            let is_another = entry.is_some_and(|entry| entry.keys != own);
            if ui.add_enabled(is_another, Button::new(words.get("Reset"))).clicked()
                && let Some(entry) = entry
            {
                self.rest();
                self.losers = keys::give(chosen, entry, entry.keys);
            }
            if ui.add_enabled(!chosen.is_empty(), Button::new(words.get("Reset All"))).clicked() {
                self.rest();
                chosen.clear();
            }
        });
        let named = |entries: &[&Entry]| {
            entries.iter().map(|entry| keys::label(words, entry)).collect::<Vec<_>>().join(", ")
        };
        let said = if let Some(refusal) = refusal {
            words.get(refusal).to_string()
        } else if let (Some(new), Some(entry)) = (self.new, entry) {
            let losers = keys::losers(chosen, entry, new);
            if losers.is_empty() {
                String::new()
            } else {
                words.with("These keys are now of: %1", &named(&losers))
            }
        } else if self.losers.is_empty() {
            String::new()
        } else {
            words.with("No longer has keys: %1", &named(&self.losers))
        };
        ui.label(said);
    }
}
