//! How large the source, the page and the pictures are, and what else the View
//! menu does: which panels there are and which one has the keyboard.

use eframe::egui::{Context, Key, MenuBar, Modifiers, Ui};
use serde::{Deserialize, Serialize};

use crate::templates::PAGE_SHEETS;
use crate::{CTRL, CTRL_ALT, Command, Entry, Studio, entry, format, plain, show_entries};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Way {
    In,
    Out,
    Reset,
}

/// What can have the keyboard.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Pane {
    Source,
    Files,
    Page,
    Clips,
    Contents,
}

pub const ZOOM: [Entry; 3] = [
    entry("Zoom In", Command::Zoom(Way::In), CTRL, Key::Equals),
    entry("Zoom Out", Command::Zoom(Way::Out), CTRL, Key::Minus),
    entry("Zoom Reset", Command::Zoom(Way::Reset), CTRL, Key::Num0),
];

pub const TABS: [Entry; 5] = [
    entry("Next Tab", Command::Tab { is_back: false }, CTRL, Key::PageDown),
    entry("Previous Tab", Command::Tab { is_back: true }, CTRL, Key::PageUp),
    entry("Close Other Tabs", Command::CloseOtherTabs, CTRL_ALT, Key::W),
    entry("Next File", Command::File { is_back: false }, Modifiers::ALT, Key::PageDown),
    entry("Previous File", Command::File { is_back: true }, Modifiers::ALT, Key::PageUp),
];

pub const PANES: [Entry; 5] = [
    plain("Focus on BookBrowser", Command::Focus(Pane::Files)),
    plain("Focus on CodeView", Command::Focus(Pane::Source)),
    plain("Focus on Preview", Command::Focus(Pane::Page)),
    plain("Focus on Clips Window", Command::Focus(Pane::Clips)),
    plain("Focus on Table of Contents", Command::Focus(Pane::Contents)),
];

/// What is of the page alone.
pub const PAGE: [Entry; 2] = [
    plain("Cycle Custom CSS", Command::CyclePageStyle),
    plain("Inspect Page", Command::InspectPage),
];

/// One is the usual size.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Zooms {
    pub source: f32,
    pub page: f32,
    pub picture: f32,
}

impl Default for Zooms {
    fn default() -> Zooms {
        Zooms { source: 1.0, page: 1.0, picture: 1.0 }
    }
}

const LEAST: f32 = 0.1;
const MOST: f32 = 5.0;

/// The next size that way, a tenth from the nearest whole one.
pub fn step(present: f32, way: Way) -> f32 {
    let tenths = (present * 10.0).round();
    let tenths = match way {
        Way::In => tenths + 1.0,
        Way::Out => tenths - 1.0,
        Way::Reset => 10.0,
    };
    (tenths / 10.0).clamp(LEAST, MOST)
}

/// The size after the wheel turned with Ctrl held.
pub fn turned(ui: &Ui, present: f32) -> f32 {
    let delta = ui.input(|input| input.zoom_delta());
    if delta == 1.0 { present } else { (present * delta).clamp(LEAST, MOST) }
}

/// As the user reads it.
pub fn told(zoom: f32) -> String {
    format!("{}%", (zoom * 100.0).round())
}

impl Studio {
    /// Zooms the page if it has the keyboard, and else what is being edited.
    pub(crate) fn zoom(&mut self, way: Way) {
        if self.is_in_page {
            return self.zoom_page(way);
        }
        let is_picture = self.open.as_mut().is_some_and(|open| open.editor().is_none());
        let zoom = if is_picture { &mut self.zooms.picture } else { &mut self.zooms.source };
        *zoom = step(*zoom, way);
    }

    pub(crate) fn zoom_page(&mut self, way: Way) {
        self.zooms.page = step(self.zooms.page, way);
    }

    pub(crate) fn focus(&mut self, ctx: &Context, pane: Pane) {
        match pane {
            Pane::Source => {
                self.preview.leave();
                self.back_to_text = true;
            }
            Pane::Files => {
                self.hidden_files = false;
                if let Some(open) = &mut self.open {
                    (open.reveals, open.takes_keyboard) = (true, true);
                }
            }
            Pane::Page => {
                self.hidden_page = false;
                self.preview.enter();
            }
            Pane::Clips => {
                self.clips.is_shown = true;
                self.clips.takes_keyboard = true;
            }
            Pane::Contents => {
                self.toc.is_shown = true;
                self.toc.takes_keyboard = true;
            }
        }
        ctx.request_repaint();
    }

    pub(crate) fn view_menu(&mut self, ui: &mut Ui) -> Option<Command> {
        let words = &self.words;
        for (label, hidden) in
            [("Book Browser", &mut self.hidden_files), ("Preview", &mut self.hidden_page)]
        {
            let mut shown = !*hidden;
            if ui.checkbox(&mut shown, words.get(label)).changed() {
                *hidden = !shown;
            }
        }
        ui.checkbox(&mut self.toc.is_shown, words.get("Table of Contents"));
        ui.checkbox(&mut self.clips.is_shown, words.get("Clips"));
        format::buttons_box(ui, words, &mut self.manner);
        ui.separator();
        let has_book = self.open.is_some();
        let chosen = show_entries(ui, words, &self.keys, &ZOOM, |_| has_book);
        ui.separator();
        let chosen = show_entries(ui, words, &self.keys, &TABS, |_| has_book).or(chosen);
        ui.separator();
        let is_there = |command| self.can_do_to_page(command);
        let chosen = show_entries(ui, words, &self.keys, &PAGE, is_there).or(chosen);
        ui.separator();
        let is_there = |command| has_book || command == Command::Focus(Pane::Clips);
        show_entries(ui, words, &self.keys, &PANES, is_there).or(chosen)
    }

    fn can_do_to_page(&self, command: Command) -> bool {
        let has_page = self.open.as_ref().is_some_and(|open| open.page.is_some());
        has_page && !self.hidden_page && (command != Command::InspectPage || cfg!(windows))
    }

    /// Has the page wear the next style sheet of the user, or none after the
    /// last.
    pub(crate) fn cycle_page_style(&mut self) {
        let sheets = self.page_sheets();
        if sheets.is_empty() {
            let folder = self.plugins.user.join(PAGE_SHEETS[0]);
            let said = "Write a style sheet for the page in %1 to have it used here.";
            self.status = self.words.with(said, &folder.display().to_string());
            return;
        }
        self.page_style = (self.page_style + 1) % (sheets.len() + 1);
        // It is part of what the page wears.
        self.preview.worn = None;
        self.status = match self.page_style {
            0 => self.words.get("The page has no style of yours.").to_string(),
            place => self.words.with("Style of the page: %1", sheets[place - 1].0),
        };
    }

    /// The name of the panel of the page, and what makes the page larger or
    /// smaller.
    pub(crate) fn page_heading(&self, ui: &mut Ui) -> Option<Command> {
        let mut chosen = None;
        MenuBar::new().ui(ui, |ui| {
            ui.strong(self.words.get("Preview"));
            ui.separator();
            let zoom = told(self.zooms.page);
            for (face, label, way) in [
                ("➖", "Make the page smaller", Way::Out),
                (zoom.as_str(), "Page in its own size", Way::Reset),
                ("➕", "Make the page larger", Way::In),
            ] {
                let label = self.words.get(label);
                let name = match way {
                    Way::Reset => format!("{label} ({zoom})"),
                    _ => label.to_string(),
                };
                let button = ui.button(face).on_hover_text(label).accessible_name(name);
                if button.clicked() {
                    chosen = Some(Command::ZoomPage(way));
                }
            }
        });
        chosen
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zoom_goes_by_tenths_and_not_too_far() {
        assert_eq!(step(1.0, Way::In), 1.1);
        assert_eq!(step(1.26, Way::Out), 1.2);
        assert_eq!(step(3.3, Way::Reset), 1.0);
        assert_eq!((step(5.0, Way::In), step(0.1, Way::Out)), (5.0, 0.1));
        assert_eq!(told(1.1), "110%");
    }
}
