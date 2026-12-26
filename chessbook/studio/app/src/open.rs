//! The open book and what is being done to it: its tabs, the text of each file,
//! and the searches that go through them.

use std::borrow::Cow;
use std::collections::HashMap;
use std::ops::Range;
use std::path::PathBuf;

use eframe::egui::{Context, Id};
use studio_book::{Book, Kind, markup};

use crate::editor::{Cursor, Editor, Place};
use crate::find::Scope;
use crate::highlight::Language;
use crate::search::Finder;
use crate::tab::Tab;

pub struct Open {
    pub book: Book,
    pub path: PathBuf,
    pub tabs: Vec<Tab>,
    pub active: usize,
    /// The chapter or drawing last looked at, which the page keeps while a
    /// style sheet is edited.
    pub page: Option<String>,
    /// Where in the page a link that was followed leads.
    pub mark: String,
    /// When the text last changed, in the clock of the interface.
    pub changed_at: f64,
    /// Every file that was opened or changed, with what there is to undo. They
    /// outlive their tabs.
    editors: HashMap<String, Editor>,
    /// Tells this book from the ones opened before it.
    shelf: u64,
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
    pub fn new(book: Book, path: PathBuf, shelf: u64) -> Open {
        Open {
            book,
            path,
            tabs: Vec::new(),
            active: 0,
            page: None,
            mark: String::new(),
            changed_at: 0.0,
            editors: HashMap::new(),
            shelf,
            spot: None,
        }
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
                _ if text.trim_start().starts_with('<') => Language::Xml,
                _ => Language::None,
            };
            let id = Id::unique(("editor", self.shelf, path));
            self.editors.insert(path.to_string(), Editor::new(id, text, language));
        }
        self.editors.get_mut(path)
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

    fn text(&self, path: &str) -> Cow<'_, str> {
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
            Scope::Chapters | Scope::TabbedChapters => Kind::Chapter,
            Scope::Styles | Scope::TabbedStyles => Kind::Style,
            Scope::Package => Kind::Package,
            Scope::Contents => Kind::Contents,
        };
        let tabbed = matches!(scope, Scope::TabbedChapters | Scope::TabbedStyles);
        let listing = self.book.listing();
        let files = listing.iter().filter(|(found, _)| *found == kind).flat_map(|(_, files)| files);
        files
            .filter(|path| !tabbed || self.tabs.iter().any(|tab| tab.path == **path))
            .map(|path| path.to_string())
            .collect()
    }

    /// Where a search from the cursor goes, each stretch after the other.
    fn way(&self, scope: Scope, back: bool, wrap: bool) -> Vec<Stretch> {
        let files = self.files(scope);
        let whole = |path: &String, again| {
            let within = self.bounds(scope, path);
            Stretch { path: path.clone(), within, again }
        };
        let here = files.iter().position(|path| self.active_path() == Some(path));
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
        for Stretch { path, within, again } in self.way(scope, back, wrap) {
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
        let Some(new) = finder.replace(editor.text(), range.clone(), replacement)? else {
            return Ok(None);
        };
        let now = range.start..range.start + new.len();
        editor.replace_found(range, &new, Cursor { anchor: now.start, head: now.end });
        Ok(Some(now))
    }

    pub fn replace_all(
        &mut self,
        finder: &Finder,
        replacement: &str,
        scope: Scope,
        wrap: bool,
    ) -> Result<usize, String> {
        // Nothing is replaced anywhere unless everything can be.
        let mut changes = Vec::new();
        for Stretch { path, within, .. } in self.all(scope, wrap) {
            let place = self.editors.get(&path).map_or(0, |editor| editor.cursor().head);
            let done = finder.replace_all(&self.text(&path), within, replacement, place)?;
            changes.extend(done.map(|done| (path, done)));
        }
        let mut count = 0;
        for (path, done) in changes {
            if let Some(editor) = self.editor_of(&path) {
                editor.replace_found(done.range, &done.new, Cursor::at(done.place));
                count += done.count;
            }
        }
        Ok(count)
    }

    pub fn count(&self, finder: &Finder, scope: Scope, wrap: bool) -> Result<usize, String> {
        let stretches = self.all(scope, wrap);
        stretches.into_iter().try_fold(0, |count, Stretch { path, within, .. }| {
            Ok(count + finder.count(&self.text(&path), within)?)
        })
    }
}
