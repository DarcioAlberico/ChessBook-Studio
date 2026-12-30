//! The clips in a panel beside the source.

use eframe::egui::{Button, CollapsingHeader, ScrollArea, TextEdit, Ui};

use crate::saved::Rows;
use crate::{Command, Studio, format, outline};

#[derive(Default)]
pub struct Clips {
    pub is_shown: bool,
    /// Whether the keyboard goes to the field of the filter.
    pub takes_keyboard: bool,
    filter: String,
}

impl Studio {
    /// Gives the clip to put in the text, if one was clicked.
    pub(crate) fn clips_pane(&mut self, ui: &mut Ui) -> Option<Command> {
        let words = &self.words;
        ui.strong(words.get("Clips"));
        ui.separator();
        let name = words.get("Filter");
        let filter = TextEdit::singleline(&mut self.clips.filter).hint_text(name);
        let filter = ui.add(filter.desired_width(f32::INFINITY)).accessible_name(name);
        if std::mem::take(&mut self.clips.takes_keyboard) {
            filter.request_focus();
        }
        let has_text = self.open.as_mut().is_some_and(|open| open.editor().is_some());
        let rows = match self.saved.clips.rows() {
            Ok(rows) => rows,
            Err(problem) => {
                ui.label(problem);
                return None;
            }
        };
        let filter = self.clips.filter.to_lowercase();
        let mut chosen = None;
        ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            ui.add_enabled_ui(has_text, |ui| {
                if filter.is_empty() {
                    chosen = branch(ui, rows, 0..rows.len());
                } else {
                    for (at, row) in rows.iter().enumerate() {
                        let is_it = row.item.name.to_lowercase().contains(&filter);
                        if is_it && !row.item.is_group {
                            chosen = clip(ui, rows, at).or(chosen);
                        }
                    }
                }
            });
        });
        chosen.map(|at| Command::Format(format::Act::Clip(at)))
    }
}

/// Every clip, in a menu that has little room.
pub fn entries(ui: &mut Ui, rows: &Rows) -> Option<usize> {
    let area = ScrollArea::vertical().max_height(320.0);
    area.show(ui, |ui| branch(ui, rows, 0..rows.len())).inner
}

fn clip(ui: &mut Ui, rows: &Rows, at: usize) -> Option<usize> {
    let item = &rows[at].item;
    let row = ui.add(Button::new(&item.name).frame_when_inactive(false));
    row.on_hover_text(&item.texts[0]).clicked().then_some(at)
}

fn branch(ui: &mut Ui, rows: &Rows, range: std::ops::Range<usize>) -> Option<usize> {
    let mut chosen = None;
    let mut at = range.start;
    while at < range.end {
        let own = outline::branch(rows, at);
        if rows[at].item.is_group {
            let group = CollapsingHeader::new(&rows[at].item.name).id_salt(at);
            let inside = group.show(ui, |ui| branch(ui, rows, at + 1..own.end));
            chosen = inside.body_returned.flatten().or(chosen);
        } else {
            chosen = clip(ui, rows, at).or(chosen);
        }
        at = own.end;
    }
    chosen
}
