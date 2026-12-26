//! The source of one file, coloured, in a text field.

use std::hash::{DefaultHasher, Hash, Hasher};

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{Color32, FontId, TextStyle, Ui};

use crate::highlight::{Language, Token, spans};

/// The colouring last made, which every frame asks for and only a change makes
/// anew.
#[derive(Default)]
pub struct Colouring {
    key: u64,
    job: LayoutJob,
}

impl Colouring {
    pub fn job(&mut self, ui: &Ui, text: &str, language: Language) -> LayoutJob {
        let font = TextStyle::Monospace.resolve(ui.style());
        let dark = ui.visuals().dark_mode;
        let mut hasher = DefaultHasher::new();
        (text, language, dark, &font).hash(&mut hasher);
        let key = hasher.finish();
        if self.key != key || self.job.text != text {
            *self = Self { key, job: colour(text, language, dark, &font) };
        }
        self.job.clone()
    }
}

fn colour(text: &str, language: Language, dark: bool, font: &FontId) -> LayoutJob {
    let mut job = LayoutJob::default();
    for (range, token) in spans(text, language) {
        job.append(&text[range], 0.0, TextFormat::simple(font.clone(), shade(token, dark)));
    }
    job
}

fn shade(token: Token, dark: bool) -> Color32 {
    let (on_light, on_dark) = match token {
        Token::Plain => (0x1f1f1f, 0xdcdcdc),
        Token::Comment => (0x4d7a3a, 0x7fb069),
        Token::Name => (0x1f4fbf, 0x7aa7ff),
        Token::Key => (0x9a3412, 0xe8a87c),
        Token::Value => (0x86198f, 0xd9a0e8),
        Token::Special => (0x0f766e, 0x5fd0c5),
    };
    let [_, red, green, blue] = u32::to_be_bytes(if dark { on_dark } else { on_light });
    Color32::from_rgb(red, green, blue)
}
