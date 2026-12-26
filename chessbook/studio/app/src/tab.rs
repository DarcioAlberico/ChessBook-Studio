//! One open file of the book.

use eframe::egui::{
    Align, ColorImage, Id, Image, Layout, ScrollArea, TextBuffer, TextEdit, TextureHandle,
    TextureOptions, Ui, vec2,
};
use studio_book::{Book, Kind};

use crate::editor::Colouring;
use crate::highlight::Language;
use crate::lang::Words;

pub struct Tab {
    pub path: String,
    id: Id,
    content: Content,
}

enum Content {
    Source { text: String, language: Language, colouring: Colouring, place: Option<Place> },
    Picture(TextureHandle),
    Nothing,
}

/// Where the cursor is, counted from one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub line: usize,
    pub column: usize,
}

impl Tab {
    /// `shelf` tells this book from others opened before it, whose undo history
    /// is not to come back in a file of the same name.
    pub fn new(ui: &Ui, book: &Book, path: &str, shelf: u64) -> Tab {
        let kind = book.kind(path);
        let picture = (kind == Kind::Image)
            .then(|| image::load_from_memory(&book.bytes(path)?).ok())
            .flatten();
        let content = if let Some(picture) = picture {
            let limit = ui.ctx().input(|input| input.max_texture_side) as u32;
            let picture = if picture.width().max(picture.height()) > limit {
                picture.thumbnail(limit, limit)
            } else {
                picture
            };
            let pixels = picture.to_rgba8();
            let size = [pixels.width() as usize, pixels.height() as usize];
            let pixels = ColorImage::from_rgba_unmultiplied(size, &pixels);
            Content::Picture(ui.ctx().load_texture(path, pixels, TextureOptions::LINEAR))
        } else if let Some(text) = book.text(path) {
            let language = match kind {
                Kind::Style => Language::Css,
                _ if text.trim_start().starts_with('<') => Language::Xml,
                _ => Language::None,
            };
            Content::Source { text, language, colouring: Colouring::default(), place: None }
        } else {
            Content::Nothing
        };
        Tab { path: path.to_string(), id: Id::unique(("tab", shelf, path)), content }
    }

    pub fn place(&self) -> Option<Place> {
        match &self.content {
            Content::Source { place, .. } => *place,
            _ => None,
        }
    }

    pub fn text(&self) -> &str {
        match &self.content {
            Content::Source { text, .. } => text,
            _ => "",
        }
    }

    /// Shows the file and tells whether the user has just changed its text.
    pub fn show(&mut self, ui: &mut Ui, words: &Words) -> bool {
        match &mut self.content {
            Content::Source { text, language, colouring, place } => {
                let mut layouter = |ui: &Ui, text: &dyn TextBuffer, width: f32| {
                    let mut job = colouring.job(ui, text.as_str(), *language);
                    job.wrap.max_width = width;
                    ui.fonts_mut(|fonts| fonts.layout_job(job))
                };
                let output = ScrollArea::vertical()
                    .id_salt(self.id)
                    .auto_shrink(false)
                    .show(ui, |ui| {
                        let height = ui.available_height();
                        TextEdit::multiline(text)
                            .id(self.id)
                            .code_editor()
                            .desired_width(f32::INFINITY)
                            .min_size(vec2(0.0, height))
                            .layouter(&mut layouter)
                            .show(ui)
                    })
                    .inner;
                // A screen reader says which file is being edited.
                let name = self.path.as_str();
                ui.ctx().accesskit_node_builder(self.id, |node| node.set_label(name));
                if let Some(range) = output.cursor_range {
                    *place = Some(find_place(text, range.primary.index.into()));
                }
                output.response.changed()
            }
            Content::Picture(texture) => {
                let [width, height] = texture.resolution();
                ui.with_layout(Layout::top_down(Align::Center), |ui| {
                    ui.weak(format!("{width} × {height}"));
                    ui.add(Image::new(&*texture).alt_text(&self.path).shrink_to_fit());
                });
                false
            }
            Content::Nothing => {
                ui.centered_and_justified(|ui| {
                    ui.weak(words.get("This file has no text or image to show."))
                });
                false
            }
        }
    }
}

fn find_place(text: &str, cursor: usize) -> Place {
    let mut place = Place { line: 1, column: 1 };
    for letter in text.chars().take(cursor) {
        if letter == '\n' {
            place = Place { line: place.line + 1, column: 1 };
        } else {
            place.column += 1;
        }
    }
    place
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_place_counts_letters_and_not_bytes() {
        assert_eq!(find_place("é\nção", 0), Place { line: 1, column: 1 });
        assert_eq!(find_place("é\nção", 4), Place { line: 2, column: 3 });
        assert_eq!(find_place("é\n", 99), Place { line: 2, column: 1 });
    }
}
