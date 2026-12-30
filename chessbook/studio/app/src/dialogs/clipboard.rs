//! What was copied before, to be pasted again.

use eframe::egui::{Button, Context, Key, Modifiers, Ui};
use studio_book::Book;

use super::{Dialog, list};
use crate::Studio;
use crate::clipboard::Ring;
use crate::lang::Words;

/// The key of each, in their order.
const KEYS: [Key; crate::clipboard::MOST] = [
    Key::Num0,
    Key::Num1,
    Key::Num2,
    Key::Num3,
    Key::Num4,
    Key::Num5,
    Key::Num6,
    Key::Num7,
    Key::Num8,
    Key::Num9,
    Key::A,
    Key::B,
    Key::C,
    Key::D,
    Key::E,
    Key::F,
    Key::G,
    Key::H,
    Key::I,
    Key::J,
];

/// How much of each is shown.
const SHOWN: usize = 500;

pub struct Clipboard {
    items: Vec<String>,
    chosen: usize,
    is_going: bool,
    is_lighter: bool,
}

impl Clipboard {
    pub fn new(ring: &Ring) -> Clipboard {
        Clipboard { items: ring.0.clone(), chosen: 0, is_going: false, is_lighter: false }
    }

    fn take_out(&mut self) {
        if self.chosen < self.items.len() {
            self.items.remove(self.chosen);
            self.chosen = self.chosen.min(self.items.len().saturating_sub(1));
            self.is_lighter = true;
        }
    }
}

/// A text on one line.
fn line(text: &str) -> String {
    let letter = |letter: char| match letter {
        '\t' => '→',
        letter if letter.is_control() => ' ',
        letter => letter,
    };
    text.chars().take(SHOWN).map(letter).collect()
}

impl Dialog for Clipboard {
    fn title(&self) -> &'static str {
        "Paste From Clipboard History"
    }

    fn accept_label(&self) -> Option<&'static str> {
        Some("Paste")
    }

    fn can_accept(&self) -> bool {
        self.chosen < self.items.len()
    }

    fn wants_to_be_accepted(&mut self) -> bool {
        std::mem::take(&mut self.is_going) && self.can_accept()
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        for (place, key) in KEYS.iter().enumerate().take(self.items.len()) {
            if ui.input_mut(|input| input.consume_key(Modifiers::NONE, *key)) {
                (self.chosen, self.is_going) = (place, true);
            }
        }
        let is_pressed = |key| ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        if is_pressed(Key::ArrowDown) {
            self.chosen = (self.chosen + 1).min(self.items.len().saturating_sub(1));
        }
        if is_pressed(Key::ArrowUp) {
            self.chosen = self.chosen.saturating_sub(1);
        }
        if is_pressed(Key::Delete) {
            self.take_out();
        }
        if self.items.is_empty() {
            ui.weak(words.get("Nothing was copied yet."));
        }
        list(ui, "clipboard", self.items.len(), |ui, place| {
            let name = KEYS[place].symbol_or_name().to_lowercase();
            let text = format!("{name}: {}", line(&self.items[place]));
            let row = Button::selectable(self.chosen == place, text).truncate();
            let row = ui.add(row);
            if row.clicked() {
                self.chosen = place;
            }
            self.is_going |= row.double_clicked();
        });
        ui.horizontal(|ui| {
            let button = Button::new(words.get("Remove"));
            if ui.add_enabled(self.can_accept(), button).clicked() {
                self.take_out();
            }
            ui.weak(words.get("The number or the letter of each one pastes it."));
        });
    }

    fn follow_up(&mut self, studio: &mut Studio, _: &Context) -> Result<(), String> {
        if std::mem::take(&mut self.is_lighter) {
            studio.copied.0.clone_from(&self.items);
        }
        Ok(())
    }

    fn accept(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        if let Some(text) = self.items.get(self.chosen) {
            studio.copied.keep(text);
            studio.put_in(ctx, text);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_is_shown_on_one_line() {
        assert_eq!(line("a\tb\nc"), "a→b c");
        assert_eq!(line(&"é".repeat(600)).chars().count(), SHOWN);
    }
}
