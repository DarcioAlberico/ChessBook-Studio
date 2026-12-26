//! The colours of a source file.

use std::ops::Range;

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{Color32, FontId};

use crate::highlight::{Language, Span, Token, spans};

/// What each stretch of the text is, which only a change of the text makes anew.
pub struct Colouring {
    language: Language,
    spans: Vec<Span>,
}

impl Colouring {
    pub fn new(text: &str, language: Language) -> Colouring {
        Colouring { language, spans: spans(text, language) }
    }

    pub fn update(&mut self, text: &str) {
        self.spans = spans(text, self.language);
    }

    /// `range` of the text in one row, whatever its width.
    pub fn row(&self, text: &str, range: Range<usize>, look: &Look) -> LayoutJob {
        let mut job = LayoutJob { break_on_newline: false, ..LayoutJob::default() };
        let first = self.spans.partition_point(|(span, _)| span.end <= range.start);
        for (span, token) in &self.spans[first..] {
            if span.start >= range.end {
                break;
            }
            let part = span.start.max(range.start)..span.end.min(range.end);
            job.append(&text[part], 0.0, look.format(shade(*token, look.dark)));
        }
        if job.sections.is_empty() {
            // Not even nothing has a height without a letter to take it from.
            job.append("", 0.0, look.format(Color32::TRANSPARENT));
        }
        job
    }
}

/// How the letters are drawn.
#[derive(Clone, Debug, PartialEq)]
pub struct Look {
    pub font: FontId,
    pub row_height: f32,
    pub dark: bool,
}

impl Look {
    fn format(&self, colour: Color32) -> TextFormat {
        let line_height = Some(self.row_height);
        TextFormat { line_height, ..TextFormat::simple(self.font.clone(), colour) }
    }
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
