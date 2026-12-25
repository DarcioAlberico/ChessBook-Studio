//! Turning evaluations into things a book can print.
//!
//! Everything here is pure: a game and a table of evaluations go in, and
//! assessments, suggested NAGs, findings and diagram candidates come out.
//!
//! Why win percentage rather than centipawns: "losing more than three pawns is
//! a blunder" misjudges both ends of the scale. Between +9 and +5 nothing
//! happened, and an author writes neither `?` nor `??`; between +0.2 and -0.6
//! lies the game. So a loss is measured on the logistic curve that maps
//! centipawns to the expected result. The centipawn loss is reported beside
//! it, because that is the number an author recognises.

use std::collections::{HashMap, HashSet};

use indexmap::IndexMap;

use super::score::MATE_VALUE;
use crate::board::{Board, STARTING_FEN};
use crate::core::game::{Game, Move};
use crate::core::nag::{self, Style, is_move_assessment, is_position_assessment};
use crate::json::{Get, Map, Value, json, text_of, truthy};
use crate::pystr;

/// The constant in Lichess's curve, as published: agreeing with the tool
/// authors already use is worth more than a better fit to some corpus.
const WIN_CURVE: f64 = 0.00368208;

const MATE: f64 = MATE_VALUE as f64;

/// Position assessments: the NAG for a score below each bound, when White is
/// better and when Black is.
const POSITION_NAGS: [(f64, i64, i64); 4] = [
    (25.0, 10, 10),  // =
    (80.0, 14, 15),  // ⩲ ⩱
    (200.0, 16, 17), // ± ∓
    (MATE, 18, 19),  // +− −+
];

/// What an author's symbol claims about a position, as a band of scores.
fn claimed_band(nag: i64) -> Option<(f64, f64)> {
    Some(match nag {
        10 | 11 => (-60.0, 60.0),
        13 => (-120.0, 120.0),
        14 => (10.0, 150.0),
        15 => (-150.0, -10.0),
        16 => (60.0, 400.0),
        17 => (-400.0, -60.0),
        18 => (250.0, f64::INFINITY),
        19 => (f64::NEG_INFINITY, -250.0),
        _ => return None,
    })
}

/// Expected score for White, 0 to 100, from a centipawn evaluation.
pub fn win_percent(value: f64) -> f64 {
    if value >= MATE - 1000.0 {
        return 100.0;
    }
    if value <= -(MATE - 1000.0) {
        return 0.0;
    }
    50.0 + 50.0 * (2.0 / (1.0 + (-WIN_CURVE * value).exp()) - 1.0)
}

/// Where one judgement stops and the next begins, in win percentage lost by
/// the player who moved except where noted.
///
/// Data rather than constants because an opening survey and a beginners' book
/// do not want the same sensitivity.
#[derive(Clone, Copy, Debug)]
pub struct Thresholds {
    pub inaccuracy: f64,
    pub mistake: f64,
    pub blunder: f64,
    /// A move is praised only when the alternatives are this much worse.
    /// Suggesting `!` is editorial, so the bar is high.
    pub only_move_gap: f64,
    /// Swing worth putting a diagram next to.
    pub diagram_swing: f64,
    /// How far outside the band an author claimed the engine has to be before
    /// it is worth saying so, in centipawns.
    pub assessment_slack: f64,
}

impl Thresholds {
    pub fn from_value(data: &Value) -> Thresholds {
        Thresholds {
            inaccuracy: data.number("inaccuracy", 5.0),
            mistake: data.number("mistake", 10.0),
            blunder: data.number("blunder", 20.0),
            only_move_gap: data.number("only_move_gap", 15.0),
            diagram_swing: data.number("diagram_swing", 12.0),
            assessment_slack: data.number("assessment_slack", 120.0),
        }
    }
}

// -- Planning: which positions have to be looked at --------------------------

/// One move to judge, and the two positions the judgement needs.
#[derive(Clone, Debug)]
pub struct PlannedMove {
    pub path: Vec<i64>,
    pub ply: i64,
    pub san: String,
    pub uci: String,
    pub fen_before: String,
    pub fen_after: String,
    /// `w` or `b`: who played it.
    pub side: String,
    /// 0 is the main line, 1 a variation, 2 a sub-variation.
    pub depth: i64,
    pub nags: Vec<i64>,
    pub comment: String,
}

impl PlannedMove {
    fn to_value(&self) -> Value {
        json!({
            "path": self.path,
            "ply": self.ply,
            "san": self.san,
            "uci": self.uci,
            "fen_before": self.fen_before,
            "fen_after": self.fen_after,
            "side": self.side,
            "depth": self.depth,
            "nags": self.nags,
            "comment": self.comment,
        })
    }

    fn from_value(data: &Value) -> PlannedMove {
        PlannedMove {
            path: data.integers("path"),
            ply: data.integer("ply", 0),
            san: data.text("san"),
            uci: data.text("uci"),
            fen_before: data.text("fen_before"),
            fen_after: data.text("fen_after"),
            side: data.some_text("side").unwrap_or_else(|| "w".into()),
            depth: data.integer("depth", 0),
            nags: data.integers("nags"),
            comment: data.text("comment"),
        }
    }

    /// 1 for White and -1 for Black: turns White's scores into the mover's.
    fn sign(&self) -> f64 {
        if self.side == "w" { 1.0 } else { -1.0 }
    }
}

/// The work an analysis run has to do.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    pub moves: Vec<PlannedMove>,
    /// Every distinct position, in the order they are first needed. Two
    /// consecutive moves share one, so a forty-move game is eighty-one
    /// searches and not a hundred and sixty.
    pub positions: Vec<String>,
}

impl Plan {
    pub fn to_value(&self) -> Value {
        json!({
            "moves": self.moves.iter().map(PlannedMove::to_value).collect::<Vec<_>>(),
            "positions": self.positions,
        })
    }

    pub fn from_value(data: &Value) -> Plan {
        Plan {
            moves: data.list("moves").iter().map(PlannedMove::from_value).collect(),
            positions: data.texts("positions"),
        }
    }
}

/// How much of a game to look at.
#[derive(Clone, Copy, Debug)]
pub struct Scope {
    pub include_variations: bool,
    /// How deep into sub-variations to go. A survey with six levels of analysis
    /// would otherwise turn a forty-move game into a thousand searches.
    pub max_depth: i64,
    /// 0 is no limit.
    pub max_moves: i64,
}

impl Scope {
    pub fn from_value(data: &Value) -> Scope {
        Scope {
            include_variations: data.get("include_variations").is_none_or(truthy),
            max_depth: data.integer("max_depth", 2),
            max_moves: data.integer("max_moves", 0),
        }
    }
}

/// Lists the moves to judge and the positions that judging them needs.
pub fn plan_game(game: &Game, scope: Scope) -> Plan {
    let mut planner = Planner { scope, plan: Plan::default(), seen: HashSet::new() };
    let start = game.start_fen.as_deref().filter(|fen| !fen.is_empty()).unwrap_or(STARTING_FEN);
    planner.walk(&game.moves, &mut Vec::new(), start, 0);

    let mut plan = planner.plan;
    let limit = usize::try_from(scope.max_moves).unwrap_or(0);
    if limit > 0 && plan.moves.len() > limit {
        plan.moves.truncate(limit);
        let wanted: HashSet<&String> =
            plan.moves.iter().flat_map(|mv| [&mv.fen_before, &mv.fen_after]).collect();
        plan.positions.retain(|fen| wanted.contains(fen));
    }
    plan
}

struct Planner {
    scope: Scope,
    plan: Plan,
    seen: HashSet<String>,
}

impl Planner {
    fn position(&mut self, fen: &str) {
        if self.seen.insert(fen.into()) {
            self.plan.positions.push(fen.into());
        }
    }

    fn walk(&mut self, line: &[Move], path: &mut Vec<i64>, start: &str, depth: i64) {
        let mut current = start;
        for (index, mv) in line.iter().enumerate() {
            let before = std::mem::replace(&mut current, &mv.fen_after);
            // A game assembled by hand may not carry positions. Nothing can be
            // judged without them.
            if before.is_empty() || mv.fen_after.is_empty() {
                continue;
            }
            path.push(index as i64);
            if self.scope.include_variations && depth < self.scope.max_depth {
                for (index, variation) in mv.variations.iter().enumerate() {
                    path.push(index as i64);
                    self.walk(variation, path, before, depth + 1);
                    path.pop();
                }
            }
            self.position(before);
            self.position(&mv.fen_after);
            let comment =
                if mv.comment_after.is_empty() { &mv.comment_before } else { &mv.comment_after };
            self.plan.moves.push(PlannedMove {
                path: path.clone(),
                ply: mv.ply,
                san: mv.san.clone(),
                uci: mv.uci.clone(),
                fen_before: before.into(),
                fen_after: mv.fen_after.clone(),
                side: if mv.is_white() { "w" } else { "b" }.into(),
                depth,
                nags: mv.nags.clone(),
                comment: comment.clone(),
            });
            path.pop();
        }
    }
}

// -- Assessing: what the evaluations say about each move ---------------------

/// Evaluations by FEN, each as `Session::analyse` replies.
pub type Evaluations = Map<String, Value>;

fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::Bool(flag) => Some(f64::from(u8::from(*flag))),
        Value::String(text) => pystr::strip(text).parse().ok(),
        _ => None,
    }
}

/// What a position was evaluated at, unless its analysis failed.
fn value_at(evaluations: &Evaluations, fen: &str) -> Option<f64> {
    let evaluation = evaluations.field(fen);
    if !truthy(evaluation) || !evaluation.get("ok").is_none_or(truthy) {
        return None;
    }
    number(evaluation.field("score").field("value"))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Category {
    Best,
    Good,
    Inaccuracy,
    Mistake,
    Blunder,
}

impl Category {
    const ALL: [Category; 5] = [
        Category::Best,
        Category::Good,
        Category::Inaccuracy,
        Category::Mistake,
        Category::Blunder,
    ];

    fn name(self) -> &'static str {
        match self {
            Category::Best => "best",
            Category::Good => "good",
            Category::Inaccuracy => "inaccuracy",
            Category::Mistake => "mistake",
            Category::Blunder => "blunder",
        }
    }
}

/// What the engine thinks of one move that was played. Everything in it is a
/// suggestion for a reviewer; nothing is applied to the game.
#[derive(Clone, Debug)]
pub struct Assessment {
    path: Vec<i64>,
    ply: i64,
    san: String,
    side: String,
    depth: i64,
    fen_before: String,
    fen_after: String,
    score_before: Value,
    score_after: Value,
    /// Win percentage the mover gave away. Never negative: an engine that likes
    /// the move more after searching the reply has not found an error.
    loss: f64,
    loss_cp: i64,
    category: Category,
    best_san: String,
    best_uci: String,
    best_line: Vec<Value>,
    played_best: bool,
    only_move: bool,
    missed_mate: bool,
    move_nag: Option<i64>,
    /// What the engine says the position is now. Only offered when it is news:
    /// an opening survey that stands at ⩲ for forty moves has one thing to say.
    position_nag: i64,
    band_changed: bool,
    /// The move's complete NAGs if the reviewer accepts, or nothing.
    nags: Vec<i64>,
}

/// How numbers are written: `two_places` in a reply, as they are in the model.
pub type Rounding = fn(f64) -> f64;

/// `round(number, 2)`.
pub fn two_places(number: f64) -> f64 {
    format!("{number:.2}").parse().unwrap_or(number)
}

impl Assessment {
    pub fn to_value(&self, round: Rounding) -> Value {
        json!({
            "path": self.path,
            "ply": self.ply,
            "san": self.san,
            "side": self.side,
            "depth": self.depth,
            "fen_before": self.fen_before,
            "fen_after": self.fen_after,
            "score_before": self.score_before,
            "score_after": self.score_after,
            "loss": round(self.loss),
            "loss_cp": self.loss_cp,
            "category": self.category.name(),
            "best_san": self.best_san,
            "best_uci": self.best_uci,
            "best_line": self.best_line,
            "played_best": self.played_best,
            "only_move": self.only_move,
            "missed_mate": self.missed_mate,
            "suggested_move_nag": self.move_nag,
            "suggested_position_nag": self.position_nag,
            "band_changed": self.band_changed,
            "suggested_nags": self.nags,
        })
    }
}

/// Judges every planned move for which both positions were evaluated.
pub fn assess(plan: &Plan, evaluations: &Evaluations, limits: Thresholds) -> Vec<Assessment> {
    let judge = |planned: &PlannedMove| {
        let before = value_at(evaluations, &planned.fen_before)?;
        let after = value_at(evaluations, &planned.fen_after)?;
        Some(assess_move(planned, evaluations, (before, after), limits))
    };
    plan.moves.iter().filter_map(judge).collect()
}

fn assess_move(
    planned: &PlannedMove,
    evaluations: &Evaluations,
    (value_before, value_after): (f64, f64),
    limits: Thresholds,
) -> Assessment {
    let before = evaluations.field(&planned.fen_before);
    let score_before = Value::Object(before.entries("score"));
    let score_after = Value::Object(evaluations.field(&planned.fen_after).entries("score"));
    let lines = before.list("lines");

    let sign = planned.sign();
    let loss = gain((win_percent(value_before) - win_percent(value_after)) * sign);
    let loss_cp = gain(((value_before - value_after) * sign).min(2.0 * MATE));

    let known = |key: &str| Some(before.field(key)).filter(|value| truthy(value)).map(text_of);
    let best_uci = known("best_uci").unwrap_or_default();
    let played_best = !planned.uci.is_empty() && planned.uci == best_uci;
    let only_move = is_only_move(lines, sign, limits);

    let (category, move_nag) = match loss {
        _ if loss >= limits.blunder => (Category::Blunder, Some(4)), // ??
        _ if loss >= limits.mistake => (Category::Mistake, Some(2)), // ?
        _ if loss >= limits.inaccuracy => (Category::Inaccuracy, Some(6)), // ?!
        _ if played_best => (Category::Best, only_move.then_some(1)), // !
        _ => (Category::Good, None),
    };
    let position_nag = position_nag(value_after);
    let band_changed = self::position_nag(value_before) != position_nag;
    let offered = (band_changed || move_nag.is_some()).then_some(position_nag);

    Assessment {
        path: planned.path.clone(),
        ply: planned.ply,
        san: planned.san.clone(),
        side: planned.side.clone(),
        depth: planned.depth,
        fen_before: planned.fen_before.clone(),
        fen_after: planned.fen_after.clone(),
        missed_mate: missed_mate(&score_before, &score_after, sign),
        score_before,
        score_after,
        loss,
        loss_cp: loss_cp.round_ties_even() as i64,
        category,
        best_san: known("best_san").unwrap_or_default(),
        best_uci,
        best_line: lines
            .first()
            .map(|line| line.list("pv_san").iter().take(8).cloned().collect())
            .unwrap_or_default(),
        played_best,
        only_move,
        move_nag,
        position_nag,
        band_changed,
        nags: merge_nags(&planned.nags, move_nag, offered),
    }
}

/// The number if it is a gain, or a zero without a sign.
fn gain(number: f64) -> f64 {
    if number > 0.0 { number } else { 0.0 }
}

fn position_nag(value: f64) -> i64 {
    let (white, black) = POSITION_NAGS
        .iter()
        .find(|(bound, _, _)| value.abs() < *bound)
        .map_or((18, 19), |(_, white, black)| (*white, *black));
    if value >= 0.0 { white } else { black }
}

/// A mate the mover had and did not keep or deliver.
///
/// Win percentage cannot see this: mate in three and +9 are both 100%, and an
/// author annotating a game says so anyway.
fn missed_mate(before: &Value, after: &Value, sign: f64) -> bool {
    let has_mate =
        |score: &Value| number(score.field("mate")).is_some_and(|mate| mate * sign > 0.0);
    // Checkmate on the board is "mate in 0", which has no sign; the value does.
    let delivered = number(after.field("value")) == Some(sign * MATE);
    has_mate(before) && !delivered && !has_mate(after)
}

/// The author's NAGs with this run's assessments substituted in; nothing when
/// the run has nothing to offer.
///
/// A symbol is replaced only by one of the same kind, and everything else the
/// author wrote -- `N` for a novelty, `∆` for an idea -- survives. Sorted, so a
/// book rebuilt twice does not differ.
fn merge_nags(existing: &[i64], move_nag: Option<i64>, position_nag: Option<i64>) -> Vec<i64> {
    if move_nag.is_none() && position_nag.is_none() {
        return Vec::new();
    }
    let replaced = |code: i64| {
        (move_nag.is_some() && is_move_assessment(code))
            || (position_nag.is_some() && is_position_assessment(code))
    };
    let kept = existing.iter().copied().filter(|&code| !replaced(code));
    let mut merged: Vec<i64> = kept.chain(move_nag).chain(position_nag).collect();
    merged.sort_unstable();
    merged.dedup();
    merged
}

/// True when every alternative the engine saw is much worse.
fn is_only_move(lines: &[Value], sign: f64, limits: Thresholds) -> bool {
    let value =
        |at: usize| lines.get(at).and_then(|line| number(line.field("score").field("value")));
    match (value(0), value(1)) {
        (Some(best), Some(second)) => {
            (win_percent(best) - win_percent(second)) * sign >= limits.only_move_gap
        }
        _ => false,
    }
}

// -- Reviewing: what is worth telling the author -----------------------------

/// One thing the engine noticed that a reader would notice too.
#[derive(Clone, Debug)]
pub struct Finding {
    code: &'static str,
    severity: &'static str,
    message: String,
    path: Vec<i64>,
    ply: i64,
    fen: String,
}

impl Finding {
    pub fn to_value(&self) -> Value {
        json!({
            "code": self.code,
            "severity": self.severity,
            "message": self.message,
            "path": self.path,
            "ply": self.ply,
            "fen": self.fen,
        })
    }
}

/// A position the run thinks is worth printing.
#[derive(Clone, Debug)]
struct DiagramCandidate {
    path: Vec<i64>,
    ply: i64,
    fen: String,
    swing: f64,
    reason: String,
    /// Swing alone is the wrong order: an only move has almost none, so every
    /// forced recapture would rank by chance against the move the game turned
    /// on.
    priority: i64,
}

/// Everything one analysis run produced.
#[derive(Clone, Debug)]
pub struct GameReview {
    assessments: Vec<Assessment>,
    findings: Vec<Finding>,
    diagrams: Vec<DiagramCandidate>,
    summary: Value,
}

impl GameReview {
    pub fn to_value(&self, round: Rounding) -> Value {
        let diagram = |diagram: &DiagramCandidate| {
            json!({
                "path": diagram.path,
                "ply": diagram.ply,
                "fen": diagram.fen,
                "swing": round(diagram.swing),
                "reason": diagram.reason,
                "priority": diagram.priority,
            })
        };
        json!({
            "assessments": self.assessments.iter().map(|a| a.to_value(round)).collect::<Vec<_>>(),
            "findings": self.findings.iter().map(Finding::to_value).collect::<Vec<_>>(),
            "diagrams": self.diagrams.iter().map(diagram).collect::<Vec<_>>(),
            "summary": self.summary,
        })
    }
}

/// Assesses every move, then says what is worth acting on.
pub fn review(
    game: &Game,
    plan: &Plan,
    evaluations: &Evaluations,
    limits: Thresholds,
    max_diagrams: i64,
) -> GameReview {
    let assessments = assess(plan, evaluations, limits);
    let mut findings = announced_mates(game);
    findings.extend(assessment_conflicts(plan, evaluations, limits));
    findings.extend(missed_mates(&assessments, plan));
    findings.extend(unsound_variations(plan, evaluations, limits));
    GameReview {
        findings,
        diagrams: diagram_candidates(plan, &assessments, limits, max_diagrams),
        summary: summarise(&assessments),
        assessments,
    }
}

fn missed_mates(assessments: &[Assessment], plan: &Plan) -> Vec<Finding> {
    let fens: HashMap<&[i64], &str> =
        plan.moves.iter().map(|mv| (mv.path.as_slice(), mv.fen_before.as_str())).collect();
    let missed = assessments.iter().filter(|assessment| assessment.missed_mate);
    missed
        .map(|assessment| {
            let best = Some(assessment.best_san.as_str()).filter(|san| !san.is_empty());
            Finding {
                code: "missed_mate",
                severity: "info",
                message: format!(
                    "{}: mate was available ({}).",
                    assessment.san,
                    best.unwrap_or("see engine line")
                ),
                path: assessment.path.clone(),
                ply: assessment.ply,
                fen: fens.get(assessment.path.as_slice()).copied().unwrap_or_default().into(),
            }
        })
        .collect()
}

/// Where the author's symbol and the engine's number cannot both be right.
///
/// Only claims the author made are checked: a disagreement for every move
/// without a symbol would bury the handful that matter.
fn assessment_conflicts(
    plan: &Plan,
    evaluations: &Evaluations,
    limits: Thresholds,
) -> Vec<Finding> {
    let mut findings = Vec::new();
    for planned in &plan.moves {
        let Some(value) = value_at(evaluations, &planned.fen_after) else { continue };
        for &claim in &planned.nags {
            let Some((low, high)) = claimed_band(claim) else { continue };
            if low - limits.assessment_slack <= value && value <= high + limits.assessment_slack {
                continue;
            }
            let text = evaluations.field(&planned.fen_after).field("score").field("text");
            let engine = if truthy(text) { text_of(text) } else { "?".into() };
            findings.push(Finding {
                code: "assessment_disagrees",
                severity: "warning",
                message: format!(
                    "After {} the book gives {} and the engine gives {engine}.",
                    planned.san,
                    nag::symbol(claim, Style::Unicode)
                ),
                path: planned.path.clone(),
                ply: planned.ply,
                fen: planned.fen_after.clone(),
            });
        }
    }
    findings
}

/// Variations that end worse than where they started, for their own side.
///
/// A variation exists to show something. When the side that chose it is much
/// worse at the end than at the branch and no symbol says so, the line is
/// refuted or a move in it is mistyped, and both are worth a look.
fn unsound_variations(plan: &Plan, evaluations: &Evaluations, limits: Thresholds) -> Vec<Finding> {
    let mut lines: IndexMap<&[i64], Vec<&PlannedMove>> = IndexMap::new();
    for planned in plan.moves.iter().filter(|planned| planned.depth != 0) {
        let line = planned.path.split_last().map_or(&[][..], |(_, line)| line);
        lines.entry(line).or_default().push(planned);
    }
    let refuted = |mut moves: Vec<&PlannedMove>| {
        moves.sort_by_key(|planned| planned.path.last().copied());
        let (first, last) = (*moves.first()?, *moves.last()?);
        let start = value_at(evaluations, &first.fen_before)?;
        let end = value_at(evaluations, &last.fen_after)?;
        // The side that chose the line is the one to move at the branch point.
        let drop = (win_percent(start) - win_percent(end)) * first.sign();
        let assessed = moves.iter().flat_map(|mv| &mv.nags).any(|&nag| claimed_band(nag).is_some());
        if drop < limits.blunder || assessed {
            return None;
        }
        Some(Finding {
            code: "variation_refuted",
            severity: "warning",
            message: format!(
                "The line from {} ends {drop:.0} points worse for {} than the position it \
                 branches from, and carries no assessment saying so.",
                first.san,
                if first.side == "w" { "White" } else { "Black" },
            ),
            path: last.path.clone(),
            ply: last.ply,
            fen: last.fen_after.clone(),
        })
    };
    lines.into_values().filter_map(refuted).collect()
}

/// Moves written with `#` that do not mate, and prose that says they do.
///
/// Needs no engine. An author reads the answer together with the engine's,
/// because it is the same question: is the claim true.
pub fn announced_mates(game: &Game) -> Vec<Finding> {
    let mut findings = Vec::new();
    check_mates(&game.moves, &mut Vec::new(), &mut findings);
    findings
}

fn check_mates(line: &[Move], path: &mut Vec<i64>, findings: &mut Vec<Finding>) {
    for (index, mv) in line.iter().enumerate() {
        path.push(index as i64);
        for (index, variation) in mv.variations.iter().enumerate() {
            path.push(index as i64);
            check_mates(variation, path, findings);
            path.pop();
        }
        if !mv.fen_after.is_empty()
            && let Ok(board) = Board::from_fen(&mv.fen_after)
        {
            let mut report = |code, severity, message| {
                let (path, fen) = (path.clone(), mv.fen_after.clone());
                findings.push(Finding { code, severity, message, path, ply: mv.ply, fen });
            };
            let (san, is_mate) = (&mv.san, board.is_checkmate());
            match (san.ends_with('#'), is_mate) {
                (true, false) => {
                    report(
                        "not_mate",
                        "error",
                        format!("{san} is written as mate and is not mate."),
                    );
                }
                (false, true) => {
                    let message = format!("{san} is mate and is not written with '#'.");
                    report("unmarked_mate", "info", message);
                }
                _ => {}
            }
            // The classic "and mates in three" on a line that stops before it.
            if index == line.len() - 1 && announces_mate(&mv.comment_after) && !board.is_game_over()
            {
                let message =
                    format!("The note after {san} announces mate and the line stops before one.");
                report("mate_claimed_in_comment", "warning", message);
            }
        }
        path.pop();
    }
}

/// Whether a comment has the word for mate, in the languages books are in.
fn announces_mate(comment: &str) -> bool {
    comment.split(|c| c != '_' && !pystr::is_alnum(c)).any(|word| {
        matches!(word.to_lowercase().as_str(), "mate" | "mates" | "mat" | "matt" | "checkmate")
    })
}

/// Positions where the game turned, ranked. Main line only: a diagram in the
/// middle of a sub-variation looks like it was generated.
fn diagram_candidates(
    plan: &Plan,
    assessments: &[Assessment],
    limits: Thresholds,
    maximum: i64,
) -> Vec<DiagramCandidate> {
    let by_path: HashMap<&[i64], &Assessment> =
        assessments.iter().map(|assessment| (assessment.path.as_slice(), assessment)).collect();
    let mut candidates = Vec::new();
    for planned in plan.moves.iter().filter(|planned| planned.depth == 0) {
        let Some(assessment) = by_path.get(planned.path.as_slice()) else { continue };
        let san = &planned.san;
        let is_error = matches!(assessment.category, Category::Blunder | Category::Mistake);
        // A missed mate counts whatever the swing says, which cannot tell mate
        // in three from a winning ending. The reader can.
        let (priority, reason) = if assessment.missed_mate {
            (0, format!("mate was missed at {san}"))
        } else if is_error && assessment.loss >= limits.diagram_swing {
            (1, format!("the game turned on {san}"))
        } else if assessment.only_move && assessment.played_best {
            (2, format!("{san} was the only move"))
        } else {
            continue;
        };
        candidates.push(DiagramCandidate {
            path: planned.path.clone(),
            ply: planned.ply,
            // The position before the move: a book's diagram asks the reader to
            // find what the player missed.
            fen: planned.fen_before.clone(),
            swing: assessment.loss,
            reason,
            priority,
        });
    }
    candidates.sort_by(|a, b| {
        (a.priority.cmp(&b.priority)).then(b.swing.total_cmp(&a.swing)).then(a.ply.cmp(&b.ply))
    });
    // `[:maximum]`, where a negative number counts from the end.
    let size = usize::try_from(maximum.unsigned_abs()).unwrap_or(usize::MAX);
    candidates.truncate(if maximum < 0 { candidates.len().saturating_sub(size) } else { size });
    candidates
}

fn summarise(assessments: &[Assessment]) -> Value {
    let mut summary = json!({"moves": assessments.len()});
    for (side, name) in [("w", "white"), ("b", "black")] {
        let theirs: Vec<_> =
            assessments.iter().filter(|a| a.side == side && a.depth == 0).collect();
        let mut counts = json!({});
        for category in Category::ALL {
            let count = theirs.iter().filter(|a| a.category == category).count();
            counts[category.name()] = count.into();
        }
        counts["moves"] = theirs.len().into();
        let total = sum(theirs.iter().map(|a| a.loss));
        let average = if theirs.is_empty() { 0.0 } else { two_places(total / theirs.len() as f64) };
        counts["average_loss"] = average.into();
        summary[name] = counts;
    }
    summary
}

/// `sum()` as Python 3.12 and later add floats, carrying the rounding error.
fn sum(numbers: impl Iterator<Item = f64>) -> f64 {
    let (total, error) = numbers.fold((0.0_f64, 0.0), |(total, error), number| {
        let next = total + number;
        let lost = if total.abs() >= number.abs() {
            (total - next) + number
        } else {
            (number - next) + total
        };
        (next, error + lost)
    });
    if error.is_finite() { total + error } else { total }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_curve_is_level_in_the_middle_and_flat_at_the_ends() {
        assert_eq!(win_percent(0.0), 50.0);
        assert_eq!(win_percent(9000.0), 100.0);
        assert_eq!(win_percent(-9000.0), 0.0);
        assert!(
            win_percent(0.0) - win_percent(-300.0)
                > 3.0 * (win_percent(900.0) - win_percent(600.0))
        );
    }

    #[test]
    fn an_authors_symbol_gives_way_only_to_one_of_its_kind() {
        assert_eq!(merge_nags(&[5], None, Some(14)), [5, 14]);
        assert_eq!(merge_nags(&[146, 16, 5], Some(4), Some(19)), [4, 19, 146]);
        assert!(merge_nags(&[5, 146], None, None).is_empty());
    }

    #[test]
    fn mate_is_announced_by_a_whole_word() {
        assert!(announces_mate("e Xeque-mate!"));
        assert!(announces_mate("(Matt)"));
        assert!(!announces_mate("material"));
        assert!(!announces_mate("mate_1"));
    }

    #[test]
    fn a_blunder_is_found_and_printed() {
        let mut game = Game::default();
        let mut board = Board::default();
        board.push_san("e4").unwrap();
        let mv = Move { san: "e4".into(), fen_after: board.fen(), ply: 1, ..Move::default() };
        game.moves.push(mv);
        let scope = Scope { include_variations: true, max_depth: 2, max_moves: 0 };
        let plan = plan_game(&game, scope);
        assert_eq!(plan.positions.len(), 2);

        let score = |value: i64| json!({"ok": true, "score": {"value": value}});
        let evaluations = Map::from_iter([
            (plan.positions[0].clone(), score(20)),
            (plan.positions[1].clone(), score(-600)),
        ]);
        let limits = Thresholds::from_value(&Value::Null);
        let review = review(&game, &plan, &evaluations, limits, 8).to_value(two_places);
        assert_eq!(review["assessments"][0]["category"], "blunder");
        assert_eq!(review["assessments"][0]["suggested_nags"], json!([4, 19]));
        assert_eq!(review["diagrams"][0]["reason"], "the game turned on e4");
        assert_eq!(review["summary"]["white"]["blunder"], 1);
    }
}
