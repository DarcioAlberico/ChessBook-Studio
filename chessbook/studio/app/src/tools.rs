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
    /// Only the chapter in sight.
    MendThis(Mending),
    Check,
    Styles,
    UnusedMedia,
    UnusedSelectors,
    Reports,
    Restructure,
    StandardNames,
    /// Has the ids of the package be made of the names of the files.
    Ids,
    /// And the points of the NCX in the order they are.
    Renumber,
    MediaTypes,
    /// Opens the chapter in the program the user has for them.
    Outside,
    /// Each rule in a line of its own, or in several.
    Reformat {
        is_one_line: bool,
    },
    Properties,
    Ncx,
    DropNcx,
    /// Whether the navigation is read, and in its turn.
    ReadNav(Option<bool>),
}

/// The keys are Sigil's.
pub const TOOLS: [Entry; 16] = [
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
    entry(
        "Launch External Xhtml Editor",
        Command::Tool(Tool::Outside),
        eframe::egui::Modifiers::NONE,
        Key::F2,
    ),
];

pub const INDEXING: [Entry; 4] = [
    entry("Index Editor...", Command::Tool(Tool::IndexWords), CTRL_ALT, Key::I),
    plain("Add To Index Editor", Command::Tool(Tool::AddToIndex)),
    entry("Mark For Index", Command::Tool(Tool::MarkForIndex), CTRL_SHIFT, Key::X),
    plain("Create Index", Command::Tool(Tool::Index)),
];

pub const TYPES: [Entry; 5] = [
    plain("Restructure Epub to Sigil Norm", Command::Tool(Tool::Restructure)),
    plain("Use Standard File Extensions", Command::Tool(Tool::StandardNames)),
    plain("Rebase OPF Manifest IDs on Current Filenames", Command::Tool(Tool::Ids)),
    plain("Update OPF Manifest Media Types", Command::Tool(Tool::MediaTypes)),
    plain("Renumber TOC Entries", Command::Tool(Tool::Renumber)),
];

pub const REFORMAT: [Entry; 2] = [
    plain("Multiple Lines Per Style", Command::Tool(Tool::Reformat { is_one_line: false })),
    plain("Single Line Per Style", Command::Tool(Tool::Reformat { is_one_line: true })),
];

pub const OF_EPUB3: [Entry; 6] = [
    plain("Update Manifest Properties", Command::Tool(Tool::Properties)),
    plain("Generate NCX/Guide for epub2 e-readers", Command::Tool(Tool::Ncx)),
    plain("Remove the NCX and Guide", Command::Tool(Tool::DropNcx)),
    plain("Remove Nav from Reading Order", Command::Tool(Tool::ReadNav(None))),
    plain("Add Nav to Reading Order", Command::Tool(Tool::ReadNav(Some(true)))),
    plain("Add Nav to Reading Order with linear=\"no\"", Command::Tool(Tool::ReadNav(Some(false)))),
];

/// Whether a tool can be used now.
pub fn can(open: &mut Open, tool: Tool) -> bool {
    match tool {
        Tool::Split | Tool::SplitMarker | Tool::MendThis(_) => is_in_chapter(open),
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
                    Ok(_) => {
                        let language = self.preferences.language_of_books();
                        self.dialog = Some(Opened::new(Metadata::new(book, language)));
                    }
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
            Tool::MendThis(mending) => {
                self.mend_this(ctx, mending);
                Ok(())
            }
            Tool::Check => {
                self.check_code();
                Ok(())
            }
            Tool::Styles => self.validate_styles(ctx),
            Tool::UnusedMedia => self.delete_unused_media(),
            Tool::UnusedSelectors => self.delete_unused_selectors(),
            Tool::Restructure => {
                self.question = Some(Question::Restructure);
                Ok(())
            }
            Tool::StandardNames => self.use_standard_names(ctx),
            Tool::Ids => self.rebase_ids(ctx),
            Tool::Renumber => {
                let done = self.alter(ctx, &BTreeMap::new(), Book::renumber_contents);
                done.map(|()| self.say("TOC entries renumbered."))
            }
            Tool::MediaTypes => self.update_media_types(ctx),
            Tool::Outside => self.open_chapter_outside(ctx),
            Tool::Reformat { is_one_line } => self.reformat_styles(ctx, is_one_line),
            Tool::Properties => self.update_properties(ctx),
            Tool::Ncx => self.make_ncx(ctx),
            Tool::DropNcx => self.drop_ncx(ctx),
            Tool::ReadNav(is_linear) => self.read_nav(ctx, is_linear),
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
        let title = self.words.written(title).to_string();
        let landmarks = self.words.written("Landmarks").to_string();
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

    /// Has the files be where Sigil would have them.
    pub(crate) fn restructure(&mut self, ctx: &Context) -> Result<(), String> {
        self.move_all(ctx, Book::standard_places)?;
        self.say("Restructure completed.");
        Ok(())
    }

    pub(crate) fn use_standard_names(&mut self, ctx: &Context) -> Result<(), String> {
        let count = self.move_all(ctx, Book::standard_names)?;
        self.status = self.words.with("Files renamed: %1", &count.to_string());
        Ok(())
    }

    fn move_all(
        &mut self,
        ctx: &Context,
        find: impl FnOnce(&Book) -> Result<BTreeMap<String, String>, Refusal>,
    ) -> Result<usize, String> {
        let Some(book) = self.book() else { return Ok(0) };
        let moves = find(book).map_err(|refusal| self.refused(&refusal))?;
        if !moves.is_empty() {
            self.alter(ctx, &moves, |book| book.move_files(&moves))?;
        }
        Ok(moves.len())
    }

    /// Writes the style sheets again in one way. Each can be undone in its
    /// editor.
    pub(crate) fn reformat_styles(
        &mut self,
        ctx: &Context,
        is_one_line: bool,
    ) -> Result<(), String> {
        let Some(open) = &mut self.open else { return Ok(()) };
        let paths = open.book.paths().filter(|path| open.book.kind(path) == Kind::Style);
        let paths: Vec<String> = paths.map(str::to_string).collect();
        let mut broken = Vec::new();
        for path in paths {
            let text = open.text(&path).into_owned();
            match studio_book::reformat(&text, is_one_line) {
                Some(new) => open.rewrite(&path, &new),
                None => broken.push(path),
            }
        }
        self.settle(ctx);
        if !broken.is_empty() {
            let said = "These stylesheets have braces or comments that do not match, and were \
                        left as they are:";
            let list = crate::browser::list(&broken);
            return Err(format!("{}{list}", self.words.get(said)));
        }
        self.say("Stylesheets reformatted.");
        Ok(())
    }

    pub(crate) fn update_properties(&mut self, ctx: &Context) -> Result<(), String> {
        self.alter(ctx, &BTreeMap::new(), Book::update_properties)?;
        self.say("OPF Manifest Properties Updated.");
        Ok(())
    }

    fn rebase_ids(&mut self, ctx: &Context) -> Result<(), String> {
        self.alter(ctx, &BTreeMap::new(), Book::rebase_ids)?;
        self.say("OPF Manifest IDs Rebased.");
        Ok(())
    }

    fn update_media_types(&mut self, ctx: &Context) -> Result<(), String> {
        self.alter(ctx, &BTreeMap::new(), Book::update_media_types)?;
        self.say("OPF Manifest Mimetypes Updated.");
        Ok(())
    }

    pub(crate) fn make_ncx(&mut self, ctx: &Context) -> Result<(), String> {
        self.alter(ctx, &BTreeMap::new(), Book::make_ncx)?;
        self.say("NCX and Guide generated.");
        Ok(())
    }

    pub(crate) fn drop_ncx(&mut self, ctx: &Context) -> Result<(), String> {
        self.alter(ctx, &BTreeMap::new(), Book::drop_ncx)?;
        self.say("NCX and Guide removed.");
        Ok(())
    }

    /// Has the page of the navigation be read in its turn, only when it is
    /// asked for, or not at all.
    pub(crate) fn read_nav(
        &mut self,
        ctx: &Context,
        is_linear: Option<bool>,
    ) -> Result<(), String> {
        self.alter(ctx, &BTreeMap::new(), |book| book.read_nav(is_linear))?;
        self.say(match is_linear {
            None => "Nav removed from OPF Spine.",
            Some(true) => "Nav added to OPF Spine.",
            Some(false) => "Nav added to OPF Spine with linear=\"no\"",
        });
        Ok(())
    }

    pub(crate) fn merge(&mut self, ctx: &Context, files: &[String]) -> Result<(), String> {
        let first = self.alter(ctx, &BTreeMap::new(), |book| book.merge(files))?;
        self.show_made(ctx, vec![first]);
        Ok(())
    }
}
