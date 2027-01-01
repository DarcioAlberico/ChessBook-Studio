//! The source of one file: a text field that lays out only what is in sight.

mod buffer;
mod colour;
mod rows;

use std::ops::Range;
use std::sync::Arc;

use eframe::egui::text::{CCursor, LayoutJob};
use eframe::egui::text_selection::{CCursorRange, accesskit_text, visuals};
use eframe::egui::{
    Align, Color32, Context, CursorIcon, Event, EventFilter, Galley, IMEPurpose, Id, ImeEvent, Key,
    Modifiers, Painter, PointerButton, Pos2, Rect, Response, ScrollArea, Sense, TextStyle, Ui,
    accesskit, emath::TSTransform, output::IMEOutput, pos2, vec2,
};
use eframe::epaint::text::ByteRangeExt;
use studio_book::markup;

pub use buffer::Cursor;
pub use colour::{Colours, USUAL};

use crate::highlight::Language;
use buffer::{Act, Buffer, Past};
use colour::{Colouring, Look};
use rows::{Rows, Widths};

/// Around the numbers of the lines, and before the text.
const MARGIN: f32 = 6.0;

pub struct Editor {
    id: Id,
    buffer: Buffer,
    language: Language,
    colouring: Colouring,
    layout: Option<Layout>,
    /// Where going up and down heads for, whatever the length of the rows.
    column: Option<f32>,
    /// What an input method is still composing.
    composing: Option<Range<usize>>,
    /// Where searches are to stay.
    mark: Option<Range<usize>>,
    /// The tag the cursor is in and the one that goes with it.
    pair: [Option<Range<usize>>; 2],
    pairs_tags: bool,
    /// The first line taken by the numbers, while they are being dragged over.
    numbers_from: Option<usize>,
    reveal: Option<Reveal>,
    /// The text and the cursor as last drawn, and when they became so.
    drawn: (u64, Cursor),
    moved_at: f64,
    /// The revision the book was last told of.
    told: u64,
    /// The words that are wrong, and what they were found with.
    wrong: Vec<Range<usize>>,
    proved: Option<(u64, String)>,
}

/// A text that is no longer there, and what there was to undo in it.
pub struct Former {
    text: String,
    cursor: Cursor,
    past: Past,
}

/// How the user likes a source to look.
pub struct Taste {
    pub colours: Colours,
    /// Whether what does not fit in the window goes on in the next row.
    pub wraps: bool,
    /// Whether the tag of the cursor is marked, and the one that goes with it.
    pub pairs_tags: bool,
}

/// How wide a row may be when they do not end with the window. A file may be
/// one line, and all of a row is laid out to draw a part of it.
const WIDEST: f32 = 20_000.0;

/// Who finds the words that are wrong in a text.
pub struct Proof<'a> {
    /// Changes when the same text may have others.
    pub key: String,
    pub find: &'a dyn Fn(&str) -> Vec<Range<usize>>,
}

struct Layout {
    rows: Rows,
    widths: Widths,
    revision: u64,
    width: f32,
    look: Look,
    pixels_per_point: f32,
}

/// How the cursor is brought into sight.
#[derive(Clone, Copy, PartialEq)]
enum Reveal {
    /// With as little movement as will do.
    Near,
    /// In the middle, unless it is in sight already.
    Centre,
}

/// Where the cursor is, counted from one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Place {
    pub line: usize,
    pub column: usize,
}

impl Editor {
    pub fn new(id: Id, text: String, language: Language) -> Editor {
        Editor {
            id,
            colouring: Colouring::new(&text, language),
            buffer: Buffer::new(text),
            language,
            layout: None,
            column: None,
            composing: None,
            mark: None,
            pair: [None, None],
            numbers_from: None,
            reveal: None,
            drawn: Default::default(),
            moved_at: 0.0,
            told: 0,
            wrong: Vec::new(),
            proved: None,
            pairs_tags: true,
        }
    }

    pub fn id(&self) -> Id {
        self.id
    }

    pub fn text(&self) -> &str {
        self.buffer.text()
    }

    pub fn revision(&self) -> u64 {
        self.buffer.revision()
    }

    pub fn cursor(&self) -> Cursor {
        self.buffer.cursor()
    }

    pub fn selected(&self) -> &str {
        self.buffer.selected()
    }

    pub fn can_undo(&self) -> bool {
        self.buffer.can_undo()
    }

    pub fn can_redo(&self) -> bool {
        self.buffer.can_redo()
    }

    pub fn mark(&self) -> Option<Range<usize>> {
        self.mark.clone()
    }

    /// Puts another text in place of this one, as something that happened to the
    /// file: it is not a change of the user's, and none can be undone past it.
    /// Gives the one there was, if it had any.
    pub fn renew(&mut self, text: &str) -> Option<Former> {
        if text == self.text() {
            return None;
        }
        let former = self.end();
        self.rewrite(text);
        self.buffer.forget();
        self.told = self.buffer.revision();
        former
    }

    /// Takes what there is to undo from an editor that is to go.
    pub fn end(&mut self) -> Option<Former> {
        let has_past = self.buffer.can_undo() || self.buffer.can_redo();
        has_past.then(|| Former {
            text: self.text().to_string(),
            cursor: self.cursor(),
            past: self.buffer.forget(),
        })
    }

    /// Takes back what there was to undo, if the text is that one again.
    pub fn recall(&mut self, former: Former) {
        if self.text() == former.text && !self.can_undo() && !self.can_redo() {
            self.buffer.select(former.cursor);
            self.buffer.recall(former.past);
        }
    }

    /// Has the text be this one by undoing the last change, or doing the next
    /// again, if either makes it so.
    pub fn step_to(&mut self, text: &str) {
        let is_there = |buffer: &Buffer| buffer.text() == text;
        if is_there(&self.buffer) {
            return;
        }
        if self.can_undo() {
            self.undo();
            if !is_there(&self.buffer) {
                self.redo();
            }
        }
        if !is_there(&self.buffer) && self.can_redo() {
            self.redo();
            if !is_there(&self.buffer) {
                self.undo();
            }
        }
        self.told = self.buffer.revision();
    }

    /// Puts another text in place of this one, as one change to undo. Whether it
    /// is another.
    pub fn rewrite(&mut self, text: &str) -> bool {
        let old = self.buffer.text();
        if text == old {
            return false;
        }
        let same = |(one, other): &(char, char)| one == other;
        let length = |pairs: usize, letters: &mut dyn Iterator<Item = char>| -> usize {
            letters.take(pairs).map(char::len_utf8).sum()
        };
        let start =
            length(old.chars().zip(text.chars()).take_while(same).count(), &mut old.chars());
        let (left, right) = (&old[start..], &text[start..]);
        let end = length(
            left.chars().rev().zip(right.chars().rev()).take_while(same).count(),
            &mut left.chars().rev(),
        );
        let (range, new) = (start..old.len() - end, &right[..right.len() - end]);
        let to = |at: usize| match at {
            at if at <= range.start => at,
            at if at >= range.end => at - range.end + range.start + new.len(),
            // Of what is no longer there.
            _ => range.start,
        };
        let Cursor { anchor, head } = self.buffer.cursor();
        let cursor = Cursor { anchor: to(anchor), head: to(head) };
        (self.composing, self.mark, self.column) = (None, None, None);
        self.buffer.replace_and_select(range, new, Act::Other, cursor);
        true
    }

    /// The text, if the user changed it since this was last asked.
    pub fn take_change(&mut self) -> Option<&str> {
        let revision = self.buffer.revision();
        let changed = std::mem::replace(&mut self.told, revision) != revision;
        changed.then(|| self.buffer.text())
    }

    pub fn place(&self) -> Place {
        let head = self.buffer.cursor().head;
        let line = self.buffer.line_at(head);
        let before = &self.buffer.text()[self.buffer.line(line).start..head];
        Place { line: line + 1, column: before.chars().count() + 1 }
    }

    /// Selects a stretch of the text and brings it into sight.
    pub fn go(&mut self, cursor: Cursor) {
        self.select(cursor);
        self.reveal = Some(Reveal::Centre);
    }

    pub fn go_to_line(&mut self, line: usize) {
        let line = line.clamp(1, self.buffer.line_count()) - 1;
        self.go(Cursor::at(self.buffer.line(line).start));
    }

    /// Goes to a place counted from one, as the ones that errors tell.
    pub fn go_to(&mut self, line: usize, column: usize) {
        self.go_to_line(line);
        let start = self.cursor().head;
        let line = &self.text()[self.buffer.line(self.buffer.line_at(start))];
        let before = line.chars().take(column.saturating_sub(1)).map(char::len_utf8).sum::<usize>();
        self.go(Cursor::at(start + before));
    }

    pub fn undo(&mut self) {
        self.forget();
        self.buffer.undo();
    }

    pub fn redo(&mut self) {
        self.forget();
        self.buffer.redo();
    }

    pub fn select_all(&mut self) {
        self.select(Cursor { anchor: 0, head: self.text().len() });
        // Which does not take the reader to the end of the file.
        self.drawn = (self.revision(), self.cursor());
    }

    /// Deletes the line the cursor is in.
    pub fn delete_line(&mut self) {
        let head = self.buffer.cursor().head;
        let line = self.buffer.line(self.buffer.line_at(head));
        self.edit(line.start..self.buffer.next_letter(line.end), "", Act::Other);
    }

    pub fn cut(&mut self, ctx: &Context) {
        if !self.buffer.cursor().is_empty() {
            ctx.copy_text(self.selected().to_string());
            self.edit(self.buffer.cursor().range(), "", Act::Other);
        }
    }

    pub fn copy(&self, ctx: &Context) {
        if !self.buffer.cursor().is_empty() {
            ctx.copy_text(self.selected().to_string());
        }
    }

    /// Keeps searches to what is selected, or frees them when nothing is.
    pub fn mark_selection(&mut self) {
        let cursor = self.buffer.cursor();
        self.mark = (!cursor.is_empty()).then(|| cursor.range());
    }

    /// Replaces something found and leaves `cursor` selected. The mark stays
    /// around what it was around.
    pub fn replace_found(&mut self, range: Range<usize>, new: &str, cursor: Cursor) {
        let mark = self.mark.take();
        let old = range.len();
        self.composing = None;
        self.buffer.replace_and_select(range.clone(), new, Act::Other, cursor);
        self.mark = mark
            .filter(|mark| mark.start <= range.start && range.end <= mark.end)
            .map(|mark| mark.start..mark.end - old + new.len());
    }

    fn select(&mut self, cursor: Cursor) {
        self.composing = None;
        self.column = None;
        self.buffer.select(cursor);
    }

    fn edit(&mut self, range: Range<usize>, new: &str, act: Act) {
        self.forget();
        self.buffer.replace(range, new, act);
    }

    /// What does not outlive a change of the text.
    fn forget(&mut self) {
        self.composing = None;
        self.column = None;
        self.mark = None;
    }

    /// Finds the words that are wrong again if there may be others.
    fn prove(&mut self, proof: Option<Proof>) {
        let Some(Proof { key, find }) = proof else {
            (self.wrong, self.proved) = (Vec::new(), None);
            return;
        };
        let now = Some((self.revision(), key));
        if self.proved != now {
            self.wrong = find(self.text());
            self.proved = now;
        }
    }

    /// Shows the file, for which a screen reader says `name`, with the words
    /// that are wrong marked if there is who finds them.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        name: &str,
        taste: &Taste,
        proof: Option<Proof>,
    ) -> Response {
        let font = TextStyle::Monospace.resolve(ui.style());
        let (row_height, digit) = ui.fonts_mut(|fonts| {
            (fonts.row_height(&font).round(), fonts.glyph_width(&font, '0').max(1.0))
        });
        let look = Look { font, row_height, colours: taste.colours };
        let digits = self.buffer.line_count().ilog10() + 1;
        let gutter = (digit * digits as f32 + 2.0 * MARGIN).round();
        ScrollArea::new([!taste.wraps, true])
            .id_salt((self.id, taste.wraps))
            .auto_shrink(false)
            .show_viewport(ui, |ui, sight| {
                let origin = ui.max_rect().min;
                let whole = Rect::from_min_size(origin + sight.min.to_vec2(), sight.size());
                let text = pos2(origin.x + gutter + MARGIN, origin.y);
                let place = Placed { text, whole, digit, gutter };
                // A cell is left for the cursor at the end of a full row.
                let width = if taste.wraps {
                    ui.available_width() - gutter - MARGIN - digit
                } else {
                    WIDEST
                };
                let response = ui.interact(whole, self.id, Sense::click_and_drag());
                self.fit(ui, width, &look);
                self.take_keys(ui, width, &look, &place);
                self.take_pointer(ui, &response, &place);
                let now = (self.revision(), self.cursor());
                if self.drawn != now || self.pairs_tags != taste.pairs_tags {
                    self.pairs_tags = taste.pairs_tags;
                    self.drawn = now;
                    self.moved_at = ui.input(|input| input.time);
                    self.reveal.get_or_insert(Reveal::Near);
                    self.pair_tags();
                }
                let rows = &self.layout().rows;
                ui.set_height(rows.len() as f32 * row_height);
                if !taste.wraps {
                    ui.set_width(gutter + MARGIN + rows.widest() + digit);
                }
                self.scroll(ui, &place);
                self.prove(proof);
                self.paint(ui, &place, name);
                response
            })
            .inner
    }

    /// Breaks the text into rows again if anything it depends on changed.
    fn fit(&mut self, ui: &Ui, width: f32, look: &Look) {
        let (revision, pixels_per_point) = (self.buffer.revision(), ui.pixels_per_point());
        let mut widths = Widths::default();
        if let Some(layout) = self.layout.take() {
            let same_letters = layout.look.font == look.font
                && layout.pixels_per_point.to_bits() == pixels_per_point.to_bits();
            if same_letters
                && layout.width.to_bits() == width.to_bits()
                && layout.revision == revision
            {
                self.layout = Some(Layout { look: look.clone(), ..layout });
                return;
            }
            if layout.revision != revision {
                self.colouring.update(self.buffer.text());
            }
            if same_letters {
                widths = layout.widths;
            }
        }
        let rows = ui.fonts_mut(|fonts| {
            let measure = |letter| fonts.glyph_width(&look.font, letter);
            Rows::new(self.buffer.text(), width, &mut widths, measure)
        });
        let look = look.clone();
        self.layout = Some(Layout { rows, widths, revision, width, look, pixels_per_point });
    }

    fn layout(&self) -> &Layout {
        self.layout.as_ref().expect("the text is fitted before it is shown")
    }

    /// What a row shows, which is all but its line end.
    fn row(&self, row: usize) -> Range<usize> {
        let range = self.layout().rows.range(row);
        let end = range.end - usize::from(self.text()[range.clone()].ends_with('\n'));
        range.start..end
    }

    fn galley(&self, ui: &Ui, row: usize) -> Arc<Galley> {
        let job = self.colouring.row(self.text(), self.row(row), &self.layout().look);
        ui.fonts_mut(|fonts| fonts.layout_job(job))
    }

    /// How far into its row a place is.
    fn reach(&self, galley: &Galley, row: usize, at: usize) -> f32 {
        let letters = self.text()[self.row(row).start..at].chars().count();
        galley.pos_from_cursor(CCursor::new(letters)).min.x
    }

    /// The place in a row nearest to `x`.
    fn nearest(&self, ui: &Ui, row: usize, x: f32) -> usize {
        let range = self.row(row);
        let letters = self.galley(ui, row).cursor_from_pos(vec2(x, 0.0)).index;
        let text = &self.text()[range.clone()];
        let found = text.char_indices().nth(letters.into());
        let at = range.start + found.map_or(text.len(), |(at, _)| at);
        // The end of a row that goes on is the beginning of the next.
        let goes_on =
            range.end == self.layout().rows.range(row).end && range.end < self.text().len();
        if goes_on && at == range.end && !range.is_empty() {
            self.buffer.previous_letter(at)
        } else {
            at
        }
    }

    /// The cursor, in the window.
    fn caret(&self, ui: &Ui, place: &Placed) -> Rect {
        let head = self.cursor().head;
        let row = self.layout().rows.at(head);
        let x = place.text.x + self.reach(&self.galley(ui, row), row, head);
        let height = self.layout().look.row_height;
        Rect::from_min_size(pos2(x, place.text.y + row as f32 * height), vec2(0.0, height))
    }

    fn take_keys(&mut self, ui: &Ui, width: f32, look: &Look, place: &Placed) {
        let id = self.id;
        if !ui.memory(|memory| memory.has_focus(id)) {
            self.composing = None;
            return;
        }
        let filter = EventFilter {
            tab: true,
            horizontal_arrows: true,
            vertical_arrows: true,
            escape: false,
        };
        ui.memory_mut(|memory| memory.set_focus_lock_filter(id, filter));
        for event in ui.input(|input| input.filtered_events(&filter)) {
            self.take_event(ui, &event, place);
            self.fit(ui, width, look);
        }
    }

    fn take_event(&mut self, ui: &Ui, event: &Event, place: &Placed) {
        let selection = self.cursor().range();
        match event {
            Event::Copy => self.copy(ui.ctx()),
            Event::Cut => self.cut(ui.ctx()),
            Event::Paste(text) if !text.is_empty() => {
                let text = text.replace("\r\n", "\n").replace('\r', "\n");
                self.edit(selection, &text, Act::Other);
            }
            Event::Text(text) if !matches!(text.as_str(), "" | "\n" | "\r") => {
                self.edit(selection, text, Act::Type);
            }
            Event::Ime(event) => self.compose(event),
            Event::AccessKitActionRequest(request)
                if request.target_node == self.id.accesskit_id() =>
            {
                let Some(accesskit::ActionData::Value(text)) = &request.data else { return };
                let range = match request.action {
                    accesskit::Action::SetValue => 0..self.text().len(),
                    accesskit::Action::ReplaceSelectedText => selection,
                    _ => return,
                };
                self.edit(range, text, Act::Other);
            }
            Event::Key { key, pressed: true, modifiers, .. } => {
                self.press(ui, *key, *modifiers, place);
            }
            _ => {}
        }
    }

    fn compose(&mut self, event: &ImeEvent) {
        let range = self.composing.clone().unwrap_or(self.cursor().range());
        match event {
            ImeEvent::Preedit { text, .. } => {
                if text.is_empty() && self.composing.is_none() {
                    return;
                }
                self.edit(range.clone(), text, Act::Compose);
                self.composing =
                    (!text.is_empty()).then_some(range.start..range.start + text.len());
            }
            ImeEvent::Commit(text) if !text.is_empty() || self.composing.is_some() => {
                self.edit(range, text, Act::Compose);
                self.buffer.finish();
            }
            ImeEvent::DeleteSurrounding { before_chars, after_chars } => {
                let head = self.cursor().head;
                let (before, after) = self.text().split_at(head);
                let start = before.char_indices().rev().take(*before_chars).last();
                let end = after.char_indices().nth(*after_chars);
                let range = start.map_or(head, |(at, _)| at)
                    ..end.map_or(self.text().len(), |(at, _)| head + at);
                self.edit(range, "", Act::Compose);
            }
            _ => {}
        }
    }

    fn press(&mut self, ui: &Ui, key: Key, modifiers: Modifiers, place: &Placed) {
        let cursor = self.cursor();
        let head = cursor.head;
        let mac = ui.ctx().os().is_mac();
        let by_word = if mac { modifiers.alt } else { modifiers.ctrl };
        // Which on a Mac takes the arrows to the ends of the row and the text.
        let far = mac && modifiers.mac_cmd;
        let last = self.text().len();
        match key {
            Key::Enter => return self.edit(cursor.range(), "\n", Act::Other),
            Key::Tab if modifiers.is_none() => return self.edit(cursor.range(), "\t", Act::Other),
            Key::Backspace | Key::Delete => {
                let range = if !cursor.is_empty() {
                    cursor.range()
                } else if key == Key::Backspace {
                    let to = if by_word { Buffer::previous_word } else { Buffer::previous_letter };
                    to(&self.buffer, head)..head
                } else {
                    let to = if by_word { Buffer::next_word } else { Buffer::next_letter };
                    head..to(&self.buffer, head)
                };
                return self.edit(range, "", Act::Erase);
            }
            Key::A if modifiers.command => return self.select_all(),
            Key::Z if modifiers.command && modifiers.shift => return self.redo(),
            Key::Z if modifiers.command => return self.undo(),
            Key::Y if modifiers.command => return self.redo(),
            _ => {}
        }

        let rows = &self.layout().rows;
        let (row, bottom) = (rows.at(head), rows.len() - 1);
        let page = (place.whole.height() / self.layout().look.row_height) as usize;
        let page = page.saturating_sub(1).max(1);
        let to_row = match key {
            Key::ArrowUp if far => Some(0),
            Key::ArrowDown if far => Some(bottom),
            Key::ArrowUp | Key::ArrowDown if modifiers.command => {
                let step = if key == Key::ArrowUp { 1.0 } else { -1.0 };
                ui.scroll_with_delta(vec2(0.0, step * self.layout().look.row_height));
                return;
            }
            Key::ArrowUp => Some(row.wrapping_sub(1)),
            Key::ArrowDown => Some(row + 1),
            Key::PageUp => Some(row.saturating_sub(page)),
            Key::PageDown => Some((row + page).min(bottom)),
            _ => None,
        };
        let (to, column) = if let Some(to_row) = to_row {
            let x = self.column.unwrap_or_else(|| self.reach(&self.galley(ui, row), row, head));
            let to = match to_row {
                usize::MAX => 0,
                to_row if to_row > bottom => last,
                to_row => self.nearest(ui, to_row, x),
            };
            (to, Some(x))
        } else {
            let collapses = !modifiers.shift && !cursor.is_empty();
            let to = match key {
                Key::ArrowLeft if far => self.row(row).start,
                Key::ArrowRight if far => self.nearest(ui, row, f32::INFINITY),
                Key::ArrowLeft if by_word => self.buffer.previous_word(head),
                Key::ArrowRight if by_word => self.buffer.next_word(head),
                Key::ArrowLeft if collapses => cursor.range().start,
                Key::ArrowRight if collapses => cursor.range().end,
                Key::ArrowLeft => self.buffer.previous_letter(head),
                Key::ArrowRight => self.buffer.next_letter(head),
                Key::Home if modifiers.command => 0,
                Key::End if modifiers.command => last,
                Key::Home => self.row(row).start,
                Key::End => self.nearest(ui, row, f32::INFINITY),
                _ => return,
            };
            (to, None)
        };
        self.select(Cursor { anchor: if modifiers.shift { cursor.anchor } else { to }, head: to });
        self.column = column;
        // A key that leads nowhere still shows where the cursor is.
        self.reveal = Some(Reveal::Near);
    }

    fn take_pointer(&mut self, ui: &Ui, response: &Response, place: &Placed) {
        let hovered = response.hover_pos();
        if hovered.is_some_and(|pointer| !place.is_over_numbers(pointer)) {
            ui.set_cursor_icon(CursorIcon::Text);
        }
        let (pressed, menu, shift) = ui.input(|input| {
            let pointer = &input.pointer;
            let menu = pointer.button_pressed(PointerButton::Secondary);
            (pointer.primary_pressed(), menu, input.modifiers.shift)
        });
        let Some(pointer) = response.interact_pointer_pos().or(hovered.filter(|_| menu)) else {
            self.numbers_from = None;
            return;
        };
        let rows = &self.layout().rows;
        let height = self.layout().look.row_height;
        let row = ((pointer.y - place.text.y) / height).max(0.0) as usize;
        let row = row.min(rows.len() - 1);
        let line = self.buffer.line_at(rows.range(row).start);
        let at = self.nearest(ui, row, pointer.x - place.text.x);
        let cursor = self.cursor();
        if pressed || menu {
            ui.memory_mut(|memory| {
                memory.request_focus(self.id);
                memory.interrupt_ime();
            });
        }
        if menu {
            // The menu is for what is selected, if it was asked for there.
            if cursor.is_empty() || !(cursor.range().start..=cursor.range().end).contains(&at) {
                self.select(Cursor::at(at));
            }
        } else if response.triple_clicked() {
            self.select_lines(line, line);
        // Before a press, for a slow frame has the whole click.
        } else if response.double_clicked() && !place.is_over_numbers(pointer) {
            let word = self.buffer.word(at);
            self.select(Cursor { anchor: word.start, head: word.end });
        } else if pressed && place.is_over_numbers(pointer) {
            self.numbers_from = Some(line);
            self.select_lines(line, line);
        } else if pressed {
            self.select(Cursor { anchor: if shift { cursor.anchor } else { at }, head: at });
        } else if response.dragged_by(PointerButton::Primary)
            || response.drag_stopped_by(PointerButton::Primary)
        {
            match self.numbers_from {
                Some(from) => self.select_lines(from, line),
                None => self.select(Cursor { anchor: cursor.anchor, head: at }),
            }
            if !place.whole.contains(pointer) {
                self.reveal = Some(Reveal::Near);
                ui.request_repaint();
            }
        } else if self.numbers_from.is_some() {
            self.numbers_from = None;
        }
    }

    fn select_lines(&mut self, from: usize, to: usize) {
        let start = |line| self.buffer.line(line).start;
        let after = |line| self.buffer.next_letter(self.buffer.line(line).end);
        let cursor = if to < from {
            Cursor { anchor: after(from), head: start(to) }
        } else {
            Cursor { anchor: start(from), head: after(to) }
        };
        self.select(cursor);
    }

    fn pair_tags(&mut self) {
        let head = self.cursor().head;
        self.pair = match self.language {
            Language::Xml if self.pairs_tags => markup::pair(self.text(), head)
                .map_or([None, None], |(tag, other)| [Some(tag), other]),
            _ => [None, None],
        };
    }

    fn scroll(&mut self, ui: &Ui, place: &Placed) {
        let Some(reveal) = self.reveal.take() else { return };
        let mut caret = self.caret(ui, place);
        let sight = place.whole.with_min_x(place.whole.left() + place.gutter);
        let is_in_sight = sight.contains(caret.center());
        // The numbers cover what is behind them.
        caret.min.x -= place.gutter + MARGIN;
        match reveal {
            Reveal::Near => ui.scroll_to_rect(caret, None),
            Reveal::Centre if !is_in_sight => {
                ui.scroll_to_rect(caret, Some(Align::Center));
            }
            Reveal::Centre => {}
        }
    }

    fn paint(&self, ui: &Ui, place: &Placed, name: &str) {
        let layout = self.layout();
        let height = layout.look.row_height;
        let visuals = ui.visuals();
        let painter = ui.painter();
        let focused = ui.memory(|memory| memory.has_focus(self.id));

        let numbers = place.whole.with_max_x(place.whole.left() + place.gutter);
        painter.rect_filled(numbers, 0.0, visuals.faint_bg_color);
        let beside = painter.clip_rect().intersect(place.whole.with_min_x(numbers.right()));
        let source = &painter.with_clip_rect(beside);
        let cursor = self.cursor();
        let head_row = layout.rows.at(cursor.head);
        let first = ((place.whole.top() - place.text.y) / height).max(0.0) as usize;
        let last = ((place.whole.bottom() - place.text.y) / height).max(0.0) as usize;
        let mut shown = Vec::new();
        for row in first..=last.min(layout.rows.len() - 1) {
            let top = place.text.y + row as f32 * height;
            let galley = self.galley(ui, row);
            let band = Band { row, top, galley: &galley, place };
            if row == head_row {
                let line = Rect::from_x_y_ranges(place.whole.x_range(), top..=top + height);
                painter.rect_filled(line, 0.0, visuals.faint_bg_color);
            }
            let soft = visuals.widgets.inactive.bg_fill;
            for range in self.mark.iter().chain(self.pair.iter().flatten()) {
                self.fill(source, &band, range, soft);
            }
            let selection = visuals.selection.bg_fill;
            let selection = if focused { selection } else { selection.gamma_multiply(0.6) };
            self.fill(source, &band, &cursor.range(), selection);
            if let Some(composing) = &self.composing {
                self.underline(source, &band, composing, visuals.text_color());
            }

            let start = layout.rows.range(row).start;
            let line = self.buffer.line_at(start);
            if self.buffer.line(line).start == start {
                let colour =
                    if row == head_row { visuals.text_color() } else { visuals.weak_text_color() };
                let number = painter.layout_no_wrap(
                    (line + 1).to_string(),
                    layout.look.font.clone(),
                    colour,
                );
                let x = numbers.right() - MARGIN - number.size().x;
                painter.galley(pos2(x, top), number, colour);
            }
            source.galley(pos2(place.text.x, top), galley.clone(), visuals.text_color());
            let shown_here = layout.rows.range(row);
            let from = self.wrong.partition_point(|word| word.end <= shown_here.start);
            let wrong = self.wrong[from..].iter();
            for word in wrong.take_while(|word| word.start < shown_here.end) {
                self.wave(source, &band, word, visuals.error_fg_color);
            }
            shown.push(row);
        }

        if focused {
            let caret = self.caret(ui, place);
            // Only the window the user is typing in has a cursor to blink.
            if ui.input(|input| input.focused) {
                let since = ui.input(|input| input.time) - self.moved_at;
                visuals::paint_text_cursor(ui, source, caret, since);
            }
            let global = ui.ctx().layer_transform_to_global(ui.layer_id()).unwrap_or_default();
            ui.output_mut(|output| {
                output.ime = Some(IMEOutput {
                    purpose: IMEPurpose::Normal,
                    rect: global * place.whole,
                    cursor_rect: global * caret,
                    should_interrupt_composition: false,
                });
            });
        }
        self.describe(ui, place, name, &shown);
    }

    fn fill(&self, painter: &Painter, band: &Band, range: &Range<usize>, colour: Color32) {
        if let Some(rect) = self.stretch(band, range) {
            painter.rect_filled(rect, 0.0, colour);
        }
    }

    fn underline(&self, painter: &Painter, band: &Band, range: &Range<usize>, colour: Color32) {
        if let Some(rect) = self.stretch(band, range) {
            painter.hline(rect.x_range(), rect.bottom() - 1.0, (1.0, colour));
        }
    }

    /// The line under a word that is wrong.
    fn wave(&self, painter: &Painter, band: &Band, range: &Range<usize>, colour: Color32) {
        const STEP: f32 = 2.0;
        let Some(rect) = self.stretch(band, range) else { return };
        let count = (rect.width() / STEP).ceil() as usize;
        let point = |index: usize| {
            let x = (rect.left() + index as f32 * STEP).min(rect.right());
            pos2(x, rect.bottom() - if index.is_multiple_of(2) { 0.5 } else { 2.5 })
        };
        painter.line((0..=count).map(point).collect(), (1.0, colour));
    }

    /// Where the part of `range` that is in a row is.
    fn stretch(&self, band: &Band, range: &Range<usize>) -> Option<Rect> {
        let whole = self.layout().rows.range(band.row);
        let shown = self.row(band.row);
        let (start, end) = (range.start.max(whole.start), range.end.min(whole.end));
        if start >= end {
            return None;
        }
        let x =
            |at: usize| band.place.text.x + self.reach(band.galley, band.row, at.min(shown.end));
        // A line end that is selected shows as a space.
        let more = if end > shown.end { band.place.digit } else { 0.0 };
        let height = self.layout().look.row_height;
        Some(Rect::from_x_y_ranges(x(start)..=x(end) + more, band.top..=band.top + height))
    }

    /// Tells a screen reader about the file and the rows in sight.
    fn describe(&self, ui: &Ui, place: &Placed, name: &str, rows: &[usize]) {
        let ctx = ui.ctx();
        let listens = ctx.accesskit_node_builder(self.id, |node| {
            node.set_role(accesskit::Role::MultilineTextInput);
            node.set_label(name);
            node.set_value(self.text());
            node.add_action(accesskit::Action::SetValue);
            node.add_action(accesskit::Action::ReplaceSelectedText);
        });
        let (Some(()), Some(first), Some(last)) = (listens, rows.first(), rows.last()) else {
            return;
        };
        let mut job = LayoutJob::default();
        let (start, end) = (self.row(*first).start, self.row(*last).end);
        let mut letters = Vec::new();
        for row in rows {
            letters.push((job.text.chars().count(), self.row(*row)));
            let mut part = self.colouring.row(self.text(), self.row(*row), &self.layout().look);
            part.break_on_newline = true;
            for section in &part.sections {
                job.append(section.byte_range.slice(&part.text), 0.0, section.format.clone());
            }
            if row != last {
                job.append("\n", 0.0, part.sections[0].format.clone());
            }
        }
        let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
        let count = |at: usize| {
            let at = at.clamp(start, end);
            let (before, row) = letters
                .iter()
                .rev()
                .find(|(_, row)| row.start <= at)
                .expect("a place in sight is in a row in sight");
            CCursor::new(before + self.text()[row.start..at.min(row.end)].chars().count())
        };
        let cursor = self.cursor();
        let range = CCursorRange::two(count(cursor.anchor), count(cursor.head));
        let top = place.text.y + *first as f32 * self.layout().look.row_height;
        let transform = TSTransform::from_translation(vec2(place.text.x, top));
        accesskit_text::update_accesskit_for_text_widget(
            ctx,
            self.id,
            Some(range),
            transform,
            &galley,
        );
    }
}

/// Where the editor is in the window.
struct Placed {
    /// Where the first row of the text begins, in sight or not.
    text: Pos2,
    whole: Rect,
    /// How wide a letter is.
    digit: f32,
    /// How wide the numbers are, which stay when the text goes sideways.
    gutter: f32,
}

impl Placed {
    fn is_over_numbers(&self, pointer: Pos2) -> bool {
        pointer.x < self.whole.left() + self.gutter
    }
}

/// A row being painted.
struct Band<'a> {
    row: usize,
    top: f32,
    galley: &'a Galley,
    place: &'a Placed,
}
