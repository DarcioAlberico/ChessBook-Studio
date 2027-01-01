//! The open book and what is being done to it: its tabs, the text of each file,
//! and the searches that go through them.

use std::borrow::Cow;
use std::collections::{BTreeMap, HashMap};
use std::ops::Range;
use std::path::PathBuf;

use eframe::egui::{Context, Id, Modifiers};
use studio_book::{Book, Kind, Refusal, markup};

use crate::Command;
use crate::editor::{Cursor, Editor, Former, Place};
use crate::find::Scope;
use crate::functions::Found;
use crate::highlight::Language;
use crate::outside::Outside;
use crate::picture::Pictures;
use crate::search::{Change, Finder, join};
use crate::tab::Tab;
use crate::turns::{Formers, Turns};

pub struct Open {
    pub book: Book,
    /// Nothing for a book that was never saved.
    pub path: Option<PathBuf>,
    pub tabs: Vec<Tab>,
    pub active: usize,
    /// The chapter or drawing last looked at, which the page keeps while a
    /// style sheet is edited.
    pub page: Option<String>,
    /// Where in the page a link that was followed leads.
    pub mark: String,
    /// When the text last changed, in the clock of the interface.
    pub changed_at: f64,
    /// The files selected in the Book Browser, in no order.
    pub selected: Vec<String>,
    /// Whether the Book Browser is to bring them into sight.
    pub reveals: bool,
    /// Whether the first of them gets the keyboard.
    pub takes_keyboard: bool,
    /// Whether the next search begins at the first file, wherever the cursor is.
    pub restarts: bool,
    /// The files that other programs have.
    pub outside: Outside,
    /// What was done to the pictures.
    pub pictures: Pictures,
    /// The changes to the whole book that can be taken back.
    pub turns: Turns,
    /// Where a selection with Shift begins.
    anchor: Option<String>,
    /// The active file when it was last seen to change.
    seen: Option<String>,
    /// Every file that was opened or changed, with what there is to undo. They
    /// outlive their tabs.
    editors: HashMap<String, Editor>,
    /// Tells this book from the ones opened before it.
    shelf: u64,
    /// How many editors there were, for each to have an id of its own.
    made: u64,
    spot: Option<Spot>,
}

/// Where the cursor of a file is in its page, for as long as neither changes.
struct Spot {
    path: String,
    revision: u64,
    head: usize,
    place: markup::Place,
}

/// A part of a file to search.
#[derive(Debug, PartialEq)]
struct Stretch {
    path: String,
    within: Range<usize>,
    /// Whether the search went past the end and began again to get here.
    again: bool,
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Found { again: bool },
    Nothing,
}

impl Open {
    pub fn new(book: Book, path: Option<PathBuf>, shelf: u64) -> Open {
        Open {
            book,
            path,
            tabs: Vec::new(),
            active: 0,
            page: None,
            mark: String::new(),
            changed_at: 0.0,
            selected: Vec::new(),
            reveals: false,
            takes_keyboard: false,
            restarts: false,
            outside: Outside::default(),
            pictures: Pictures::default(),
            turns: Turns::default(),
            anchor: None,
            seen: None,
            editors: HashMap::new(),
            shelf,
            made: 0,
            spot: None,
        }
    }

    /// Does something to the files of the book and has what is open follow.
    /// `moves` has the new path of each file that goes to another. It can be
    /// taken back with the rest of what the frame does.
    pub fn change<T>(
        &mut self,
        ctx: &Context,
        moves: &BTreeMap<String, String>,
        act: impl FnOnce(&mut Book) -> Result<T, Refusal>,
    ) -> Result<T, Refusal> {
        self.settle(ctx.input(|input| input.time));
        let before = self.book.clone();
        let (done, formers) = self.change_apart(ctx, moves, act)?;
        self.turns.begin(|| before);
        self.turns.go_on(moves, formers);
        Ok(done)
    }

    /// Does so without a way back, or with one of its own. Gives what there was
    /// to undo in the texts that changed.
    pub fn change_apart<T>(
        &mut self,
        ctx: &Context,
        moves: &BTreeMap<String, String>,
        act: impl FnOnce(&mut Book) -> Result<T, Refusal>,
    ) -> Result<(T, Formers), Refusal> {
        self.settle(ctx.input(|input| input.time));
        let done = act(&mut self.book)?;
        let formers = self.carry(ctx, moves);
        // Nobody is typing: the page need not wait.
        self.changed_at = f64::NEG_INFINITY;
        Ok((done, formers))
    }

    /// Ends what the frame did to the book, if it did anything.
    pub fn finish_turn(&mut self, now: f64) {
        if self.turns.has_begun() {
            self.settle(now);
            self.turns.finish(&self.book);
        }
    }

    /// Has the texts that only have to undo their last change for it be what
    /// the book says, so that they keep the others.
    pub fn reach(&mut self, moves: &BTreeMap<String, String>) {
        for (path, editor) in &mut self.editors {
            if let Some(text) = self.book.text(moves.get(path).unwrap_or(path)) {
                editor.step_to(&text);
            }
        }
    }

    /// Gives a text what there was to undo in it.
    pub fn recall(&mut self, path: &str, former: Former) {
        if let Some(editor) = self.editor_of(path) {
            editor.recall(former);
        }
    }

    /// Has what is open follow the files of the book, which are what they are
    /// now.
    pub fn follow(&mut self, ctx: &Context, moves: &BTreeMap<String, String>) {
        self.carry(ctx, moves);
    }

    /// Does so and gives what there was to undo in the texts that are others
    /// now, by the paths they had.
    pub fn carry(&mut self, ctx: &Context, moves: &BTreeMap<String, String>) -> Formers {
        self.outside.follow(moves);
        self.pictures.follow(moves);
        let book = &self.book;
        let now = |path: String| {
            Some(moves.get(&path).cloned().unwrap_or(path)).filter(|path| book.contains(path))
        };
        let mut formers = Formers::new();
        for (old, mut editor) in std::mem::take(&mut self.editors) {
            let new = now(old.clone());
            let former = match new.as_ref().map(|path| book.text(path)) {
                Some(Some(text)) => editor.renew(&text),
                Some(None) => None,
                None => editor.end(),
            };
            formers.extend(former.map(|former| (old, former)));
            self.editors.extend(new.map(|path| (path, editor)));
        }
        self.selected = std::mem::take(&mut self.selected).into_iter().filter_map(now).collect();
        self.anchor = self.anchor.take().and_then(now);
        self.seen = self.seen.take().and_then(now);
        self.page = self.page.take().and_then(now);
        self.spot = None;
        let paths: Vec<_> =
            self.tabs.iter_mut().map(|tab| now(std::mem::take(&mut tab.path))).collect();
        for (index, path) in paths.into_iter().enumerate().rev() {
            match path {
                // What it shows may be another.
                Some(path) if !self.tabs[index].is_source() => {
                    self.tabs[index] = Tab::new(ctx, &self.book, &path);
                }
                Some(path) => self.tabs[index].path = path,
                None => self.close(index),
            }
        }
        if let Some(path) = self.active_path().map(str::to_string) {
            self.show_file(ctx, &path);
        }
        formers
    }

    /// Selects a file as a click with these keys does.
    pub fn select(&mut self, path: &str, modifiers: Modifiers) {
        let from = self.anchor.clone().filter(|_| modifiers.shift);
        if let Some(from) = from {
            let files = self.listed();
            let place = |path: &str| files.iter().position(|file| file == path);
            if let (Some(from), Some(to)) = (place(&from), place(path)) {
                self.selected = files[from.min(to)..=from.max(to)].to_vec();
                return;
            }
        }
        if modifiers.command && self.selected.iter().any(|selected| selected == path) {
            self.selected.retain(|selected| selected != path);
        } else {
            if !modifiers.command {
                self.selected.clear();
            }
            self.selected.push(path.to_string());
        }
        self.anchor = Some(path.to_string());
    }

    /// Has the selection go to the active file when that is another, unless it
    /// is selected already.
    pub fn select_active(&mut self) {
        let active = self.active_path().map(str::to_string);
        if active != self.seen {
            if let Some(active) = active.as_ref().filter(|path| !self.selected.contains(path)) {
                self.select(active, Modifiers::NONE);
            }
            self.seen = active;
        }
    }

    /// Selects every file of the kinds that are selected.
    pub fn select_alike(&mut self) {
        let kinds: Vec<Kind> = self.selected.iter().map(|path| self.book.kind(path)).collect();
        self.selected = self.listed();
        self.selected.retain(|path| kinds.contains(&self.book.kind(path)));
    }

    /// Selects files and has them seen.
    pub fn reveal(&mut self, paths: Vec<String>) {
        self.anchor = paths.first().cloned();
        (self.selected, self.reveals) = (paths, true);
    }

    /// The selected files in the order they are listed.
    pub fn selection(&self) -> Vec<String> {
        let mut files = self.listed();
        files.retain(|path| self.selected.contains(path));
        files
    }

    fn listed(&self) -> Vec<String> {
        let listing = self.book.listing().into_iter();
        listing.flat_map(|(_, files)| files).map(str::to_string).collect()
    }

    /// The file listed after `files`, or before when they are the last.
    pub fn next_to(&self, files: &[String]) -> Option<String> {
        let listed = self.listed();
        let last = listed.iter().rposition(|path| files.contains(path))?;
        let mut others = listed[last + 1..].iter().chain(listed[..last].iter().rev());
        others.find(|path| !files.contains(path)).cloned()
    }

    /// The chapter a new one goes after.
    pub fn present_chapter(&self) -> Option<String> {
        let selection = self.selection();
        let is_chapter = |path: &&String| self.book.kind(path) == Kind::Chapter;
        selection.iter().rev().find(is_chapter).or(self.page.as_ref()).cloned()
    }

    pub fn show_file(&mut self, ctx: &Context, path: &str) {
        self.active = self.tabs.iter().position(|tab| tab.path == path).unwrap_or_else(|| {
            self.tabs.push(Tab::new(ctx, &self.book, path));
            self.tabs.len() - 1
        });
        if matches!(self.book.kind(path), Kind::Chapter | Kind::Drawing) {
            self.page = Some(path.to_string());
        }
    }

    pub fn close(&mut self, index: usize) {
        if index < self.tabs.len() {
            self.tabs.remove(index);
            if self.active > index || self.active == self.tabs.len() {
                self.active = self.active.saturating_sub(1);
            }
        }
    }

    /// Goes to another tab or file, or closes all the tabs but one.
    pub fn turn(&mut self, ctx: &Context, command: Command) {
        let Some(active) = self.active_path().map(str::to_string) else { return };
        let next = match command {
            Command::CloseOtherTabs => {
                self.tabs.retain(|tab| tab.path == active);
                self.active = 0;
                return;
            }
            Command::Tab { is_back } => {
                let count = self.tabs.len();
                let place = self.active + if is_back { count - 1 } else { 1 };
                Some(self.tabs[place % count].path.clone())
            }
            Command::File { is_back } => {
                let mut files = self.listed();
                files.retain(|path| self.book.kind(path) == self.book.kind(&active));
                let place = files.iter().position(|path| *path == active);
                let place = place.and_then(|place| {
                    if is_back { place.checked_sub(1) } else { place.checked_add(1) }
                });
                place.and_then(|place| files.get(place).cloned())
            }
            _ => None,
        };
        if let Some(next) = next {
            self.show_file(ctx, &next);
        }
    }

    pub fn active_path(&self) -> Option<&str> {
        self.tabs.get(self.active).map(|tab| tab.path.as_str())
    }

    /// The editor of the active tab, if it is source.
    pub fn editor(&mut self) -> Option<&mut Editor> {
        let tab = self.tabs.get(self.active).filter(|tab| tab.is_source())?;
        let path = tab.path.clone();
        self.editor_of(&path)
    }

    /// Where the cursor of the active tab is.
    pub fn place(&self) -> Option<Place> {
        self.editors.get(self.active_path()?).map(Editor::place)
    }

    fn editor_of(&mut self, path: &str) -> Option<&mut Editor> {
        if !self.editors.contains_key(path) {
            let text = self.book.text(path)?;
            let language = match self.book.kind(path) {
                Kind::Style => Language::Css,
                _ if crate::chess::is_pgn(path) => Language::Pgn,
                _ if text.trim_start().starts_with('<') => Language::Xml,
                _ => Language::None,
            };
            // Not by its path, which may become that of another.
            self.made += 1;
            let id = Id::unique(("editor", self.shelf, self.made));
            self.editors.insert(path.to_string(), Editor::new(id, text, language));
        }
        self.editors.get_mut(path)
    }

    /// Puts another text in a file, as a change of the user's, who can undo it:
    /// there, and with the other files when there are more in the same frame.
    pub fn rewrite(&mut self, path: &str, new: &str) {
        self.begin_turn();
        if let Some(editor) = self.editor_of(path) {
            editor.rewrite(new);
        }
    }

    /// Has what follows in this frame be taken back at once.
    fn begin_turn(&mut self) {
        if !self.turns.has_begun() {
            self.settle(self.changed_at);
            self.turns.begin(|| self.book.clone());
        }
    }

    /// Gives the book what was written since the last time.
    pub fn settle(&mut self, now: f64) {
        for (path, editor) in &mut self.editors {
            if let Some(text) = editor.take_change() {
                self.book.set_text(path, text);
                self.changed_at = now;
            }
        }
    }

    /// The element of the page the cursor is in, while its chapter is the file
    /// being edited.
    pub fn spot(&mut self) -> Option<markup::Place> {
        let path = self.page.clone().filter(|page| self.active_path() == Some(page))?;
        let editor = self.editors.get(&path)?;
        let (revision, head) = (editor.revision(), editor.cursor().head);
        let same = self
            .spot
            .take()
            .filter(|spot| spot.path == path && spot.revision == revision && spot.head == head);
        let spot = same.unwrap_or_else(|| {
            let place = markup::place(editor.text(), head);
            Spot { path, revision, head, place }
        });
        let place = spot.place.clone();
        self.spot = Some(spot);
        Some(place)
    }

    /// Takes the cursor to a place of the page's chapter and gives its editor.
    pub fn go_in_page(
        &mut self,
        ctx: &Context,
        find: impl FnOnce(&str) -> Option<usize>,
    ) -> Option<&mut Editor> {
        let page = self.page.clone()?;
        self.show_file(ctx, &page);
        let editor = self.editor()?;
        let at = find(editor.text())?;
        editor.go(Cursor::at(at));
        Some(editor)
    }

    pub fn text(&self, path: &str) -> Cow<'_, str> {
        match self.editors.get(path) {
            Some(editor) => editor.text().into(),
            None => self.book.text(path).unwrap_or_default().into(),
        }
    }

    /// The files a search goes through, in their order.
    fn files(&self, scope: Scope) -> Vec<String> {
        let kind = match scope {
            Scope::File => {
                let tab = self.tabs.get(self.active).filter(|tab| tab.is_source());
                return tab.map(|tab| tab.path.clone()).into_iter().collect();
            }
            Scope::Chapters | Scope::TabbedChapters | Scope::SelectedChapters => Kind::Chapter,
            Scope::Styles | Scope::TabbedStyles | Scope::SelectedStyles => Kind::Style,
            Scope::Package => Kind::Package,
            Scope::Contents => Kind::Contents,
            Scope::SelectedDrawings => Kind::Drawing,
            Scope::SelectedScripts => Kind::Script,
            Scope::SelectedOthers => Kind::Other,
        };
        let is_wanted = |path: &str| match scope {
            Scope::TabbedChapters | Scope::TabbedStyles => {
                self.tabs.iter().any(|tab| tab.path == path)
            }
            Scope::SelectedChapters
            | Scope::SelectedStyles
            | Scope::SelectedDrawings
            | Scope::SelectedScripts => self.selected.iter().any(|selected| selected == path),
            Scope::SelectedOthers => {
                self.book.media_type(path).ends_with("xml")
                    && self.selected.iter().any(|selected| selected == path)
            }
            _ => true,
        };
        let listing = self.book.listing();
        let files = listing.iter().filter(|(found, _)| *found == kind).flat_map(|(_, files)| files);
        files.filter(|path| is_wanted(path)).map(|path| path.to_string()).collect()
    }

    /// Where a search from the cursor goes, each stretch after the other.
    fn way(&self, scope: Scope, back: bool, wrap: bool) -> Vec<Stretch> {
        let files = self.files(scope);
        let whole = |path: &String, again| {
            let within = self.bounds(scope, path);
            Stretch { path: path.clone(), within, again }
        };
        let here = files.iter().position(|path| self.active_path() == Some(path));
        let here = here.filter(|_| !self.restarts);
        let editor = here.and_then(|here| self.editors.get(&files[here]));
        let (Some(here), Some(editor)) = (here, editor) else {
            let mut way: Vec<Stretch> = files.iter().map(|path| whole(path, false)).collect();
            if back {
                way.reverse();
            }
            return way;
        };
        let bounds = self.bounds(scope, &files[here]);
        let selection = editor.cursor().range();
        // What was just marked is still selected, and to be searched whole.
        let fresh = !selection.is_empty() && editor.mark() == Some(selection.clone());
        let is_in = |at: usize| !fresh && bounds.start <= at && at <= bounds.end;
        let within = if back {
            let end = if is_in(selection.start) { selection.start } else { bounds.end };
            bounds.start..end
        } else {
            let start = if is_in(selection.end) { selection.end } else { bounds.start };
            start..bounds.end
        };
        let mut way = vec![Stretch { path: files[here].clone(), within, again: false }];
        let after = files[here + 1..].iter();
        let before = files[..here].iter();
        if back {
            way.extend(before.rev().map(|path| whole(path, false)));
        } else {
            way.extend(after.clone().map(|path| whole(path, false)));
        }
        if wrap {
            if back {
                way.extend(after.rev().map(|path| whole(path, true)));
            } else {
                way.extend(files[..here].iter().map(|path| whole(path, true)));
            }
            way.push(whole(&files[here], true));
        }
        way
    }

    /// What of a file a search may see.
    fn bounds(&self, scope: Scope, path: &str) -> Range<usize> {
        let mark = self.editors.get(path).and_then(Editor::mark);
        mark.filter(|_| scope == Scope::File).unwrap_or(0..self.text(path).len())
    }

    /// What is replaced or counted at once: everything there is, or without
    /// `wrap` only what is after the cursor.
    fn all(&self, scope: Scope, wrap: bool) -> Vec<Stretch> {
        let mut way = self.way(scope, false, wrap);
        if wrap && way.last().is_some_and(|last| last.again) {
            // The file of the cursor is there again, and whole.
            way.remove(0);
        }
        way
    }

    /// Selects the next thing found, or the one before.
    pub fn find(
        &mut self,
        ctx: &Context,
        finder: &Finder,
        scope: Scope,
        back: bool,
        wrap: bool,
    ) -> Result<Outcome, String> {
        let way = self.way(scope, back, wrap);
        self.restarts = false;
        for Stretch { path, within, again } in way {
            let text = self.text(&path);
            let found =
                if back { finder.last(&text, within)? } else { finder.first(&text, within)? };
            if let Some(found) = found {
                self.show_file(ctx, &path);
                if let Some(editor) = self.editor() {
                    editor.go(Cursor { anchor: found.start, head: found.end });
                }
                return Ok(Outcome::Found { again });
            }
        }
        Ok(Outcome::Nothing)
    }

    /// What is selected, if it is what `finder` finds, with the file it is in.
    pub fn found_here(&mut self, finder: &Finder) -> Result<Option<Found>, String> {
        let Some(path) = self.active_path().map(str::to_string) else { return Ok(None) };
        let Some(editor) = self.editor() else { return Ok(None) };
        let range = editor.cursor().range();
        if range.is_empty() {
            return Ok(None);
        }
        let text = editor.text().to_string();
        let groups = finder.groups_at(&text, &range)?;
        Ok(groups.map(|groups| Found { path, text, all: vec![groups] }))
    }

    /// Replaces what is selected if it is what `finder` finds, and gives where
    /// the replacement is.
    pub fn replace(
        &mut self,
        finder: &Finder,
        replacement: &str,
    ) -> Result<Option<Range<usize>>, String> {
        let Some(editor) = self.editor() else { return Ok(None) };
        let range = editor.cursor().range();
        if range.is_empty() {
            return Ok(None);
        }
        let new = finder.replace(editor.text(), range, replacement)?;
        Ok(new.and_then(|new| self.replace_selected(&new)))
    }

    /// Puts something in the place of what is selected, and gives where it is.
    pub fn replace_selected(&mut self, new: &str) -> Option<Range<usize>> {
        let editor = self.editor()?;
        let range = editor.cursor().range();
        let now = range.start..range.start + new.len();
        editor.replace_found(range, new, Cursor { anchor: now.start, head: now.end });
        Some(now)
    }

    /// Everything a search finds, file by file, with its groups.
    pub fn found(&self, finder: &Finder, scope: Scope, wrap: bool) -> Result<Vec<Found>, String> {
        let mut found = Vec::new();
        for Stretch { path, within, .. } in self.all(scope, wrap) {
            let text = self.text(&path).into_owned();
            let all = finder.found(&text, within)?;
            if !all.is_empty() {
                found.push(Found { path, text, all });
            }
        }
        Ok(found)
    }

    /// Everything a search finds, file by file, and what goes in its place.
    pub fn changes(
        &self,
        finder: &Finder,
        replacement: &str,
        scope: Scope,
        wrap: bool,
    ) -> Result<Vec<(String, Vec<Change>)>, String> {
        let mut changes = Vec::new();
        for Stretch { path, within, .. } in self.all(scope, wrap) {
            let own = finder.changes(&self.text(&path), within, replacement)?;
            if !own.is_empty() {
                changes.push((path, own));
            }
        }
        Ok(changes)
    }

    /// Makes the changes, one to undo in each file, and gives how many.
    pub fn apply(&mut self, changes: &[(String, Vec<Change>)]) -> usize {
        self.begin_turn();
        for (path, own) in changes {
            if let Some(editor) = self.editor_of(path)
                && let Some(done) = join(editor.text(), own, editor.cursor().head)
            {
                editor.replace_found(done.range, &done.new, Cursor::at(done.place));
            }
        }
        changes.iter().map(|(_, own)| own.len()).sum()
    }

    pub fn count(&self, finder: &Finder, scope: Scope, wrap: bool) -> Result<usize, String> {
        let stretches = self.all(scope, wrap);
        stretches.into_iter().try_fold(0, |count, Stretch { path, within, .. }| {
            Ok(count + finder.count(&self.text(&path), within)?)
        })
    }
}
