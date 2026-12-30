//! The colours of a source file.

use std::ops::Range;

use eframe::egui::text::{LayoutJob, TextFormat};
use eframe::egui::{Color32, FontId};

use crate::highlight::{Language, Span, spans};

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
            let [red, green, blue] = look.colours[*token as usize];
            job.append(&text[part], 0.0, look.format(Color32::from_rgb(red, green, blue)));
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
    pub colours: Colours,
}

impl Look {
    fn format(&self, colour: Color32) -> TextFormat {
        let line_height = Some(self.row_height);
        TextFormat { line_height, ..TextFormat::simple(self.font.clone(), colour) }
    }
}

/// One for each [`Token`], in their order.
pub type Colours = [[u8; 3]; 6];

/// The ones for a light window, and for a dark one.
pub const USUAL: [Colours; 2] = [
    [
        [0x1f, 0x1f, 0x1f],
        [0x4d, 0x7a, 0x3a],
        [0x1f, 0x4f, 0xbf],
        [0x9a, 0x34, 0x12],
        [0x86, 0x19, 0x8f],
        [0x0f, 0x76, 0x6e],
    ],
    [
        [0xdc, 0xdc, 0xdc],
        [0x7f, 0xb0, 0x69],
        [0x7a, 0xa7, 0xff],
        [0xe8, 0xa8, 0x7c],
        [0xd9, 0xa0, 0xe8],
        [0x5f, 0xd0, 0xc5],
    ],
];
