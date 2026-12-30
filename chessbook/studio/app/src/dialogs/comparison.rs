//! What changed since a checkpoint: which files, and in each what.

use std::ops::Range;

use eframe::egui::{
    Align, Button, Color32, Context, FontId, Galley, Label, Layout, Rect, ScrollArea, TextFormat,
    TextStyle, Ui, pos2, text::LayoutJob, vec2,
};
use std::sync::Arc;
use studio_book::history::{Differences, Kept, as_text};
use studio_book::{Book, Line, Pair, diff, path};

use super::look::Look;
use super::{Dialog, field};
use crate::Studio;
use crate::lang::Words;

/// The room for the lists of files.
const ASIDE: f32 = 270.0;
/// And for the numbers of the lines.
const NUMBERS: f32 = 44.0;
/// Between the two sides.
const GAP: f32 = 10.0;

/// What a line that went, and what is not in the other one, look like; then
/// the same of what came. They go over light and dark windows.
const GONE: [Color32; 2] = [
    Color32::from_rgba_unmultiplied_const(230, 60, 60, 45),
    Color32::from_rgba_unmultiplied_const(230, 60, 60, 120),
];
const COME: [Color32; 2] = [
    Color32::from_rgba_unmultiplied_const(50, 180, 80, 45),
    Color32::from_rgba_unmultiplied_const(50, 180, 80, 120),
];

/// Which list a file is in.
#[derive(Clone, Copy, PartialEq)]
enum List {
    OnlyOld,
    OnlyNew,
    Changed,
}

pub struct Comparison {
    /// The checkpoint.
    name: String,
    old: Kept,
    files: [(&'static str, List, Vec<String>); 3],
    chosen: Option<(List, String)>,
    view: View,
    /// The images, as they were and as they are.
    looks: [Look; 2],
}

enum View {
    /// Nothing was chosen, or it was only now.
    None,
    Sides(Box<Sides>),
    /// One text, as it is in the only place that has it.
    Text(String),
    Images,
    /// How long each is.
    Sizes([usize; 2]),
}

/// Two texts beside each other.
struct Sides {
    pairs: Vec<Pair>,
    /// Where each run of changes begins.
    changes: Vec<usize>,
    /// Where each pair begins, and the last ends, with lines this wide.
    tops: Vec<f32>,
    width: f32,
    /// The pair last gone to, and whether it is still to be brought into sight.
    present: Option<usize>,
    is_going: bool,
    sought: String,
}

fn starts(pairs: &[Pair]) -> Vec<usize> {
    let is_start = |at: &usize| !pairs[*at].is_same && (*at == 0 || pairs[*at - 1].is_same);
    (0..pairs.len()).filter(is_start).collect()
}

fn lay(ui: &Ui, line: &Line, mark: Color32, font: &FontId, width: f32) -> Arc<Galley> {
    let colour = ui.visuals().text_color();
    let mut job = LayoutJob::default();
    let mut put = |range: Range<usize>, background| {
        if !range.is_empty() {
            let format = TextFormat { background, ..TextFormat::simple(font.clone(), colour) };
            job.append(&line.text[range], 0.0, format);
        }
    };
    let mut at = 0;
    for marked in &line.marks {
        put(at..marked.start, Color32::TRANSPARENT);
        put(marked.clone(), mark);
        at = marked.end;
    }
    put(at..line.text.len(), Color32::TRANSPARENT);
    job.wrap.max_width = width;
    ui.fonts_mut(|fonts| fonts.layout_job(job))
}

impl Sides {
    fn new(old: &str, new: &str) -> Sides {
        let pairs = diff(old, new);
        let changes = starts(&pairs);
        let present = changes.first().copied();
        Sides {
            pairs,
            changes,
            tops: Vec::new(),
            width: 0.0,
            is_going: present.is_some(),
            present,
            sought: String::new(),
        }
    }

    fn go(&mut self, place: Option<usize>) {
        if place.is_some() {
            (self.present, self.is_going) = (place, true);
        }
    }

    /// The next of some places, or the one before, beginning again at the end.
    fn step(&self, places: &[usize], is_back: bool) -> Option<usize> {
        let next = match self.present {
            None => None,
            Some(present) if is_back => places.iter().rev().find(|it| **it < present),
            Some(present) => places.iter().find(|it| **it > present),
        };
        next.or(if is_back { places.last() } else { places.first() }).copied()
    }

    /// The pairs with the text that is sought.
    fn found(&self) -> Vec<usize> {
        let sought = self.sought.to_lowercase();
        let has = |line: &Option<Line>| {
            line.as_ref().is_some_and(|line| line.text.to_lowercase().contains(&sought))
        };
        let pairs = self.pairs.iter().enumerate();
        let found =
            pairs.filter(|(_, pair)| !sought.is_empty() && (has(&pair.old) || has(&pair.new)));
        found.map(|(at, _)| at).collect()
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, names: [&str; 2], height: f32) {
        ui.horizontal(|ui| {
            let has_any = !self.changes.is_empty();
            for (label, is_back) in [("Previous Change", true), ("Next Change", false)] {
                if ui.add_enabled(has_any, Button::new(words.get(label))).clicked() {
                    self.go(self.step(&self.changes, is_back));
                }
            }
            let place = self.changes.iter().position(|it| Some(*it) == self.present);
            let place = place.map_or("–".into(), |place| (place + 1).to_string());
            ui.weak(format!("{place} / {}", self.changes.len()));
            ui.separator();
            let label = words.get("Find");
            ui.label(label);
            let response = field(ui, "comparison", label, &mut self.sought, 180.0);
            let is_sent = response.lost_focus()
                && ui.input(|input| input.key_pressed(eframe::egui::Key::Enter));
            let is_back = ui.button(words.get("Find Previous")).clicked();
            if ui.button(words.get("Find Next")).clicked() || is_back || is_sent {
                self.go(self.step(&self.found(), is_back));
            }
        });
        let side = (ui.available_width() - ui.spacing().scroll.allocated_width() - GAP) / 2.0;
        let row = ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for name in names {
                ui.allocate_ui(vec2(side, 0.0), |ui| {
                    ui.set_min_width(side);
                    ui.strong(name);
                });
            }
        });
        let height = height - row.response.rect.height() - 60.0;
        let font = TextStyle::Monospace.resolve(ui.style());
        let width = (side - NUMBERS).max(40.0);
        if self.width != width || self.tops.len() != self.pairs.len() + 1 {
            self.measure(ui, &font, width);
        }
        let mut scroll = ScrollArea::vertical()
            .id_salt("sides")
            .max_height(height)
            .min_scrolled_height(height)
            .auto_shrink(false);
        if std::mem::take(&mut self.is_going)
            && let Some(present) = self.present
        {
            scroll = scroll.vertical_scroll_offset((self.tops[present] - height / 3.0).max(0.0));
        }
        scroll.show_viewport(ui, |ui, seen| {
            let whole = self.tops.last().copied().unwrap_or_default();
            ui.set_height(whole);
            let origin = ui.max_rect().min;
            let first = self.tops.partition_point(|top| *top <= seen.top()).saturating_sub(1);
            for (at, pair) in self.pairs.iter().enumerate().skip(first) {
                if self.tops[at] > seen.bottom() {
                    break;
                }
                let sides = [(&pair.old, GONE), (&pair.new, COME)];
                for (index, (line, [plain, mark])) in sides.into_iter().enumerate() {
                    let left = origin.x + (side + GAP) * index as f32;
                    let rect = Rect::from_min_max(
                        pos2(left, origin.y + self.tops[at]),
                        pos2(left + side, origin.y + self.tops[at + 1]),
                    );
                    ui.push_id((at, index), |ui| {
                        show_line(ui, rect, line.as_ref(), pair.is_same, plain, mark, &font);
                    });
                }
                if self.present == Some(at) {
                    let ends = (origin.x)..=(origin.x + side * 2.0 + GAP);
                    let stroke = ui.visuals().selection.stroke;
                    ui.painter().hline(ends, origin.y + self.tops[at], stroke);
                }
            }
        });
    }

    fn measure(&mut self, ui: &Ui, font: &FontId, width: f32) {
        let mut top = 0.0;
        self.width = width;
        self.tops.clear();
        self.tops.push(top);
        for pair in &self.pairs {
            let lines = [&pair.old, &pair.new].into_iter().flatten();
            let height = |line| lay(ui, line, GONE[1], font, width).size().y;
            top += lines.map(height).fold(0.0, f32::max);
            self.tops.push(top);
        }
    }
}

fn show_line(
    ui: &mut Ui,
    rect: Rect,
    line: Option<&Line>,
    is_same: bool,
    plain: Color32,
    mark: Color32,
    font: &FontId,
) {
    let Some(line) = line else {
        ui.painter().rect_filled(rect, 0.0, ui.visuals().faint_bg_color);
        return;
    };
    if !is_same {
        ui.painter().rect_filled(rect, 0.0, plain);
    }
    let number = pos2(rect.left() + NUMBERS - 8.0, rect.top());
    let colour = ui.visuals().weak_text_color();
    let align = eframe::egui::Align2::RIGHT_TOP;
    ui.painter().text(number, align, line.number, font.clone(), colour);
    let place = rect.with_min_x(rect.left() + NUMBERS);
    let galley = lay(ui, line, mark, font, place.width());
    ui.put(Rect::from_min_size(place.min, galley.size()), Label::new(galley).selectable(true));
}

fn is_image(path: &str) -> bool {
    studio_book::Kind::of(path, None) == studio_book::Kind::Image && !path.ends_with(".svg")
}

impl Comparison {
    pub fn new(name: &str, old: Kept, differences: Differences) -> Comparison {
        let Differences { only_old, only_new, changed } = differences;
        let files = [
            ("Modified since Checkpoint", List::Changed, changed),
            ("Files Only in Checkpoint", List::OnlyOld, only_old),
            ("Files Only in Current ePub", List::OnlyNew, only_new),
        ];
        let first = files.iter().find_map(|(_, list, paths)| Some((*list, paths.first()?.clone())));
        Comparison {
            name: name.into(),
            old,
            files,
            chosen: first,
            view: View::None,
            looks: Default::default(),
        }
    }

    fn see(&self, book: Option<&Book>) -> View {
        let Some((list, path)) = &self.chosen else { return View::None };
        if is_image(path) {
            return View::Images;
        }
        let old = self.old.get(path).map(Vec::as_slice).unwrap_or_default();
        let new = book.and_then(|book| book.bytes(path));
        let new = new.as_deref().unwrap_or_default();
        match (list, as_text(path, old), as_text(path, new)) {
            (List::Changed, Some(old), Some(new)) => View::Sides(Box::new(Sides::new(&old, &new))),
            (List::OnlyOld, Some(text), _) | (List::OnlyNew, _, Some(text)) => View::Text(text),
            _ => View::Sizes([old.len(), new.len()]),
        }
    }

    fn show_files(&mut self, ui: &mut Ui, words: &Words, height: f32) {
        let scroll = ScrollArea::vertical().id_salt("compared").max_height(height);
        scroll.auto_shrink(false).show(ui, |ui| {
            for (title, list, paths) in &self.files {
                if paths.is_empty() {
                    continue;
                }
                ui.strong(format!("{} ({})", words.get(title), paths.len()));
                for path in paths {
                    let is_chosen =
                        self.chosen.as_ref().is_some_and(|(_, present)| present == path);
                    let button = Button::selectable(is_chosen, path::name(path)).truncate();
                    if ui.add(button).on_hover_text(path).clicked() && !is_chosen {
                        self.chosen = Some((*list, path.clone()));
                        self.view = View::None;
                    }
                }
                ui.add_space(8.0);
            }
        });
    }
}

impl Dialog for Comparison {
    fn title(&self) -> &'static str {
        "Results of Comparison"
    }

    fn accept_label(&self) -> Option<&'static str> {
        None
    }

    fn width(&self) -> f32 {
        1500.0
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, book: Option<&Book>) {
        let height = (ui.ctx().content_rect().height() - 200.0).max(200.0);
        if matches!(self.view, View::None) {
            self.view = self.see(book);
        }
        // The line between the two is as high as there is room for, which without
        // this would be more in each frame.
        let size = vec2(ui.available_width(), height);
        ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::Min), |ui| {
            ui.allocate_ui(vec2(ASIDE, height), |ui| {
                ui.vertical(|ui| {
                    ui.set_width(ASIDE);
                    self.show_files(ui, words, height);
                });
            });
            ui.separator();
            ui.vertical(|ui| {
                let Some((_, path)) = &self.chosen else { return };
                ui.weak(path);
                let now = words.get("Current ePub");
                match &mut self.view {
                    View::None => {}
                    View::Sides(sides) => sides.show(ui, words, [&self.name, now], height),
                    View::Text(text) => {
                        let scroll = ScrollArea::both().id_salt("text").max_height(height - 40.0);
                        scroll.auto_shrink(false).show_rows(
                            ui,
                            ui.text_style_height(&TextStyle::Monospace),
                            text.lines().count(),
                            |ui, rows| {
                                for line in text.lines().skip(rows.start).take(rows.len()) {
                                    let line = eframe::egui::RichText::new(line).monospace();
                                    ui.add(Label::new(line).extend());
                                }
                            },
                        );
                    }
                    View::Images => {
                        let new = book.and_then(|book| book.bytes(path));
                        let old = self.old.get(path).map(Vec::as_slice);
                        ui.horizontal_top(|ui| {
                            let ones = [(self.name.as_str(), old), (now, new.as_deref())];
                            for (look, (name, data)) in self.looks.iter_mut().zip(ones) {
                                let Some(data) = data else { continue };
                                ui.vertical(|ui| {
                                    ui.strong(name);
                                    look.show_data(ui, words, path, data);
                                });
                            }
                        });
                    }
                    View::Sizes(sizes) => {
                        ui.label(words.get("These binary files differ in content:"));
                        for (name, size) in [self.name.as_str(), now].into_iter().zip(sizes) {
                            ui.label(format!("{name}: {size} bytes"));
                        }
                    }
                }
            });
        });
    }

    fn accept(&mut self, _: &mut Studio, _: &Context) -> Result<(), String> {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_changes_are_gone_through_in_a_circle() {
        let mut sides = Sides::new("a\nb\nc\nd\ne", "x\ny\nc\nd\nf");
        assert_eq!((sides.changes.as_slice(), sides.present), (&[0, 4 + 2][..], Some(0)));
        sides.go(sides.step(&sides.changes, false));
        assert_eq!(sides.present, Some(6));
        sides.go(sides.step(&sides.changes, false));
        assert_eq!(sides.present, Some(0));
        sides.go(sides.step(&sides.changes, true));
        assert_eq!(sides.present, Some(6));
        sides.sought = "D".into();
        let found = sides.found();
        assert_eq!(found, [5]);
        sides.sought.clear();
        assert_eq!(sides.found(), [0; 0]);
    }
}
