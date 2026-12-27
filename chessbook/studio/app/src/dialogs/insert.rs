//! The picture, the video or the sound to put in a chapter.

use std::collections::BTreeMap;

use eframe::egui::{Button, Context, Ui};
use studio_book::{Book, Kind, format, path};

use super::look::Look;
use super::{Dialog, field, list};
use crate::lang::Words;
use crate::open::Open;
use crate::{Ask, Studio};

pub struct Insert {
    files: Vec<(Kind, String)>,
    filter: String,
    chosen: Option<String>,
    look: Look,
    is_going: bool,
    /// Whether the user wants one that is not in the book.
    is_browsing: bool,
}

impl Insert {
    pub fn new(book: &Book) -> Insert {
        Insert {
            files: files(book),
            filter: String::new(),
            chosen: None,
            look: Look::default(),
            is_going: false,
            is_browsing: false,
        }
    }
}

fn is_media(kind: Kind) -> bool {
    matches!(kind, Kind::Image | Kind::Drawing | Kind::Audio | Kind::Video)
}

fn files(book: &Book) -> Vec<(Kind, String)> {
    let listing = book.listing().into_iter().filter(|(kind, _)| is_media(*kind));
    listing.flat_map(|(kind, files)| files.into_iter().map(move |it| (kind, it.into()))).collect()
}

/// The element that shows a file in the chapter `from`.
fn element(kind: Kind, from: &str, file: &str) -> String {
    let source = path::encode(&path::relative(path::folder(from), file));
    let name = studio_book::escape(path::name(file));
    match kind {
        Kind::Audio => format!("<audio controls=\"controls\" src=\"{source}\">{name}</audio>"),
        Kind::Video => format!("<video controls=\"controls\" src=\"{source}\">{name}</video>"),
        _ => format!("<img alt=\"{name}\" src=\"{source}\"/>"),
    }
}

impl Dialog for Insert {
    fn title(&self) -> &'static str {
        "Insert File"
    }

    fn can_accept(&self) -> bool {
        self.chosen.is_some()
    }

    fn wants_to_be_accepted(&mut self) -> bool {
        std::mem::take(&mut self.is_going) && self.can_accept()
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, book: Option<&Book>) {
        let Some(book) = book else { return };
        ui.horizontal(|ui| {
            let name = words.get("Filter");
            ui.label(name);
            field(ui, "insert filter", name, &mut self.filter, 240.0);
        });
        let filter = self.filter.to_lowercase();
        let is_shown = |file: &&(Kind, String)| file.1.to_lowercase().contains(&filter);
        let shown: Vec<_> = self.files.iter().filter(is_shown).collect();
        ui.columns(2, |columns| {
            let ui = &mut columns[0];
            list(ui, "insert", shown.len(), |ui, place| {
                let (_, path) = shown[place];
                let is_chosen = self.chosen.as_ref() == Some(path);
                let row = ui.add(Button::selectable(is_chosen, path::name(path)));
                let row = row.on_hover_text(path);
                if row.clicked() {
                    self.chosen = Some(path.clone());
                }
                self.is_going |= row.double_clicked();
            });
            self.is_browsing = ui.button(words.get("Other File...")).clicked();
            if let Some(path) = &self.chosen
                && book.kind(path) == Kind::Image
            {
                self.look.show(&mut columns[1], words, book, path);
            }
        });
    }

    fn follow_up(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        if !std::mem::take(&mut self.is_browsing) {
            return Ok(());
        }
        let sources = (studio.ask)(&studio.words, Ask::Media);
        if sources.is_empty() {
            return Ok(());
        }
        let added =
            studio.alter(ctx, &BTreeMap::new(), |book| book.import(&sources, None, false))?;
        self.files = studio.book().map(files).unwrap_or_default();
        let is_there = |path: &String| self.files.iter().any(|(_, file)| file == path);
        self.chosen = added.into_iter().find(is_there).or(self.chosen.take());
        self.filter.clear();
        Ok(())
    }

    fn accept(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        let (Some(file), Some(open)) = (&self.chosen, &mut studio.open) else { return Ok(()) };
        let from = open.active_path().unwrap_or_default().to_string();
        let new = element(open.book.kind(file), &from, file);
        let editor = studio.open.as_mut().and_then(Open::editor);
        let edit = editor.and_then(|it| format::insert(it.text(), it.cursor().range(), &new));
        studio.make_edit(ctx, edit, "You cannot insert a file at this position.");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_shown_by_the_element_of_its_kind() {
        assert_eq!(
            element(Kind::Image, "O/Text/a.xhtml", "O/Images/b & c.png"),
            "<img alt=\"b &amp; c.png\" src=\"../Images/b%20%26%20c.png\"/>"
        );
        assert_eq!(
            element(Kind::Audio, "a.xhtml", "b.mp3"),
            "<audio controls=\"controls\" src=\"b.mp3\">b.mp3</audio>"
        );
    }
}
