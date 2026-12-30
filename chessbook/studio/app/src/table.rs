//! Lists of rows with several columns, which can be ticked, sorted and chosen.

use eframe::egui::{
    Align2, Checkbox, Rect, Response, Role, ScrollArea, Sense, TextStyle, Ui, WidgetInfo, pos2,
    text::LayoutJob, text::TextWrapping, vec2,
};

use crate::lang::Words;

/// The name of a column, in English, and how much of the width is its.
pub type Column = (&'static str, f32);

/// Room for the tick before a row.
const TICK: f32 = 24.0;

const GAP: f32 = 6.0;

/// Where the columns are in a row.
fn parts(rect: Rect, columns: &[Column]) -> impl Iterator<Item = Rect> {
    let whole: f32 = columns.iter().map(|(_, share)| share).sum();
    let width = rect.width() - TICK;
    let mut left = rect.left() + TICK;
    columns.iter().map(move |(_, share)| {
        let right = left + width * share / whole;
        let part = Rect::from_min_max(pos2(left, rect.top()), pos2(right - GAP, rect.bottom()));
        left = right;
        part
    })
}

fn write(ui: &Ui, rect: Rect, text: &str, is_strong: bool) {
    let visuals = ui.visuals();
    let colour = if is_strong { visuals.strong_text_color() } else { visuals.text_color() };
    // Only the first line: a note may have more of them.
    let text = text.lines().next().unwrap_or_default().to_string();
    let mut job = LayoutJob::simple_singleline(text, TextStyle::Body.resolve(ui.style()), colour);
    job.wrap = TextWrapping::truncate_at_width(rect.width());
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let place = Align2::LEFT_CENTER.align_size_within_rect(galley.size(), rect);
    ui.painter().galley(place.min, galley, colour);
}

/// The names of the columns. Gives the one that was clicked, to sort by it.
pub fn head(ui: &mut Ui, words: &Words, columns: &[Column]) -> Option<usize> {
    let size = vec2(ui.available_width(), ui.spacing().interact_size.y);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let mut chosen = None;
    for (index, (part, (name, _))) in parts(rect, columns).zip(columns).enumerate() {
        let name = words.get(name);
        let response = ui.interact(part, ui.scope_id().with(("column", index)), Sense::click());
        response.widget_info(|| WidgetInfo::labeled(Role::Button, true, name));
        write(ui, part, name, true);
        // There may be no room for the whole of it.
        if response.on_hover_text(name).clicked() {
            chosen = Some(index);
        }
    }
    chosen
}

/// What the columns come to, under a list.
pub fn foot(ui: &mut Ui, columns: &[Column], texts: &[String]) {
    let size = vec2(ui.available_width(), ui.spacing().interact_size.y);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let name = texts.iter().filter(|text| !text.is_empty()).cloned().collect::<Vec<_>>().join(", ");
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, &name));
    for (part, text) in parts(rect, columns).zip(texts) {
        write(ui, part, text, true);
    }
}

/// One row. `tick` is there for the rows that can be ticked.
pub fn row(
    ui: &mut Ui,
    columns: &[Column],
    texts: &[&str],
    is_chosen: bool,
    tick: Option<&mut bool>,
) -> Response {
    let size = vec2(ui.available_width(), ui.spacing().interact_size.y);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    let name = texts.iter().filter(|text| !text.is_empty()).copied().collect::<Vec<_>>().join(", ");
    let place = rect.with_min_x(rect.left() + TICK);
    let response = ui.interact(place, ui.scope_id().with("row"), Sense::click());
    response.widget_info(|| WidgetInfo::selected(Role::Button, true, is_chosen, &name));
    let visuals = ui.style().interact_selectable(&response, is_chosen);
    if is_chosen || response.hovered() || response.has_focus() {
        ui.painter().rect_filled(place, visuals.corner_radius, visuals.weak_bg_fill);
    }
    for (part, text) in parts(rect, columns).zip(texts) {
        write(ui, part, text, false);
    }
    if let Some(tick) = tick {
        let place = rect.with_max_x(rect.left() + TICK);
        ui.put(place, Checkbox::without_text(tick)).accessible_name(name);
    }
    response
}

/// A list of `count` rows, this high.
pub fn rows(
    ui: &mut Ui,
    name: &str,
    height: f32,
    count: usize,
    mut row: impl FnMut(&mut Ui, usize),
) {
    let line = ui.spacing().interact_size.y;
    ScrollArea::vertical()
        .id_salt(name)
        .max_height(height)
        .min_scrolled_height(height)
        .auto_shrink(false)
        .show_rows(ui, line, count, |ui, shown| {
            shown.for_each(|index| {
                ui.push_id(index, |ui| row(ui, index));
            });
        });
}
