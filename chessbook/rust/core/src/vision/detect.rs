//! Reading a chess diagram back out of a picture.
//!
//! The target is printed and digital diagrams -- scans, PDF pages, screenshots
//! -- not photographs of a board at an angle. The board is found and cut into
//! cells; the board itself says which squares are light and which are empty;
//! then every occupied cell is compared with every template set, and the set
//! that explains the whole board best wins. An illegal position is repaired
//! where the reading was doubtful anyway.
//!
//! Only the placement of the pieces is in a picture. The other fields are
//! guesses and are listed as such: see chessbook/SPEC.md section 6.3.

use super::array::{Grey, View, dot, mean, median, quantile};
use super::caption::side_to_move;
use super::hatching::{SOFT, grain, is_hatched, softened, without_hatching};
pub use super::locate::BoardBox;
use super::locate::{cells, chequered, corner_shade, locate_board};
use super::orient::{Grid, Source, detect_orientation, facing};
use super::templates::{CELL, CLASSES, TemplateSet, fit_cell, normalised, trim_cell};
use super::trained::shape::Quad;
use crate::board::Color;
use crate::core::fen::{Fields, fen_from_placement, infer_castling_from_placement, validate_fen};
use crate::json::{Value, json};
use crate::pystr::round;

/// A square below this is flagged for review rather than trusted.
pub const CONFIDENT: f64 = 0.75;

/// How far above the empty squares' own scatter a square must stand to count
/// as occupied. Swept against chessbook/tools/vision_benchmark.py.
const INK_DISPERSION: f64 = 4.0;

/// How well the winning template must match before a square holds a piece at
/// all. On the degraded corpus the worst real piece scores 0.72 and the best
/// phantom 0.66; at 0.80 real pieces go missing. Move it only on a measurement.
const MINIMUM_FIT: f64 = 0.70;

/// How many of the quietest dark squares are taken for empty ones.
const SURELY_EMPTY: usize = 4;

/// What taking the hatching off may leave on an empty square, as a share of the
/// way from ink to paper. Nearly all traces are below it. From 0.09 on, white
/// pawns in the thinnest lines go missing.
const TRACES: f64 = 0.07;

/// What was read from one square.
///
/// `fit` is how closely the winning template resembled the cell, and tells the
/// diagram's style. `confidence` is how far ahead of the runner-up it was, and
/// sends a square to the reviewer: a cell that two templates explain equally
/// well fits both and decides nothing.
#[derive(Clone, Debug, Default)]
pub struct SquareReading {
    pub square: String,
    pub piece: Option<char>,
    pub is_light: bool,
    pub confidence: f64,
    pub fit: f64,
    pub runner_up: Option<char>,
}

/// The result of reading a diagram. `placement` is empty when there is none.
#[derive(Clone, Debug)]
pub struct FenDetection {
    pub placement: String,
    pub side_to_move: Color,
    pub castling: String,
    pub confidence: f64,
    pub squares: Vec<SquareReading>,
    pub inferred_fields: Vec<&'static str>,
    pub template_set: String,
    /// For showing the crop: a wrong one is obvious on sight and inexplicable
    /// from the position alone.
    pub board_box: Option<BoardBox>,
    /// Its corners as it lies, in pixels of the picture, when that is known
    /// better than the box tells.
    pub quad: Option<Quad>,
    /// Whether the picture shows much more than this board, which would be lost
    /// with it. Only the trained reader says.
    pub is_part: bool,
    pub orientation: Color,
    /// Whether the picture itself lies on its head. The squares are those of
    /// the picture put upright.
    pub upside_down: bool,
    pub orientation_source: Source,
    pub orientation_confidence: f64,
    /// A square is uncertain below this confidence.
    pub sure_from: f64,
    pub side_to_move_source: Source,
    pub side_to_move_evidence: String,
    pub repaired: Vec<String>,
    pub warnings: Vec<String>,
}

impl FenDetection {
    /// Nothing read yet, or nothing to read, for this reason.
    pub fn nothing(warning: Option<String>) -> FenDetection {
        FenDetection {
            placement: String::new(),
            side_to_move: Color::White,
            castling: "-".into(),
            confidence: 0.0,
            squares: Vec::new(),
            inferred_fields: Vec::new(),
            template_set: String::new(),
            board_box: None,
            quad: None,
            is_part: false,
            orientation: Color::White,
            upside_down: false,
            orientation_source: Source::Default,
            orientation_confidence: 0.0,
            sure_from: CONFIDENT,
            side_to_move_source: Source::Default,
            side_to_move_evidence: String::new(),
            repaired: Vec::new(),
            warnings: warning.into_iter().collect(),
        }
    }

    pub fn ok(&self) -> bool {
        !self.placement.is_empty()
    }

    pub fn side_letter(&self) -> &'static str {
        if self.side_to_move.is_white() { "w" } else { "b" }
    }

    pub fn fen(&self) -> String {
        format!("{} {} {} - 0 1", self.placement, self.side_letter(), self.castling)
    }

    pub fn uncertain_squares(&self) -> Vec<&str> {
        let uncertain = self.squares.iter().filter(|it| it.confidence < self.sure_from);
        uncertain.map(|square| square.square.as_str()).collect()
    }

    /// The corners of the board in the picture.
    pub fn corners(&self) -> Option<Quad> {
        self.quad.or_else(|| self.board_box.map(|board| board.corners()))
    }

    /// Says where the board is in the picture that this one was cut out of.
    pub fn shift(&mut self, top: usize, left: usize) {
        if let Some(board) = &mut self.board_box {
            board.top += top;
            board.left += left;
        }
        self.quad = self.quad.map(|quad| quad.shifted(left as f64, top as f64));
    }

    /// The shape dialogs read.
    pub fn to_value(&self) -> Value {
        let squares: Vec<Value> = self
            .squares
            .iter()
            .map(|square| {
                json!({
                    "square": square.square,
                    "piece": square.piece,
                    "confidence": round(square.confidence, 4),
                    "runner_up": square.runner_up,
                })
            })
            .collect();
        json!({
            "ok": self.ok(),
            "fen": self.fen(),
            "placement": self.placement,
            "side_to_move": self.side_letter(),
            "castling": self.castling,
            "confidence": round(self.confidence, 4),
            "template_set": self.template_set,
            "board_box": self.board_box.map(|board| json!({
                "top": board.top,
                "left": board.left,
                "height": board.height,
                "width": board.width,
            })),
            "orientation": facing(self.orientation),
            "upside_down": self.upside_down,
            "orientation_source": self.orientation_source.name(),
            "orientation_confidence": round(self.orientation_confidence, 4),
            "side_to_move_source": self.side_to_move_source.name(),
            "side_to_move_evidence": self.side_to_move_evidence,
            "inferred_fields": self.inferred_fields,
            "uncertain_squares": self.uncertain_squares(),
            "repaired": self.repaired,
            "warnings": self.warnings,
            "squares": squares,
        })
    }
}

/// What the caller already knows about a diagram.
#[derive(Clone, Copy, Default)]
pub struct Hints<'a> {
    /// Who sits at the bottom; worked out from the picture when not given.
    pub orientation: Option<Color>,
    /// Whether the picture lies on its head. Only the trained reader asks.
    pub upside_down: Option<bool>,
    /// The text printed beside it, the best evidence of side to move.
    pub caption: &'a str,
}

/// Reads a diagram. A picture without one gives an empty result that says why.
pub fn detect_fen(
    grey: View,
    hints: Hints,
    sets: &[TemplateSet],
    may_repair: bool,
) -> FenDetection {
    let (board, note) = match locate_board(grey) {
        Ok(found) => found,
        Err(reason) => return FenDetection::nothing(Some(reason)),
    };
    let mut result = FenDetection::nothing(Some(note).filter(|note| !note.is_empty()));
    result.board_box = Some(board);
    let cells: Vec<Grey> = cells(board.crop(grey)).map(|cell| fit_cell(trim_cell(cell))).collect();
    let Some((readings, template_set, score)) = classify_board(&cells, sets) else {
        result.warnings.push("no template set matched this diagram".into());
        return result;
    };
    result.squares = readings;
    result.template_set = template_set;
    result.confidence = score;

    settle_orientation(&mut result, grey, &board, hints.orientation);
    name_squares(&mut result);
    if may_repair {
        repair(&mut result);
    }

    guess_the_rest(&mut result, hints.caption);
    result
}

/// Names the squares and puts together the placement.
fn name_squares(result: &mut FenDetection) {
    for (index, reading) in result.squares.iter_mut().enumerate() {
        reading.square = square_name(index, result.orientation);
    }
    result.placement = to_placement(&result.squares, result.orientation);
}

/// Works out from its squares and its orientation what else a reading has.
pub fn complete(result: &mut FenDetection, caption: &str) {
    name_squares(result);
    guess_the_rest(result, caption);
}

fn guess_the_rest(result: &mut FenDetection, caption: &str) {
    if let Some(found) = side_to_move(caption) {
        result.side_to_move = found.side;
        result.side_to_move_source = Source::Caption;
        result.side_to_move_evidence = found.evidence;
    } else {
        result.side_to_move = legal_turn(&result.placement).unwrap_or(Color::White);
        result.inferred_fields.push("side_to_move");
    }
    result.castling = infer_castling_from_placement(&result.placement);
    result.inferred_fields.extend(["castling", "en_passant", "halfmove", "fullmove"]);
    if !matches!(result.orientation_source, Source::Coordinates | Source::Given) {
        result.inferred_fields.push("orientation");
    }
}

fn settle_orientation(
    result: &mut FenDetection,
    grey: View,
    board: &BoardBox,
    given: Option<Color>,
) {
    if let Some(bottom) = given {
        result.orientation = bottom;
        result.orientation_source = Source::Given;
        result.orientation_confidence = 1.0;
        return;
    }
    let grid: Grid = std::array::from_fn(|row| {
        std::array::from_fn(|column| result.squares[row * 8 + column].piece)
    });
    let reading = detect_orientation(grey, board, Some(&grid));
    result.orientation = reading.bottom;
    result.orientation_source = reading.source;
    result.orientation_confidence = reading.confidence;
    result.warnings.extend(reading.warnings);
}

/// Classifies with every set and keeps the one that fits best, with its name
/// and mean fit.
fn classify_board(
    cells: &[Grey],
    sets: &[TemplateSet],
) -> Option<(Vec<SquareReading>, String, f64)> {
    let shades = shade_map(cells);
    let cleaned = without_lines(cells, &shades);
    let traces = if cleaned.is_some() { TRACES * ink_to_paper(cells) } else { 0.0 };
    let occupied = occupancy(cleaned.as_deref().unwrap_or(cells), &shades, traces);
    let as_drawn = best_set(cells, &shades, &occupied, sets)?;
    let (cells, backgrounds, best) = match &cleaned {
        None => (cells, shades.clone(), as_drawn),
        Some(cleaned) => {
            // Without its hatching a dark square is as white as a light one.
            // But a chess font has hatching of its own, and with that in its
            // templates the cells as they were may fit better.
            let white = vec![true; shades.len()];
            let best = best_set(cleaned, &white, &occupied, sets)?;
            if best.2 > as_drawn.2 {
                (cleaned.as_slice(), white, best)
            } else {
                (cells, shades.clone(), as_drawn)
            }
        }
    };
    let (mut readings, set, score) = best;
    drop_unmatched(&mut readings, cells, &backgrounds, set);
    for (reading, is_light) in readings.iter_mut().zip(shades) {
        reading.is_light = is_light;
    }
    Some((readings, set.identifier.clone(), score))
}

/// The cells of a board with hatched dark squares, as they would be on white
/// paper. `None` for any other board.
fn without_lines(cells: &[Grey], shades: &[bool]) -> Option<Vec<Grey>> {
    let soft: Vec<Grey> = cells.iter().map(|cell| softened(cell, SOFT)).collect();
    if !is_hatched(cells, &soft, shades) {
        return None;
    }
    // The lines may lie in another place in each square, so the empty ones are
    // told by their grain.
    let dark: Vec<usize> = (0..cells.len()).filter(|&index| !shades[index]).collect();
    let grain: Vec<Grey> = dark.iter().map(|&index| grain(&cells[index], &soft[index])).collect();
    let stack: Vec<&[f64]> = grain.iter().map(|cell| cell.data.as_slice()).collect();
    let distances = distances(&stack, &empty_square(&stack));
    let mut order: Vec<usize> = (0..dark.len()).collect();
    order.sort_by(|&a, &b| distances[a].total_cmp(&distances[b]));
    let empty: Vec<usize> = order.into_iter().take(SURELY_EMPTY).map(|place| dark[place]).collect();
    // They are compared a little softened, or a thin outline that lies a pixel
    // beside its template looks more like a filled piece.
    let cleaned = without_hatching(cells, shades, &empty);
    Some(cleaned.iter().map(|cell| softened(cell, 1.0)).collect())
}

/// The set that explains the cells best, what it reads and its mean fit.
/// `backgrounds` says which cells stand on a light ground.
fn best_set<'a>(
    cells: &[Grey],
    backgrounds: &[bool],
    occupied: &[bool],
    sets: &'a [TemplateSet],
) -> Option<(Vec<SquareReading>, &'a TemplateSet, f64)> {
    let normalised: Vec<Vec<f64>> = cells.iter().map(|cell| normalised(&cell.data)).collect();
    let mut best: Option<(Vec<SquareReading>, &TemplateSet, f64)> = None;
    for set in sets.iter().filter(|set| set.is_complete()) {
        let readings: Vec<SquareReading> = (0..cells.len())
            .map(|index| match occupied[index] {
                true => classify_cell(&normalised[index], backgrounds[index], set),
                // The board itself said so, whatever the style.
                false => SquareReading { confidence: 1.0, fit: 1.0, ..SquareReading::default() },
            })
            .collect();
        let score = readings.iter().fold(0.0, |total, reading| total + reading.fit) / 64.0;
        if best.as_ref().is_none_or(|(_, _, highest)| score > *highest) {
            best = Some((readings, set, score));
        }
    }
    best
}

/// Which squares are light. The two groups of the chequer pattern are compared
/// with each other, as one diagram's light squares may be darker than another's
/// dark ones.
fn shade_map(cells: &[Grey]) -> Vec<bool> {
    let shades: Vec<f64> = cells.iter().map(|cell| corner_shade(cell.view())).collect();
    let [a, b] = chequered(&shades);
    let light_group = usize::from(mean(&a) <= mean(&b));
    (0..cells.len()).map(|index| (index / 8 + index % 8) % 2 == light_group).collect()
}

/// The levels between ink and paper, on a board that has enough of both.
fn ink_to_paper(cells: &[Grey]) -> f64 {
    let mut levels: Vec<f64> = cells.iter().flat_map(|cell| cell.data.iter().copied()).collect();
    quantile(&mut levels, 0.95) - quantile(&mut levels, 0.05)
}

/// Which squares hold something, before asking what.
///
/// Correlation cannot settle it: a blank square is flat and correlates with
/// nothing, so noise makes a piece of it. But half the squares are empty and
/// alike, so the pixelwise median of one shade's squares is an empty square of
/// that shade, whatever the style, the hatching or the quality of the scan. A
/// square no further than `traces` from it is empty too.
fn occupancy(cells: &[Grey], shades: &[bool], traces: f64) -> Vec<bool> {
    let mut occupied = vec![false; cells.len()];
    for shade in [true, false] {
        let places: Vec<usize> = (0..cells.len()).filter(|&index| shades[index] == shade).collect();
        if places.is_empty() {
            continue;
        }
        let stack: Vec<&[f64]> = places.iter().map(|&index| cells[index].data.as_slice()).collect();
        let distances = distances(&stack, &empty_square(&stack));
        let threshold = ink_threshold(&distances).max(traces);
        for (place, distance) in places.into_iter().zip(distances) {
            occupied[place] = distance > threshold;
        }
    }
    occupied
}

fn distances(stack: &[&[f64]], background: &[f64]) -> Vec<f64> {
    let distance = |cell: &&[f64]| {
        let squares: Vec<f64> =
            cell.iter().zip(background).map(|(a, b)| (a - b) * (a - b)).collect();
        mean(&squares).sqrt()
    };
    stack.iter().map(distance).collect()
}

fn pixelwise_median(stack: &[&[f64]]) -> Vec<f64> {
    let mut levels = Vec::with_capacity(stack.len());
    (0..stack[0].len())
        .map(|pixel| {
            levels.clear();
            levels.extend(stack.iter().map(|cell| cell[pixel]));
            median(&mut levels)
        })
        .collect()
}

/// The median is taken twice, the second time over the quietest squares only:
/// in the opening position exactly half the squares are occupied, and a plain
/// median sits on the boundary.
fn empty_square(stack: &[&[f64]]) -> Vec<f64> {
    let background = pixelwise_median(stack);
    if stack.len() < 4 {
        return background;
    }
    let distances = distances(stack, &background);
    let mut order: Vec<usize> = (0..stack.len()).collect();
    order.sort_by(|&a, &b| distances[a].total_cmp(&distances[b]));
    order.truncate((stack.len() / 2).max(3));
    pixelwise_median(&order.into_iter().map(|index| stack[index]).collect::<Vec<_>>())
}

/// Where distances from empty divide into empty and occupied.
///
/// Empty squares are the lowest and tightest cluster, so its level and width
/// can be measured. The dispersion carries a noisy scan; the proportion takes
/// over on a picture without noise; and the constant keeps specks on a blank
/// crop, where both vanish, from becoming pieces.
fn ink_threshold(distances: &[f64]) -> f64 {
    let mut quiet = distances.to_vec();
    quiet.sort_by(f64::total_cmp);
    quiet.truncate((distances.len() / 2).max(2));
    let floor = median(&mut quiet);
    let dispersion = median(&mut quiet.iter().map(|x| (x - floor).abs()).collect::<Vec<_>>());
    (floor + INK_DISPERSION * dispersion).max(floor * 1.25).max(floor + 1.0)
}

/// Names the piece on an occupied square, by correlation alone.
///
/// The specification also asks for silhouette overlap and Hu moments. Overlap
/// was measured and makes the reading worse at every weight: it keeps only
/// where the ink fell, which is what blur and compression destroy.
fn classify_cell(cell: &[f64], is_light: bool, set: &TemplateSet) -> SquareReading {
    let mut scores: Vec<(f64, Option<char>)> = CLASSES
        .iter()
        .enumerate()
        .skip(1) // empty was settled by the ink
        .filter_map(|(class, piece)| {
            // Folded from -1..1 to 0..1, to be comparable with a margin.
            Some(((dot(cell, set.cell(class, is_light)?) + 1.0) / 2.0, *piece))
        })
        .collect();
    scores.sort_by(|a, b| b.0.total_cmp(&a.0));
    let [(fit, piece), (second, runner_up), ..] = scores[..] else {
        return SquareReading { is_light, ..SquareReading::default() };
    };
    SquareReading {
        square: String::new(),
        piece,
        is_light,
        confidence: fit.min(0.5 + (fit - second) * 5.0).max(0.0),
        fit,
        runner_up,
    }
}

/// Takes back every square the winning style cannot explain.
///
/// Compression noise on a dark square may carry as much ink as a piece and get
/// the name of whichever it resembles least badly. Only once the style is known
/// is there something to compare it with. This demotes and never promotes.
///
/// A cut is only good to a pixel, and a piece drawn in thin lines loses its fit
/// for less, so such a square is first compared again from a little beside it.
fn drop_unmatched(
    readings: &mut [SquareReading],
    cells: &[Grey],
    backgrounds: &[bool],
    set: &TemplateSet,
) {
    for (index, reading) in readings.iter_mut().enumerate() {
        if reading.piece.is_some() && reading.fit < MINIMUM_FIT {
            let moved = (0..9)
                .map(|place| nudged(&cells[index], place / 3, place % 3))
                .map(|cell| classify_cell(&normalised(&cell.data), backgrounds[index], set))
                .max_by(|a, b| a.fit.total_cmp(&b.fit));
            if let Some(moved) = moved.filter(|moved| moved.fit >= MINIMUM_FIT) {
                *reading = moved;
                continue;
            }
            reading.piece = None;
            reading.runner_up = None;
            // It was ink of some kind, so the reviewer gets to see it.
            reading.confidence = reading.confidence.min(CONFIDENT - 0.01);
        }
    }
}

/// A cell moved a pixel up or left at 0, down or right at 2, and not at 1. The
/// pixels at the edge stand in for those beyond.
fn nudged(cell: &Grey, down: usize, across: usize) -> Grey {
    let from = |place: usize, by: usize| (place + 1).saturating_sub(by).min(CELL - 1);
    let place = |index: usize| from(index / CELL, down) * CELL + from(index % CELL, across);
    Grey::new(CELL, CELL, (0..CELL * CELL).map(|index| cell.data[place(index)]).collect())
}

/// File and rank, from zero, of the square at this place on the screen.
fn square_at(index: usize, bottom: Color) -> (usize, usize) {
    let (row, column) = (index / 8, index % 8);
    if bottom.is_white() { (column, 7 - row) } else { (7 - column, row) }
}

fn square_name(index: usize, bottom: Color) -> String {
    let (file, rank) = square_at(index, bottom);
    format!("{}{}", (b'a' + file as u8) as char, rank + 1)
}

fn to_placement(readings: &[SquareReading], bottom: Color) -> String {
    let mut board = [[None; 8]; 8];
    for (index, reading) in readings.iter().enumerate() {
        let (file, rank) = square_at(index, bottom);
        board[7 - rank][file] = reading.piece;
    }
    let ranks = board.map(|rank| {
        let mut line = String::new();
        for run in rank.chunk_by(|a, b| a.is_none() && b.is_none()) {
            match run[0] {
                Some(piece) => line.push(piece),
                None => line.push_str(&run.len().to_string()),
            }
        }
        line
    });
    ranks.join("/")
}

/// The side that may be to move, White if both. `None` when the position is
/// legal with neither.
///
/// The picture does not say whose turn it is, and a king in check does.
fn legal_turn(placement: &str) -> Option<Color> {
    [(Color::White, "w"), (Color::Black, "b")].into_iter().find_map(|(side, turn)| {
        let fen = fen_from_placement(placement, Fields { turn, ..Fields::default() }).ok()?;
        validate_fen(&fen, None).ok().then_some(side)
    })
}

fn is_legal(placement: &str) -> bool {
    legal_turn(placement).is_some()
}

/// Makes an illegal position legal by revisiting the least confident squares.
///
/// One change among the most doubtful readings, or none: a diagram really can
/// show an illegal position, and "correcting" a confident reading would be
/// worse than reporting it.
fn repair(result: &mut FenDetection) {
    if is_legal(&result.placement) {
        return;
    }
    let mut candidates: Vec<usize> = (0..result.squares.len()).collect();
    let confidence = |index: usize| result.squares[index].confidence;
    candidates.sort_by(|&a, &b| confidence(a).total_cmp(&confidence(b)));
    for index in candidates.into_iter().take(8) {
        let original = result.squares[index].piece;
        for replacement in [result.squares[index].runner_up, None] {
            if replacement == original {
                continue;
            }
            result.squares[index].piece = replacement;
            let placement = to_placement(&result.squares, result.orientation);
            if is_legal(&placement) {
                let name = |piece: Option<char>| piece.map_or("None".into(), String::from);
                let square = &result.squares[index].square;
                result.repaired.push(format!(
                    "{square}: {} → {}",
                    name(original),
                    name(replacement)
                ));
                result.placement = placement;
                return;
            }
        }
        result.squares[index].piece = original;
    }
    result.warnings.push(
        "the position read from this diagram is not legal and could not be repaired; \
         check the squares marked uncertain"
            .into(),
    );
}

#[cfg(test)]
pub mod tests {
    use super::super::templates::load_sets;
    use super::*;

    /// A board put together from the cells of a template set.
    pub fn drawn(placement: &str) -> Grey {
        let sets = load_sets();
        let set = &sets[0];
        let pieces = placement.split('/').flat_map(|rank| rank.chars()).flat_map(|c| {
            let run = c.to_digit(10).map_or(1, |run| run as usize);
            std::iter::repeat_n((!c.is_ascii_digit()).then_some(c), run)
        });
        const CELL: usize = 48;
        let mut data = vec![0.0; 64 * CELL * CELL];
        for (index, piece) in pieces.enumerate() {
            let (row, column) = (index / 8, index % 8);
            let is_light = (row + column) % 2 == 0;
            let class = CLASSES.iter().position(|class| *class == piece).unwrap();
            let cell = set.cell(class, is_light).unwrap();
            let shade = if is_light { 220.0 } else { 145.0 };
            for (pixel, level) in cell.iter().enumerate() {
                let place = (row * CELL + pixel / CELL) * 8 * CELL + column * CELL + pixel % CELL;
                data[place] = (shade + level * 1500.0).clamp(0.0, 255.0);
            }
        }
        Grey::new(8 * CELL, 8 * CELL, data)
    }

    #[test]
    fn a_drawn_board_is_read_back() {
        let placement = "r1bq1rk1/pp2ppbp/3p1np1/8/3NP3/2N1BP2/PPPQ2PP/R3KB1R";
        let hints = Hints { caption: "Black to play", ..Hints::default() };
        let result = detect_fen(drawn(placement).view(), hints, load_sets(), true);
        assert_eq!(result.fen(), format!("{placement} b KQ - 0 1"));
        assert_eq!(result.orientation_source, Source::Pieces);
        assert_eq!(result.squares[0].square, "a8");
        assert!(!result.inferred_fields.contains(&"side_to_move"));
    }

    #[test]
    fn a_piece_a_pixel_out_of_place_is_still_read() {
        let set = &load_sets()[0];
        let class = CLASSES.iter().position(|class| *class == Some('P')).unwrap();
        let cell = set.cell(class, true).unwrap().iter().map(|level| 128.0 + 1000.0 * level);
        let cell = nudged(&Grey::new(CELL, CELL, cell.collect()), 2, 2);
        let mut readings = [classify_cell(&normalised(&cell.data), true, set)];
        assert!(readings[0].fit < MINIMUM_FIT);
        drop_unmatched(&mut readings, &[cell], &[true], set);
        assert_eq!(readings[0].piece, Some('P'));
        assert!(readings[0].fit > 0.9);
    }

    #[test]
    fn a_king_in_check_says_whose_turn_it_is() {
        let placement = "4k3/8/8/8/8/8/4Q3/4K3";
        assert_eq!(legal_turn(placement), Some(Color::Black));
        assert_eq!(legal_turn("4k3/8/8/8/8/8/8/4K3"), Some(Color::White));
        assert_eq!(legal_turn("8/8/8/8/8/8/8/4K3"), None);
        let hints = Hints { orientation: Some(Color::White), ..Hints::default() };
        let result = detect_fen(drawn(placement).view(), hints, load_sets(), true);
        assert_eq!(result.fen(), format!("{placement} b - - 0 1"));
        assert!(result.repaired.is_empty() && result.inferred_fields.contains(&"side_to_move"));
    }

    #[test]
    fn an_illegal_reading_is_reported_and_not_overruled() {
        let placement = "8/8/8/8/8/8/8/K7";
        let hints = Hints { orientation: Some(Color::Black), ..Hints::default() };
        let result = detect_fen(drawn(placement).view(), hints, load_sets(), true);
        assert_eq!(result.placement, "7K/8/8/8/8/8/8/8");
        assert!(result.repaired.is_empty() && result.warnings.len() == 1);
    }
}
