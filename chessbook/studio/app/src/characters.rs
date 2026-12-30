//! The window with the letters and signs a keyboard has no keys for.

use eframe::egui::{Button, Context, Grid, Modifiers, RichText, ScrollArea, Window, vec2};

use crate::Studio;

/// Sigil's, a line for each: what is put in the text, what the button shows if
/// it is something else, how the entity is called, and what it is. An empty
/// line is a gap, and "--" begins another group.
const LIST: &str = include_str!("characters.txt");

/// How many each group has in a row.
const WIDTHS: [usize; 4] = [6, 12, 10, 12];

struct Character {
    new: &'static str,
    shown: &'static str,
    entity: &'static str,
    /// In English.
    name: &'static str,
}

fn groups() -> impl Iterator<Item = Vec<Option<Character>>> {
    LIST.trim_end().split("\n--\n").map(|group| group.lines().map(read).collect())
}

fn read(line: &'static str) -> Option<Character> {
    let mut cells = line.split('\t');
    let mut next = || cells.next().filter(|cell| !cell.is_empty());
    let new = next()?;
    let shown = next().unwrap_or(new);
    Some(Character { new, shown, entity: next().unwrap_or(""), name: next().unwrap_or("") })
}

/// The entity of a letter and what it is, in English.
pub fn named(letter: char) -> Option<(&'static str, &'static str)> {
    let mut own = [0; 4];
    let own: &str = letter.encode_utf8(&mut own);
    let is_it = |it: &Character| it.new == own || it.new == format!("&#{};", letter as u32);
    let found = LIST.lines().filter_map(read).find(is_it)?;
    Some((found.entity, found.name))
}

impl Studio {
    /// Stays open while the user writes.
    pub(crate) fn show_characters(&mut self, ctx: &Context) {
        if !self.shows_characters {
            return;
        }
        let words = &self.words;
        let mut chosen = None;
        let title = words.get("Insert Special Character");
        let window = Window::new(title).open(&mut self.shows_characters).resizable(false);
        window.show(ctx, |ui| {
            ScrollArea::vertical().max_height(420.0).show(ui, |ui| {
                for (place, (group, width)) in groups().zip(WIDTHS).enumerate() {
                    if place > 0 {
                        ui.separator();
                    }
                    Grid::new(("characters", place)).spacing(vec2(3.0, 3.0)).show(ui, |ui| {
                        for (index, character) in group.iter().enumerate() {
                            if let Some(Character { new, shown, entity, name }) = character {
                                let face = RichText::new(*shown).size(17.0);
                                let button = ui.add(Button::new(face).min_size(vec2(30.0, 28.0)));
                                let name = words.get(name);
                                let button = button.on_hover_text(format!("{name}\n{entity}"));
                                if button.accessible_name(name).clicked() {
                                    chosen = Some(*new);
                                }
                            } else {
                                ui.label("");
                            }
                            if (index + 1) % width == 0 {
                                ui.end_row();
                            }
                        }
                    });
                }
            });
        });
        if let Some(new) = chosen {
            if ctx.input(|input| input.modifiers.contains(Modifiers::COMMAND)) {
                self.shows_characters = false;
            }
            self.put_in(ctx, new);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_character_of_sigil_is_there() {
        let groups: Vec<_> = groups().collect();
        assert_eq!(groups.iter().map(Vec::len).collect::<Vec<_>>(), [6, 124, 50, 69]);
        let space = groups[0][0].as_ref().unwrap();
        assert_eq!((space.new, space.shown, space.entity), ("\u{A0}", "nbsp", "&nbsp;"));
        assert!(groups.iter().flatten().flatten().all(|it| !it.name.is_empty()));
    }
}
