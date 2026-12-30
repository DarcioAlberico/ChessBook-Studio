//! What is done to the book as a whole: its contents, its cover, its index, and
//! chapters cut and put together.

use std::collections::BTreeMap;

use eframe::egui::{Context, Key};
use studio_book::{Book, Kind, Mending, Page, Refusal, SPLIT_MARKER, Titles, Word, path};

use crate::dialogs::{Contents, Cover, Headings, Index, Mark, Metadata, Opened, Reports};
use crate::editor::Cursor;
use crate::open::Open;
use crate::{CTRL, CTRL_ALT, CTRL_SHIFT, Command, Entry, Question, Studio, entry, plain};

#[derive(Clone, Copy, PartialEq)]
pub enum Tool {
    Metadata,
    Cover,
    Headings,
    Contents,
    ContentsPage,
    IndexWords,
    AddToIndex,
    MarkForIndex,
    Index,
    Split,
    SplitMarker,
    SplitAtMarkers,
    Prettify,
    Mend,
    Check,
    Styles,
    UnusedMedia,
    UnusedSelectors,
    Reports,
}

/// The keys are Sigil's.
pub const TOOLS: [Entry; 19] = [
    entry(
        "Metadata Editor...",
        Command::Tool(Tool::Metadata),
        eframe::egui::Modifiers::NONE,
        Key::F8,
    ),
    plain("Add Cover...", Command::Tool(Tool::Cover)),
    entry("Generate Table Of Contents...", Command::Tool(Tool::Headings), CTRL, Key::T),
    plain("Edit Table Of Contents...", Command::Tool(Tool::Contents)),
    plain("Create HTML from Table Of Contents", Command::Tool(Tool::ContentsPage)),
    entry("Index Editor...", Command::Tool(Tool::IndexWords), CTRL_ALT, Key::I),
    plain("Add To Index Editor", Command::Tool(Tool::AddToIndex)),
    entry("Mark For Index", Command::Tool(Tool::MarkForIndex), CTRL_SHIFT, Key::X),
    plain("Create Index", Command::Tool(Tool::Index)),
    entry("Split At Cursor", Command::Tool(Tool::Split), CTRL, Key::Enter),
    entry("Insert Split Marker", Command::Tool(Tool::SplitMarker), CTRL_SHIFT, Key::Enter),
    entry(
        "Split At Markers",
        Command::Tool(Tool::SplitAtMarkers),
        eframe::egui::Modifiers::NONE,
        Key::F6,
    ),
    plain("Mend and Prettify All HTML Files", Command::Tool(Tool::Prettify)),
    plain("Mend All HTML Files", Command::Tool(Tool::Mend)),
    entry(
        "Well-Formed Check EPUB",
        Command::Tool(Tool::Check),
        eframe::egui::Modifiers::NONE,
        Key::F7,
    ),
    plain("Validate Stylesheets With W3C", Command::Tool(Tool::Styles)),
    plain("Delete Unused Media Files...", Command::Tool(Tool::UnusedMedia)),
    plain("Delete Unused Stylesheet Selectors...", Command::Tool(Tool::UnusedSelectors)),
    entry("Reports...", Command::Tool(Tool::Reports), CTRL_SHIFT, Key::R),
];

/// Whether a tool can be used now.
pub fn can(open: &mut Open, tool: Tool) -> bool {
    match tool {
        Tool::Split | Tool::SplitMarker => is_in_chapter(open),
        Tool::MarkForIndex | Tool::AddToIndex => {
            is_in_chapter(open) && open.editor().is_some_and(|editor| !editor.cursor().is_empty())
        }
        _ => true,
    }
}

fn is_in_chapter(open: &Open) -> bool {
    open.active_path().is_some_and(|path| open.book.kind(path) == Kind::Chapter)
}

impl Studio {
    pub(crate) fn say(&mut self, english: &str) {
        self.status = self.words.get(english).to_string();
    }

    /// Changes the book and has what is open follow, or says why it is not to
    /// be.
    pub(crate) fn alter<T>(
        &mut self,
        ctx: &Context,
        moves: &BTreeMap<String, String>,
        act: impl FnOnce(&mut Book) -> Result<T, Refusal>,
    ) -> Result<T, String> {
        let done = match &mut self.open {
            Some(open) => open.change(ctx, moves, act),
            None => Err(Refusal::EmptyName),
        };
        done.map_err(|refusal| self.refused(&refusal))
    }

    pub(crate) fn use_tool(&mut self, ctx: &Context, tool: Tool) {
        self.settle(ctx);
        let Some(open) = &mut self.open else { return };
        if !can(open, tool) {
            return;
        }
        let book = &open.book;
        let done = match tool {
            Tool::Metadata => {
                // It would seem to say nothing, and lose what it says.
                match book.metadata() {
                    Ok(_) => self.dialog = Some(Opened::new(Metadata::new(book))),
                    Err(refusal) => {
                        self.question = Some(Question::Notice(self.refused(&refusal)));
                    }
                }
                Ok(())
            }
            Tool::Cover => {
                self.dialog = Some(Opened::new(Cover::new(book)));
                Ok(())
            }
            Tool::Headings => {
                self.dialog = Some(Opened::new(Headings::new(book)));
                Ok(())
            }
            Tool::Contents => {
                self.dialog = Some(Opened::new(Contents::new(book)));
                Ok(())
            }
            Tool::IndexWords => {
                self.dialog = Some(Opened::new(Index::new(self.index.clone())));
                Ok(())
            }
            Tool::MarkForIndex => {
                self.dialog = Some(Opened::new(Mark::new()));
                Ok(())
            }
            Tool::AddToIndex => {
                if let Some(editor) = open.editor() {
                    let text = editor.selected();
                    let pattern = fancy_regex::escape(text).into_owned();
                    // The expression is its own entry when it reads well.
                    let entry = if pattern == text { "" } else { text }.to_string();
                    self.index.push(Word { pattern, entry });
                }
                self.dialog = Some(Opened::new(Index::new(self.index.clone())));
                Ok(())
            }
            Tool::ContentsPage => self.remake(ctx, Page::Contents),
            Tool::Index => self.remake(ctx, Page::Index),
            Tool::Split => self.split(ctx),
            Tool::SplitMarker => self.insert_marker(ctx),
            Tool::SplitAtMarkers => self.split_at_markers(ctx),
            Tool::Prettify | Tool::Mend => {
                let is_plain = tool == Tool::Mend;
                self.mend(ctx, if is_plain { Mending::Mend } else { Mending::Prettify });
                Ok(())
            }
            Tool::Check => {
                self.check_code();
                Ok(())
            }
            Tool::Styles => self.validate_styles(ctx),
            Tool::UnusedMedia => self.delete_unused_media(),
            Tool::UnusedSelectors => self.delete_unused_selectors(),
            Tool::Reports => {
                self.dialog = Some(Opened::new(Reports::new(self.report)));
                Ok(())
            }
        };
        if let Err(reason) = done {
            self.question = Some(Question::Notice(reason));
        }
    }

    /// Makes a page, asking first about the one there is.
    fn remake(&mut self, ctx: &Context, page: Page) -> Result<(), String> {
        let present = self.book().and_then(|book| book.page(page));
        match present {
            Some(path) => {
                let text = self.words.with("The file %1 will be replaced.", path::name(&path));
                self.question = Some(Question::Remake { page, text });
                Ok(())
            }
            None => self.make_page(ctx, page),
        }
    }

    pub(crate) fn make_page(&mut self, ctx: &Context, page: Page) -> Result<(), String> {
        let words = self.index.clone();
        self.make(ctx, page, |book, titles| match page {
            Page::Index => book.make_index(&words, titles),
            _ => book.make_contents(titles).map(Some),
        })
    }

    /// Makes a page of the book with its words and shows it.
    pub(crate) fn make(
        &mut self,
        ctx: &Context,
        page: Page,
        act: impl FnOnce(&mut Book, Titles) -> Result<Option<String>, Refusal>,
    ) -> Result<(), String> {
        let title = match page {
            Page::Contents => "Table of Contents",
            Page::Index => "Index",
            Page::Cover => "Cover",
        };
        let title = self.words.get(title).to_string();
        let landmarks = self.words.get("Landmarks").to_string();
        let titles = Titles { page: &title, landmarks: &landmarks };
        match self.alter(ctx, &BTreeMap::new(), |book| act(book, titles))? {
            Some(path) => {
                self.show_made(ctx, vec![path]);
                Ok(())
            }
            None => {
                let nothing = "No text of the book is in the index editor or marked for the index.";
                Err(self.words.get(nothing).into())
            }
        }
    }

    fn show_made(&mut self, ctx: &Context, paths: Vec<String>) {
        if let (Some(open), Some(first)) = (&mut self.open, paths.first()) {
            // What it says is of something before.
            self.status.clear();
            open.show_file(ctx, first);
            open.reveal(paths);
        }
    }

    fn split(&mut self, ctx: &Context) -> Result<(), String> {
        let Some(open) = &mut self.open else { return Ok(()) };
        let Some(path) = open.active_path().map(str::to_string) else { return Ok(()) };
        let at = open.editor().map_or(0, |editor| editor.cursor().head);
        let new = self.alter(ctx, &BTreeMap::new(), |book| book.split(&path, at))?;
        self.show_made(ctx, vec![new]);
        Ok(())
    }

    fn insert_marker(&mut self, ctx: &Context) -> Result<(), String> {
        let Some(editor) = self.open.as_mut().and_then(Open::editor) else { return Ok(()) };
        let at = editor.cursor().head;
        let is_in_tag = editor.text()[..at].rfind('<') > editor.text()[..at].rfind('>');
        if is_in_tag {
            return Err(self.words.get("File cannot be split at this position.").into());
        }
        editor.replace_found(at..at, SPLIT_MARKER, Cursor::at(at + SPLIT_MARKER.len()));
        ctx.memory_mut(|memory| memory.request_focus(editor.id()));
        Ok(())
    }

    fn split_at_markers(&mut self, ctx: &Context) -> Result<(), String> {
        let new = self.alter(ctx, &BTreeMap::new(), Book::split_at_markers)?;
        if new.is_empty() {
            return Err(self.words.get("There are no split markers in the chapters.").into());
        }
        let said = self.words.with("Files added: %1", &new.len().to_string());
        self.show_made(ctx, new);
        self.status = said;
        Ok(())
    }

    pub(crate) fn merge(&mut self, ctx: &Context, files: &[String]) -> Result<(), String> {
        let first = self.alter(ctx, &BTreeMap::new(), |book| book.merge(files))?;
        self.show_made(ctx, vec![first]);
        Ok(())
    }
}
