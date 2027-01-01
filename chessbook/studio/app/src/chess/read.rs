//! Diagrams read out of pictures: the picture with the board marked in it and
//! the position that was read, for the user to correct.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use eframe::egui::{
    ColorImage, Context, Image, Pos2, Rect, Response, Sense, Stroke, StrokeKind, TextureHandle,
    TextureOptions, Ui, Vec2, pos2, vec2,
};
use sigil_chess::board::{Color, parse_square};
use sigil_chess::core::fen::{EMPTY_BOARD_FEN, infer_castling_from_placement};
use sigil_chess::json::json;
use sigil_chess::layout::figure::replace_image;
use sigil_chess::render::svg::{RenderOptions, RenderResult, render_svg};
use sigil_chess::vision::array::Grey;
use sigil_chess::vision::bridge::read_region;
use sigil_chess::vision::decode::decode;
use sigil_chess::vision::detect::{FenDetection, Hints};
use sigil_chess::vision::orient::{GUESSED, OTHER_WAY, Source};
use sigil_chess::vision::trained::shape::Frame;
use sigil_chess::vision::trained::{self, read_by_both};
use studio_book::{Book, Kind, path, relinked};

use super::board::{BoardView, Mode};
use super::core::{Job, News};
use super::diagram::{drawing_for, turn};
use super::pane::fen_field;
use super::read_all::ReadAll;
use super::restore::{Place, name_for, restored};
use super::settings::{check, choose};
use crate::dialogs::{Dialog, Opened};
use crate::lang::Words;
use crate::search::Change;
use crate::{Ask, Question, Studio};

/// How near the edge of the rectangle a drag takes that edge, in points.
const GRIP: f32 = 7.0;

/// The least there is to read, in pixels of the picture.
const LEAST: f32 = 24.0;

/// How much of the picture is shown around a board that is a small part of it,
/// as a share of its side.
const AROUND: f32 = 0.3;

const SIDES: [(&str, &str); 3] = [
    ("auto", "Detect automatically"),
    ("white", "White at the bottom"),
    ("black", "Black at the bottom"),
];

enum Told {
    Picture(ColorImage, Arc<Grey>),
    Read(Box<FenDetection>),
}

/// What of the rectangle a drag takes along: each of its sides, or all four.
struct Grab {
    from: Pos2,
    before: Rect,
    sides: [bool; 4],
}

/// A picture and what is read of it.
pub struct Reader {
    data: Option<(Arc<Vec<u8>>, String)>,
    /// What was read of it before, and the position the user made of that.
    known: Option<(FenDetection, Option<String>)>,
    grey: Option<Arc<Grey>>,
    picture: Option<TextureHandle>,
    job: Option<Job<Told>>,
    /// What is read, in pixels of the picture.
    region: Rect,
    /// What of the picture is shown, and whether that is all of it also when
    /// the board is a small part.
    view: Rect,
    shows_all: bool,
    grab: Option<Grab>,
    side: String,
    /// Whether the picture is upside down, once the user says so or not.
    upside_down: Option<bool>,
    found: Option<FenDetection>,
    board: BoardView,
    draft: Option<String>,
    /// White's castling and Black's, on the king's side and the queen's.
    rights: [bool; 4],
    /// Whether there is a position, read or set up.
    has_position: bool,
    wants_reading: bool,
}

const RIGHTS: [(char, &str); 4] = [
    ('K', "White castles kingside"),
    ('Q', "White castles queenside"),
    ('k', "Black castles kingside"),
    ('q', "Black castles queenside"),
];

impl Reader {
    pub fn new(data: Vec<u8>, name: &str) -> Reader {
        let mut board = BoardView::new(Mode::Setup);
        board.load(EMPTY_BOARD_FEN);
        Reader {
            data: Some((data.into(), name.into())),
            known: None,
            grey: None,
            picture: None,
            job: None,
            region: Rect::ZERO,
            view: Rect::ZERO,
            shows_all: false,
            grab: None,
            side: SIDES[0].0.into(),
            upside_down: None,
            found: None,
            board,
            draft: None,
            rights: [false; 4],
            has_position: false,
            wants_reading: false,
        }
    }

    /// The same with what was read of the picture before.
    pub fn knowing(self, found: FenDetection, fen: Option<String>) -> Reader {
        Reader { known: Some((found, fen)), ..self }
    }

    /// The position, once there is one.
    pub fn fen(&self) -> Option<String> {
        if !self.has_position {
            return None;
        }
        let rights = RIGHTS.iter().zip(self.rights).filter(|(_, has)| *has);
        let rights: String = rights.map(|((letter, _), _)| *letter).collect();
        let rights = if rights.is_empty() { "-".into() } else { rights };
        let fen = self.board.fen();
        let placement = fen.split(' ').next().unwrap_or_default();
        let turn = if self.board.board().turn.is_white() { "w" } else { "b" };
        Some(format!("{placement} {turn} {rights} - 0 1"))
    }

    /// What was read.
    pub fn found(&self) -> Option<&FenDetection> {
        self.found.as_ref()
    }

    /// Who is at the bottom of the picture.
    pub fn side(&self) -> Color {
        self.found.as_ref().map_or(Color::White, |found| found.orientation)
    }

    /// Where the board is in the picture, and what is on it. Where none was
    /// found it is what the user drew a rectangle around.
    pub fn place(&self) -> Option<Place> {
        let (found, fen) = (self.found.as_ref()?, self.fen()?);
        let number = |side: f32| f64::from(side);
        let (left, top) = (number(self.region.left()), number(self.region.top()));
        let (width, height) = (number(self.region.width()), number(self.region.height()));
        let drawn = Frame { left, top, width, height }.corners();
        let (quad, bottom) = (found.corners().unwrap_or(drawn), self.side());
        Some(Place { quad, fen, bottom, upside_down: found.upside_down })
    }

    /// Whether the picture shows much more than the board.
    pub fn is_part(&self) -> bool {
        let (Some(found), Some(grey)) = (&self.found, &self.grey) else { return false };
        let is_known = found.corners().is_some();
        found.is_part || (!is_known && self.region.area() < whole(grey).area() / 2.0)
    }

    fn put(&mut self, fen: &str) -> bool {
        let is_read = self.board.load(fen);
        if is_read {
            let rights = fen.split_whitespace().nth(2).unwrap_or_default();
            self.rights = RIGHTS.map(|(letter, _)| rights.contains(letter));
            self.has_position = true;
            self.draft = None;
        }
        is_read
    }

    /// Turns the position around with what the user has changed in it, now that
    /// they say who is at the bottom of the picture.
    fn face(&mut self, bottom: Color) {
        let Some(found) = &mut self.found else { return };
        found.orientation_source = Source::Given;
        found.warnings.retain(|warning| ![GUESSED, OTHER_WAY].contains(&warning.as_str()));
        if std::mem::replace(&mut found.orientation, bottom) == bottom {
            return;
        }
        let fen = self.board.fen();
        let mut fields = fen.split(' ');
        // The same squares from the last to the first.
        let placement: String = fields.next().unwrap_or_default().chars().rev().collect();
        let turn = fields.next().unwrap_or("w");
        let rights = infer_castling_from_placement(&placement);
        self.put(&format!("{placement} {turn} {rights} - 0 1"));
        self.board.is_flipped = !bottom.is_white();
        self.board.doubtful.iter_mut().for_each(|at| *at = 63 - *at);
    }

    fn hear(&mut self, ctx: &Context) {
        if let Some((data, name)) = self.data.take() {
            let is_known = self.known.is_some();
            let limit = ctx.input(|input| input.max_texture_side);
            self.job = Some(Job::start(ctx, move |teller| {
                let grey = match decode(&data, &name) {
                    Ok(grey) => Arc::new(grey),
                    Err(error) => {
                        let nothing = FenDetection::nothing(Some(error.message));
                        return teller.tell(Told::Read(nothing.into()));
                    }
                };
                teller.tell(Told::Picture(pixels(&data, &grey, limit), grey.clone()));
                if !is_known {
                    let found = read(&grey, None, Hints::default());
                    teller.tell(Told::Read(found.into()));
                }
            }));
        }
        let news = self.job.as_ref().map(Job::news);
        match news {
            Some(News::Some(Told::Picture(pixels, grey))) => {
                let texture = ctx.load_texture("read", pixels, TextureOptions::LINEAR);
                self.picture = Some(texture);
                (self.region, self.view) = (whole(&grey), whole(&grey));
                self.grey = Some(grey);
                if let Some((found, fen)) = self.known.take() {
                    (self.job, self.upside_down) = (None, Some(found.upside_down));
                    self.take(found);
                    if fen.is_some_and(|fen| self.put(&fen)) {
                        self.board.doubtful.clear();
                    }
                }
            }
            Some(News::Some(Told::Read(found))) => {
                self.job = None;
                self.take(*found);
            }
            Some(News::Done) => self.job = None,
            Some(News::Waiting) | None => {}
        }
        if let Some(grey) = self.grey.as_ref().filter(|_| std::mem::take(&mut self.wants_reading)) {
            let (orientation, upside_down) = (self.given(), self.upside_down);
            // The whole picture is no choice: the board is looked for in it.
            let region = Some(self.region).filter(|region| *region != whole(grey));
            let grey = grey.clone();
            self.job = Some(Job::start(ctx, move |teller| {
                let hints = Hints { orientation, upside_down, caption: "" };
                let found = read(&grey, region, hints);
                teller.tell(Told::Read(found.into()))
            }));
        }
    }

    /// Who is at the bottom, if the user says it.
    fn given(&self) -> Option<Color> {
        match self.side.as_str() {
            "white" => Some(Color::White),
            "black" => Some(Color::Black),
            _ => None,
        }
    }

    fn take(&mut self, found: FenDetection) {
        if found.ok() {
            self.put(&found.fen());
            self.board.is_flipped = !found.orientation.is_white();
            if let Some(place) = &found.board_box {
                let corner = pos2(place.left as f32, place.top as f32);
                let size = vec2(place.width as f32, place.height as f32);
                self.region = Rect::from_min_size(corner, size);
            }
        } else {
            self.board.load(EMPTY_BOARD_FEN);
            (self.has_position, self.rights) = (false, [false; 4]);
        }
        self.look();
        let uncertain = found.uncertain_squares();
        self.board.doubtful = uncertain.iter().filter_map(|it| parse_square(it)).collect();
        self.found = Some(found);
    }

    /// Brings the board near, when it is a small part of the picture: on a whole
    /// page its pieces could not be told apart.
    fn look(&mut self) {
        let Some(grey) = &self.grey else { return };
        let whole = whole(grey);
        let is_small = is_small(self.region, whole);
        self.view = if is_small && !self.shows_all {
            self.region.expand2(self.region.size() * AROUND).intersect(whole)
        } else {
            whole
        };
    }

    pub fn show(&mut self, ui: &mut Ui, words: &Words) {
        self.hear(ui.ctx());
        let side = (ui.available_width() / 2.0 - 12.0)
            .min(ui.ctx().content_rect().height() - 420.0)
            .max(160.0);
        ui.columns(2, |columns| {
            let [left, right] = columns else { return };
            self.source(left, words, side);
            self.position(right, words, side);
        });
        if self.job.is_some() {
            ui.spinner();
        } else if let Some(found) = &self.found {
            for line in report(words, found) {
                ui.label(line);
            }
        }
    }

    fn source(&mut self, ui: &mut Ui, words: &Words, side: f32) {
        let (Some(texture), Some(grey)) = (&self.picture, &self.grey) else {
            if self.job.is_none() && self.found.is_some() {
                ui.label(words.get("This image could not be opened."));
            }
            return;
        };
        let (size, view) = (whole(grey).size(), self.view);
        let scale = (ui.available_width() / view.width()).min(side / view.height());
        let (rect, response) = ui.allocate_exact_size(view.size() * scale, Sense::drag());
        let share = |place: Pos2| pos2(place.x / size.x, place.y / size.y);
        let shown = Rect::from_min_max(share(view.min), share(view.max));
        Image::new((texture.id(), rect.size())).uv(shown).paint_at(ui, rect);
        let hint = "Draw a rectangle around the board to read it.";
        let response = response.on_hover_text(words.get(hint));
        response.widget_info(|| {
            eframe::egui::WidgetInfo::labeled(
                eframe::egui::Role::Image,
                true,
                words.get("The picture"),
            )
        });
        // Where the picture begins, which may be outside of what is shown.
        let corner = rect.min - view.min.to_vec2() * scale;
        self.wants_reading |= self.drag(&response, corner, scale, size);
        let marked = Rect::from_min_size(
            corner + self.region.min.to_vec2() * scale,
            self.region.size() * scale,
        );
        let stroke = Stroke::new(2.0, ui.visuals().selection.stroke.color);
        ui.painter_at(rect).rect_stroke(marked, 0.0, stroke, StrokeKind::Inside);
        ui.horizontal(|ui| {
            let label = ui.label(words.get("Orientation:"));
            let before = self.side.clone();
            choose(ui, words, "side", &mut self.side, SIDES).labelled_by(label.id);
            if self.side == before {
                return;
            }
            match self.given().filter(|_| self.has_position) {
                Some(bottom) => self.face(bottom),
                None => self.wants_reading = true,
            }
        });
        let is_small = self.grey.as_ref().is_some_and(|grey| is_small(self.region, whole(grey)));
        if (is_small || self.shows_all)
            && check(ui, words, true, &mut self.shows_all, "Show the whole image").changed()
        {
            self.look();
        }
        if let Some(found) = &self.found {
            let mut is_over = self.upside_down.unwrap_or(found.upside_down);
            let name = "The picture is upside down";
            if check(ui, words, self.job.is_none(), &mut is_over, name).changed() {
                (self.upside_down, self.wants_reading) = (Some(is_over), true);
            }
        }
    }

    /// Has a drag change the rectangle. Says whether it is over, and changed
    /// it.
    fn drag(&mut self, response: &Response, corner: Pos2, scale: f32, size: Vec2) -> bool {
        let at = |place: Pos2| ((place - corner) / scale).to_pos2();
        if response.drag_started() {
            let from = response.ctx.input(|input| input.pointer.press_origin());
            self.grab = from.map(|from| grab(self.region, at(from), GRIP / scale));
        }
        let (Some(grab), Some(place)) = (&self.grab, response.interact_pointer_pos()) else {
            return false;
        };
        if response.drag_stopped() {
            let before = grab.before;
            self.grab = None;
            if self.region.width() < LEAST || self.region.height() < LEAST {
                self.region = before;
            }
            return self.region != before;
        }
        self.region = pulled(grab, at(place), size);
        false
    }

    fn position(&mut self, ui: &mut Ui, words: &Words, side: f32) {
        let before = *self.board.board();
        if self.board.show(ui, words, side) {
            // What the user has just put there is not in doubt. The others are.
            let now = *self.board.board();
            self.board.doubtful.retain(|at| now.piece_at(*at) == before.piece_at(*at));
            (self.has_position, self.draft) = (true, None);
        }
        let mut fen = self.draft.clone().or_else(|| self.fen()).unwrap_or_default();
        if fen_field(ui, words, &mut fen, &mut self.draft) && self.put(&fen) {
            self.board.doubtful.clear();
        }
        turn(ui, words, &mut self.board);
        ui.horizontal(|ui| {
            ui.label(words.get("Castling:"));
            for ((letter, name), has) in RIGHTS.into_iter().zip(&mut self.rights) {
                let tick = ui.checkbox(has, letter.to_string());
                tick.accessible_name(words.get(name)).on_hover_text(words.get(name));
            }
        });
    }
}

fn whole(grey: &Grey) -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(grey.width as f32, grey.height as f32))
}

/// Whether a rectangle is so small a part of the picture that it is better seen
/// from near.
fn is_small(region: Rect, whole: Rect) -> bool {
    region.area() < whole.area() / 4.0
}

/// The picture to show, in its colours when they can be had.
fn pixels(data: &[u8], grey: &Grey, limit: usize) -> ColorImage {
    let Ok(picture) = image::load_from_memory(data) else {
        return ColorImage::from_gray([grey.width, grey.height], &grey.to_bytes());
    };
    let limit = limit as u32;
    let is_large = picture.width().max(picture.height()) > limit;
    let picture = if is_large { picture.thumbnail(limit, limit) } else { picture };
    let pixels = picture.to_rgba8();
    let size = [pixels.width() as usize, pixels.height() as usize];
    ColorImage::from_rgba_unmultiplied(size, &pixels)
}

fn read(grey: &Grey, region: Option<Rect>, hints: Hints) -> FenDetection {
    let found = match region {
        Some(region) => {
            let number = |number: f32| number.round() as i64;
            let region = json!({
                "left": number(region.left()), "top": number(region.top()),
                "width": number(region.width()), "height": number(region.height()),
            });
            read_region(grey, &region, hints, read_by_both)
        }
        None => return read_by_both(grey.view(), hints),
    };
    found.unwrap_or_else(|error| FenDetection::nothing(Some(error.message)))
}

fn grab(region: Rect, from: Pos2, grip: f32) -> Grab {
    let is_near = region.expand(grip).contains(from);
    let near = |a: f32, b: f32| is_near && (a - b).abs() < grip;
    let mut sides = [
        near(from.x, region.left()),
        near(from.y, region.top()),
        near(from.x, region.right()),
        near(from.y, region.bottom()),
    ];
    if !sides.contains(&true) && region.contains(from) {
        sides = [true; 4];
    }
    Grab { from, before: region, sides }
}

/// The rectangle after `grab` was pulled to `to`, inside a picture of `size`.
fn pulled(grab: &Grab, to: Pos2, size: Vec2) -> Rect {
    let picture = Rect::from_min_size(Pos2::ZERO, size);
    if !grab.sides.contains(&true) {
        return Rect::from_two_pos(picture.clamp(grab.from), picture.clamp(to));
    }
    let by = to - grab.from;
    if grab.sides == [true; 4] {
        let room = size - grab.before.size();
        let corner = grab.before.min + by;
        let corner =
            pos2(corner.x.clamp(0.0, room.x.max(0.0)), corner.y.clamp(0.0, room.y.max(0.0)));
        return Rect::from_min_size(corner, grab.before.size());
    }
    let mut rect = grab.before;
    let [left, top, right, bottom] = grab.sides;
    for (is_held, side, by) in [
        (left, &mut rect.min.x, by.x),
        (top, &mut rect.min.y, by.y),
        (right, &mut rect.max.x, by.x),
        (bottom, &mut rect.max.y, by.y),
    ] {
        if is_held {
            *side += by;
        }
    }
    // One pulled past the other side goes on from there.
    Rect::from_two_pos(rect.min, rect.max).intersect(picture)
}

/// What there is to say of a reading: how sure it is, and what of it was read
/// and what only guessed.
fn report(words: &Words, found: &FenDetection) -> Vec<String> {
    if !found.ok() {
        let said =
            "No board was found in this image. Draw a rectangle around the board to read it.";
        return std::iter::once(words.get(said).to_string())
            .chain(found.warnings.iter().map(|warning| words.get(warning).to_string()))
            .collect();
    }
    let side = if found.orientation.is_white() { "White" } else { "Black" };
    let said = if found.template_set == trained::NAME {
        "Read by the trained network with %2 at the bottom, %3 per cent confident."
    } else {
        "Read as %1 with %2 at the bottom, %3 per cent confident."
    };
    let said = words.with(said, &found.template_set).replace("%2", words.get(side));
    let mut lines = vec![said.replace("%3", &format!("{:.0}", found.confidence * 100.0))];

    let (mut read, mut guessed) = (Vec::new(), Vec::new());
    match found.orientation_source {
        Source::Coordinates => {
            read.push(words.get("which way round it is (from the coordinates)").to_string());
        }
        Source::Given => read.push(words.get("which way round it is (you said)").to_string()),
        _ => guessed.push(words.get("which way round it is")),
    }
    if found.side_to_move_source == Source::Caption {
        read.push(words.with("side to move (from \"%1\")", &found.side_to_move_evidence));
    } else {
        guessed.push(words.get("side to move"));
    }
    guessed.push(words.get("castling rights"));
    if !read.is_empty() {
        lines.push(words.with("Read: %1.", &read.join(", ")));
    }
    lines.push(words.with("Guessed, check these: %1.", &guessed.join(", ")));
    let uncertain = found.uncertain_squares().len();
    if uncertain > 0 {
        let said = "%1 square(s) marked in amber were not certain.";
        lines.push(words.with(said, &uncertain.to_string()));
    }
    lines.extend(found.warnings.iter().map(|warning| words.get(warning).to_string()));
    let legal = "Corrected to make the position legal — %1";
    lines.extend(found.repaired.iter().map(|repair| words.with(legal, repair)));
    lines
}

/// One picture of the book, or of the disk.
pub struct ReadDiagram {
    reader: Reader,
    /// Where the picture is in the book.
    path: Option<String>,
    is_replacing: bool,
    /// Whether only the board is drawn anew, when the picture shows more.
    keeps_rest: bool,
    wants_all: bool,
}

impl ReadDiagram {
    /// Puts what was read in the place of the picture. Says in how many
    /// chapters it did.
    fn replace(&self, studio: &mut Studio, ctx: &Context, path: &str) -> Result<usize, String> {
        let (Some(book), Some(place)) = (studio.book(), self.reader.place()) else {
            return Ok(0);
        };
        let is_restoring = self.keeps_rest && self.reader.is_part();
        let new = if is_restoring {
            New::Restored(vec![place])
        } else {
            New::Diagram(studio.drawn(&place.fen, place.bottom)?)
        };
        let options = &studio.chess.diagram;
        let done = Replacing::of(book, options, vec![(path.to_string(), new)]).run()?;
        let files = done.files;
        if files > 0 {
            studio.take_replaced(ctx, done)?;
            let said = if is_restoring {
                "Board drawn anew in the image, in %1 file(s)."
            } else {
                "Image replaced by the diagram in %1 file(s)."
            };
            studio.status = studio.words.with(said, &files.to_string());
        }
        Ok(files)
    }
}

impl Dialog for ReadDiagram {
    fn title(&self) -> &'static str {
        "Read Diagram"
    }

    fn accept_label(&self) -> Option<&'static str> {
        Some("Insert Diagram")
    }

    fn can_accept(&self) -> bool {
        self.reader.fen().is_some()
    }

    fn width(&self) -> f32 {
        900.0
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        self.reader.show(ui, words);
        if self.path.is_some() {
            let hint = "Typically shrinks the file by 60 to 90 per cent, and the diagram stays \
                        sharp at any size.";
            let name = "Replace the image with a vector diagram";
            check(ui, words, true, &mut self.is_replacing, name).on_hover_text(words.get(hint));
            if self.reader.is_part() {
                let name = "Draw only the board anew and keep the rest of the image";
                check(ui, words, self.is_replacing, &mut self.keeps_rest, name);
            }
            let is_one_of_many = |found: &FenDetection| {
                found.warnings.iter().any(|warning| warning == trained::ONE_OF_MANY)
            };
            if self.reader.found().is_some_and(is_one_of_many) {
                self.wants_all = ui.button(words.get("Read Every Board of This Image")).clicked();
            }
        }
    }

    fn follow_up(&mut self, studio: &mut Studio, _: &Context) -> Result<(), String> {
        if let Some(path) = self.path.as_ref().filter(|_| std::mem::take(&mut self.wants_all)) {
            studio.dialog = Some(Opened::new(ReadAll::of(vec![path.clone()], true)));
        }
        Ok(())
    }

    fn accept(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        let Some(fen) = self.reader.fen() else { return Ok(()) };
        if let Some(path) = self.path.as_ref().filter(|_| self.is_replacing)
            && self.replace(studio, ctx, path)? > 0
        {
            return Ok(());
        }
        if studio.active_chapter().is_some() {
            let drawn = studio.drawn(&fen, self.reader.side())?;
            return studio.insert_diagram(ctx, &drawn);
        }
        studio.chess.pane.show_position(&fen);
        studio.chess.is_shown = true;
        studio.say("Position read. Open an XHTML file to insert it as a diagram.");
        Ok(())
    }
}

/// What takes the place of a picture.
pub enum New {
    Diagram(RenderResult),
    /// The same picture with these boards drawn anew.
    Restored(Vec<Place>),
}

/// Pictures of the book that give way to others, in every chapter that shows
/// them. The pictures themselves stay in the book.
pub struct Replacing {
    chapters: BTreeMap<String, String>,
    options: RenderOptions,
    pictures: Vec<Swap>,
}

struct Swap {
    picture: String,
    /// The bytes of the picture, when they are needed.
    data: Arc<[u8]>,
    new: New,
    /// Where in the book that goes.
    place: String,
}

/// What came of it.
pub struct Replaced {
    /// The chapters after each picture of theirs, for the user to undo them one
    /// by one.
    steps: Vec<(String, Vec<Change>)>,
    made: BTreeMap<String, Vec<u8>>,
    /// How many diagrams were drawn.
    pub diagrams: usize,
    /// In how many chapters.
    pub files: usize,
}

impl Replacing {
    pub fn of(book: &Book, options: &RenderOptions, pictures: Vec<(String, New)>) -> Replacing {
        let chapters = book.paths().filter(|path| book.kind(path) == Kind::Chapter);
        let chapters =
            chapters.filter_map(|path| Some((path.to_string(), book.text(path)?.to_string())));
        let (mut swaps, mut names) = (Vec::new(), Vec::new());
        for (picture, new) in pictures {
            let (data, place) = match &new {
                New::Diagram(drawn) => (Arc::default(), drawing_path(book, drawn)),
                New::Restored(_) => {
                    let data = book.bytes(&picture).unwrap_or_default();
                    let name = book.free_name(&name_for(path::name(&picture), &data), &names);
                    names.push(name.clone());
                    (data, format!("{}{name}", path::folder(&picture)))
                }
            };
            swaps.push(Swap { picture, data, new, place });
        }
        Replacing { chapters: chapters.collect(), options: options.clone(), pictures: swaps }
    }

    pub fn run(mut self) -> Result<Replaced, String> {
        let mut done = Replaced { steps: Vec::new(), made: BTreeMap::new(), diagrams: 0, files: 0 };
        for Swap { picture, data, new, place } in self.pictures {
            let name = path::name(&picture);
            if name == path::name(&place) {
                continue;
            }
            let names = [name.to_string(), path::encode(name)];
            let before = done.steps.len();
            for (chapter, text) in &mut self.chapters {
                // Most chapters do not show it, and to look closely takes time.
                if !names.iter().any(|name| text.contains(name)) {
                    continue;
                }
                let after = match &new {
                    New::Diagram(drawn) => {
                        replace_image(text, &names, &drawing_for(drawn, &place, chapter))
                    }
                    New::Restored(_) => {
                        relinked(text, chapter, &picture, &place).unwrap_or_else(|| text.clone())
                    }
                };
                if after != *text {
                    done.steps.push((chapter.clone(), vec![changed(text, &after)]));
                    *text = after;
                }
            }
            if done.steps.len() > before {
                let (made, count) = match new {
                    New::Diagram(drawn) => (drawn.svg.into_bytes(), 1),
                    New::Restored(boards) => {
                        (restored(&data, &boards, &self.options)?, boards.len())
                    }
                };
                done.diagrams += count;
                done.made.insert(place, made);
            }
        }
        let files: BTreeSet<&String> = done.steps.iter().map(|(chapter, _)| chapter).collect();
        done.files = files.len();
        Ok(done)
    }
}

/// What is another in the new text.
fn changed(old: &str, new: &str) -> Change {
    let same = |(one, other): &(char, char)| one == other;
    let start: usize =
        old.chars().zip(new.chars()).take_while(same).map(|(it, _)| it.len_utf8()).sum();
    let ends = old[start..].chars().rev().zip(new[start..].chars().rev());
    let end: usize = ends.take_while(same).map(|(it, _)| it.len_utf8()).sum();
    (start..old.len() - end, new[start..new.len() - end].into())
}

/// Where the drawing is in the book, or goes.
pub fn drawing_path(book: &Book, drawn: &RenderResult) -> String {
    // The name says what it shows, so the same one is never there twice.
    let name = format!("dg_{}.svg", drawn.cache_key);
    let present = book.paths().find(|it| path::name(it) == name).map(str::to_string);
    present.unwrap_or_else(|| format!("{}{name}", book.folder_for(Kind::Image)))
}

impl Studio {
    /// The diagram of a position that was read, as the others are drawn but
    /// the way round it was.
    pub(crate) fn drawn(&self, fen: &str, side: Color) -> Result<RenderResult, String> {
        draw(&self.chess.diagram, fen, side)
    }

    pub(crate) fn take_replaced(&mut self, ctx: &Context, done: Replaced) -> Result<(), String> {
        let Replaced { steps, made, .. } = done;
        self.alter(ctx, &BTreeMap::new(), |book| {
            let made = made.into_iter().filter(|(path, _)| !book.contains(path));
            let made = made.collect();
            book.add_built(made)
        })?;
        if let Some(open) = &mut self.open {
            for step in steps {
                open.apply(&[step]);
            }
            open.settle(ctx.input(|input| input.time));
        }
        Ok(())
    }

    pub(crate) fn read_diagram(&mut self) {
        let path = self.chosen_image();
        let (data, name) = if let Some(path) = &path {
            let data = self.book().and_then(|book| Some(book.bytes(path)?.to_vec()));
            (data.unwrap_or_default(), path.clone())
        } else {
            let Some(file) = (self.ask)(&self.words, Ask::Picture).pop() else { return };
            let name = file.display().to_string();
            let Ok(data) = std::fs::read(&file) else {
                let said = self.words.with("Could not read %1.", &name);
                self.question = Some(Question::Notice(said));
                return;
            };
            (data, name)
        };
        self.dialog = Some(Opened::new(ReadDiagram {
            reader: Reader::new(data, &name),
            is_replacing: path.is_some(),
            path,
            keeps_rest: true,
            wants_all: false,
        }));
    }
}

pub fn draw(options: &RenderOptions, fen: &str, side: Color) -> Result<RenderResult, String> {
    let orientation = if side.is_white() { "white" } else { "black" };
    let options = RenderOptions {
        orientation: orientation.into(),
        caption: String::new(),
        ..options.clone()
    };
    render_svg(fen, &options).map_err(|error| error.message)
}

#[cfg(test)]
mod tests {
    use sigil_chess::board::STARTING_FEN;

    use super::*;

    const SIZE: Vec2 = vec2(200.0, 100.0);

    fn rect(left: f32, top: f32, right: f32, bottom: f32) -> Rect {
        Rect::from_min_max(pos2(left, top), pos2(right, bottom))
    }

    #[test]
    fn a_drag_moves_pulls_or_draws_the_rectangle() {
        let region = rect(50.0, 20.0, 100.0, 70.0);
        let drag = |from: Pos2, to: Pos2| pulled(&grab(region, from, 5.0), to, SIZE);
        assert_eq!(drag(pos2(75.0, 45.0), pos2(85.0, 40.0)), rect(60.0, 15.0, 110.0, 65.0));
        assert_eq!(drag(pos2(75.0, 45.0), pos2(500.0, 45.0)), rect(150.0, 20.0, 200.0, 70.0));
        assert_eq!(drag(pos2(101.0, 45.0), pos2(121.0, 99.0)), rect(50.0, 20.0, 120.0, 70.0));
        assert_eq!(drag(pos2(50.0, 20.0), pos2(40.0, 10.0)), rect(40.0, 10.0, 100.0, 70.0));
        assert_eq!(drag(pos2(150.0, 90.0), pos2(120.0, 300.0)), rect(120.0, 90.0, 150.0, 100.0));
    }

    #[test]
    fn a_picture_gives_way_wherever_it_is_shown_and_only_there() {
        let chapter = |body: &str| format!("<html><body>{body}</body></html>");
        let book = Book::of([
            ("O/i/a 1.png".to_string(), Vec::new()),
            ("O/i/b.png".into(), Vec::new()),
            ("O/t/1.xhtml".into(), chapter("<p><img src=\"../i/a%201.png\"/></p>").into()),
            ("O/t/2.xhtml".into(), chapter("<p>x <img src=\"../i/b.png\"/></p>").into()),
        ]);
        let drawn = draw(&RenderOptions::default(), STARTING_FEN, Color::Black).unwrap();
        let pictures = vec![("O/i/a 1.png".into(), New::Diagram(drawn))];
        let done = Replacing::of(&book, &RenderOptions::default(), pictures).run().unwrap();
        assert_eq!((done.diagrams, done.files, done.made.len()), (1, 1, 1));
        let [(chapter, changes)] = &done.steps[..] else { panic!("one chapter shows it") };
        assert_eq!(chapter, "O/t/1.xhtml");
        let [(range, new)] = &changes[..] else { panic!("in one place") };
        assert!(new.contains("class=\"cb-diagram\""), "{new}");
        assert!(!book.text(chapter).unwrap()[..range.start].contains("<img"));
        assert!(done.made.keys().next().unwrap().starts_with("O/i/dg_"));
    }

    #[test]
    fn what_was_guessed_is_never_said_to_be_read() {
        let mut found = FenDetection::nothing(None);
        found.placement = "8/8/8/8/8/8/8/K1k5".into();
        let lines = report(&Words::default(), &found);
        let all = "Guessed, check these: which way round it is, side to move, castling rights.";
        assert_eq!(lines[1..], [all]);
        found.orientation_source = Source::Coordinates;
        let lines = report(&Words::default(), &found);
        assert_eq!(lines[1], "Read: which way round it is (from the coordinates).");
    }
}
