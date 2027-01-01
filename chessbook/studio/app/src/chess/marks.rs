//! What is put in the chapters themselves: the diagrams that the author asked
//! for in the text, as `[[FEN: ...]]`, and what a translated book lost.

use std::collections::BTreeMap;

use eframe::egui::Context;
use sigil_chess::layout::placeholder::fill_with;
use sigil_chess::layout::recover::{is_protected, lichess_link, redraw, restore_headers};
use sigil_chess::render::svg::{RenderOptions, render_svg};
use studio_book::{Book, Kind};

use super::diagram::drawing_for;
use super::read::drawing_path;
use crate::open::Open;
use crate::{Question, Studio};

/// The chapters of a book, and the ones to work on.
pub struct Chapters {
    pub all: Vec<String>,
    pub selected: Vec<String>,
}

impl Chapters {
    pub fn of(open: &Open) -> Chapters {
        let is_chapter = |path: &str| open.book.kind(path) == Kind::Chapter;
        let all = open.book.paths().filter(|path| is_chapter(path)).map(str::to_string).collect();
        let mut selected = open.selection();
        selected.retain(|path| is_chapter(path));
        Chapters { all, selected }
    }

    /// Whether only some are meant. One is selected by being open; only more
    /// are a choice.
    pub fn is_choice(&self) -> bool {
        self.selected.len() > 1 && self.selected.len() < self.all.len()
    }

    fn meant(self) -> Vec<String> {
        if self.is_choice() { self.selected } else { self.all }
    }
}

/// The drawings that chapters now show, by where they are in the book.
struct Drawn<'a> {
    book: &'a Book,
    options: &'a RenderOptions,
    files: BTreeMap<String, Vec<u8>>,
}

impl Drawn<'_> {
    /// The figure for a chapter, whose drawing is noted.
    fn figure(&mut self, chapter: &str, fen: &str) -> Result<String, String> {
        let drawn = render_svg(fen, self.options).map_err(|error| error.message)?;
        let place = drawing_path(self.book, &drawn);
        let figure = drawing_for(&drawn, &place, chapter).figure();
        if !self.book.contains(&place) {
            self.files.insert(place, drawn.svg.into_bytes());
        }
        Ok(figure)
    }
}

impl Studio {
    /// Puts a diagram where each mark is, says so, and gives the marks that
    /// could not be read.
    pub(crate) fn fill_marks(&mut self, ctx: &Context) -> Result<Vec<String>, String> {
        self.settle(ctx);
        let open = self.open.as_ref().ok_or_else(String::new)?;
        let book = &open.book;
        let mut drawn = Drawn { book, options: &self.chess.diagram, files: BTreeMap::new() };
        let mut texts = Vec::new();
        let (mut placed, mut unreadable) = (0, Vec::new());
        for path in Chapters::of(open).meant() {
            let Some(text) = book.text(&path) else { continue };
            let filled = fill_with(&text, |fen| drawn.figure(&path, fen))?;
            let Some(filled) = filled else { continue };
            placed += filled.placed;
            unreadable.extend(filled.unreadable);
            if filled.placed > 0 {
                texts.push((path, filled.text));
            }
        }
        let drawings = drawn.files;
        self.add_drawings(ctx, drawings)?;
        self.rewrite_chapters(ctx, &texts);
        if placed == 0 && unreadable.is_empty() {
            self.say("There is no [[FEN: ...]] mark in the chapters.");
        } else {
            self.status = self.words.with("Diagrams put in place: %1", &placed.to_string());
        }
        Ok(unreadable)
    }

    fn add_drawings(
        &mut self,
        ctx: &Context,
        drawings: BTreeMap<String, Vec<u8>>,
    ) -> Result<(), String> {
        if drawings.is_empty() {
            return Ok(());
        }
        let drawings = drawings.into_iter().collect();
        self.alter(ctx, &BTreeMap::new(), |book| book.add_built(drawings))
    }

    /// Repairs a book that was translated elsewhere and came back without its
    /// games, from what its chapters say of them. Whether there was anything to
    /// repair.
    pub(crate) fn recover_chapters(&mut self, ctx: &Context) -> Result<bool, String> {
        self.settle(ctx);
        let open = self.open.as_ref().ok_or_else(String::new)?;
        let book = &open.book;
        let chapters = Chapters::of(open).all.into_iter();
        let chapters = chapters.filter_map(|path| Some((book.text(&path)?.to_string(), path)));
        let chapters: Vec<(String, String)> = chapters.collect();
        // Another book has nothing hidden in it, and is not to be touched.
        if !chapters.iter().any(|(text, _)| is_protected(text)) {
            return Ok(false);
        }
        let mut drawn = Drawn { book, options: &self.chess.diagram, files: BTreeMap::new() };
        let (mut texts, mut headers, mut diagrams) = (Vec::new(), 0, 0);
        for (text, path) in chapters {
            let (new, restored) = restore_headers(&text);
            let (new, placed) = redraw(&new, |fen| {
                let figure = drawn.figure(&path, fen).ok()?;
                Some(format!("{figure}\n{}", lichess_link(fen)))
            });
            (headers, diagrams) = (headers + restored, diagrams + placed);
            if restored + placed > 0 {
                texts.push((path, new));
            }
        }
        if texts.is_empty() {
            return Ok(false);
        }
        let drawings = drawn.files;
        self.add_drawings(ctx, drawings)?;
        self.rewrite_chapters(ctx, &texts);
        let said = "The book has lost its games, and was repaired from its chapters. Values of \
                    the headers: %1, diagrams: %2.";
        let said = self.words.with(said, &headers.to_string());
        self.status = said.replace("%2", &diagrams.to_string());
        Ok(true)
    }

    /// Gives chapters another text, each as a change that can be undone.
    pub(crate) fn rewrite_chapters(&mut self, ctx: &Context, chapters: &[(String, String)]) {
        let Some(open) = &mut self.open else { return };
        for (path, text) in chapters {
            open.rewrite(path, text);
        }
        open.settle(ctx.input(|input| input.time));
    }

    /// What there is to say of the marks that were left as they are.
    pub(crate) fn said_of_marks(&self, unreadable: &[String]) -> String {
        let said =
            "These marks do not have a position that can be read, and were left as they are:";
        format!("{}\n{}", self.words.get(said), unreadable.join("\n"))
    }

    pub(crate) fn marks_to_diagrams(&mut self, ctx: &Context) {
        match self.fill_marks(ctx) {
            Ok(unreadable) if unreadable.is_empty() => {}
            Ok(unreadable) => {
                let text = format!("{}\n\n{}", self.status, self.said_of_marks(&unreadable));
                self.question = Some(Question::Notice(text));
            }
            Err(reason) => self.question = Some(Question::Notice(self.words.told(&reason))),
        }
    }
}
