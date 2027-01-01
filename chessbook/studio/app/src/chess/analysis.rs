//! What the engine thinks of a whole game: offered, for the user to tick what
//! goes in the book.

use eframe::egui::{ComboBox, Context, ProgressBar, Ui};
use sigil_chess::core::desk::annotate;
use sigil_chess::core::game::Game;
use sigil_chess::json::{Get, Map, Value, json};
use sigil_chess::render::svg::RenderResult;
use studio_book::{Book, Kind};

use super::board::{BoardView, Mode};
use super::core::{Job, News, ask, deep};
use super::engine::{Settings, explain};
use super::game::Source;
use super::read::draw;
use crate::dialogs::{Dialog, Opened};
use crate::lang::Words;
use crate::table::{self, Column};
use crate::{Question, Studio};

const MOVES: [Column; 6] = [
    ("Move played", 1.6),
    ("Judgement", 2.0),
    ("Lost", 0.9),
    ("Engine's move", 1.5),
    ("Score", 1.0),
    ("Suggested", 1.2),
];
const FINDINGS: [Column; 3] = [("Severity", 1.2), ("Move played", 0.8), ("What", 6.0)];
const DIAGRAMS: [Column; 3] = [("Move played", 0.8), ("Swing", 1.0), ("Why", 6.0)];

/// A line of one of the lists.
struct Row {
    texts: Vec<String>,
    /// The position it is about.
    fen: String,
    /// Whether it is ticked, for the ones there is something to do about.
    tick: Option<bool>,
    /// The move, and the symbols it would have.
    path: Vec<i64>,
    nags: Vec<i64>,
}

impl Row {
    fn new(texts: Vec<String>, fen: String) -> Row {
        Row { texts, fen, tick: None, path: Vec::new(), nags: Vec::new() }
    }
}

enum Told {
    Planned(Result<Value, String>),
    Looked { fen: String, analysis: Value },
    Failed(String),
    Reviewed(Result<Value, String>),
}

pub struct Analysis {
    game: Value,
    settings: Settings,
    /// Why nothing is to be written in the file, in English.
    hold: Option<&'static str>,
    plan: Option<Value>,
    evaluations: Map<String, Value>,
    job: Option<Job<Told>>,
    is_running: bool,
    wants: Option<Want>,
    said: String,
    lists: [Vec<Row>; 3],
    list: usize,
    chosen: Option<usize>,
    board: BoardView,
    /// The chapters diagrams can go to, and the one they do.
    chapters: Vec<String>,
    chapter: Option<String>,
}

#[derive(Clone, Copy, PartialEq)]
enum Want {
    Plan,
    Run,
    Review,
}

impl Analysis {
    fn new(source: &Source, settings: Settings, book: &Book) -> Analysis {
        let chapters = book.package().spine.iter();
        let chapters = chapters.filter(|path| book.kind(path) == Kind::Chapter);
        Analysis {
            game: source.game.to_value(),
            settings,
            hold: source.hold,
            plan: None,
            evaluations: Map::new(),
            job: None,
            is_running: false,
            wants: Some(Want::Plan),
            said: String::new(),
            lists: Default::default(),
            list: 0,
            chosen: None,
            board: BoardView::new(Mode::View),
            chapters: chapters.cloned().collect(),
            chapter: None,
        }
    }

    fn positions(&self) -> Vec<String> {
        self.plan.as_ref().map(|plan| plan.texts("positions")).unwrap_or_default()
    }

    fn start(&mut self, ctx: &Context, want: Want) {
        let game = self.game.clone();
        self.job = Some(match want {
            Want::Plan => {
                let request =
                    json!({"game": game, "include_variations": self.settings.has_variations});
                Job::start(ctx, move |teller| {
                    let plan = ask("engine_plan", &request).map(|it| it.field("plan").clone());
                    teller.tell(Told::Planned(plan));
                })
            }
            Want::Run => {
                self.evaluations.clear();
                self.lists = Default::default();
                (self.is_running, self.chosen) = (true, None);
                let (positions, settings) = (self.positions(), self.settings.clone());
                Job::start(ctx, move |teller| {
                    for fen in positions {
                        if teller.is_stopped() {
                            break;
                        }
                        // The second line is what says that a move was the only
                        // one.
                        match settings.analyse(&fen, settings.game_ms, settings.lines.max(2)) {
                            Ok(analysis) => teller.tell(Told::Looked { fen, analysis }),
                            // It would say the same of every other position.
                            Err(problem) => return teller.tell(Told::Failed(problem)),
                        }
                    }
                })
            }
            Want::Review => {
                let request =
                    json!({"game": game, "plan": self.plan, "evaluations": self.evaluations});
                Job::start(ctx, move |teller| {
                    teller.tell(Told::Reviewed(ask("engine_review", &request)));
                })
            }
        });
    }

    fn take(&mut self, words: &Words, reply: &Value) {
        let review = reply.field("review");
        let number = |entry: &Value| ((entry.integer("ply", 0) + 1) / 2).to_string();
        let moves = reply.list("rows").iter().map(|entry| {
            let judgement = match entry.text("category").as_str() {
                known @ ("blunder" | "mistake" | "inaccuracy" | "best") => words.get(known).into(),
                _ => String::new(),
            };
            let judgement = if entry.flag("missed_mate") {
                words.with("%1 (mate missed)", &judgement).trim().to_string()
            } else {
                judgement
            };
            let loss = entry.field("loss").as_f64().map(|loss| format!("{loss:.1}%"));
            let nags = entry.integers("nags");
            let symbols: Vec<String> = nags.iter().map(|nag| symbol(*nag)).collect();
            let texts = vec![
                entry.text("label"),
                judgement,
                loss.unwrap_or_default(),
                entry.text("best_san"),
                entry.text("score"),
                symbols.join(" "),
            ];
            // None is ticked beforehand: this is what the engine thinks, and
            // the book is the author's.
            let tick = (!nags.is_empty() && self.hold.is_none()).then_some(false);
            Row { tick, path: entry.integers("path"), nags, ..Row::new(texts, entry.text("fen")) }
        });
        let findings = review.list("findings").iter().map(|entry| {
            let severity = if entry.text("severity") == "info" { "Info" } else { "Warning" };
            let texts =
                vec![words.get(severity).into(), number(entry), words.told(&entry.text("message"))];
            Row::new(texts, entry.text("fen"))
        });
        let diagrams = review.list("diagrams").iter().map(|entry| {
            let swing = format!("{:.1}%", entry.number("swing", 0.0));
            let texts = vec![number(entry), swing, words.told(&entry.text("reason"))];
            Row { tick: Some(false), ..Row::new(texts, entry.text("fen")) }
        });
        self.lists = [moves.collect(), findings.collect(), diagrams.collect()];
        self.chosen = None;

        let describe = |side: &Value| {
            let said = "%1 blunders, %2 mistakes, %3 inaccuracies (average %4% lost)";
            let count = |key: &str| side.integer(key, 0).to_string();
            words
                .with(said, &count("blunder"))
                .replace("%2", &count("mistake"))
                .replace("%3", &count("inaccuracy"))
                .replace("%4", &format!("{:.1}", side.number("average_loss", 0.0)))
        };
        let summary = review.field("summary");
        let mut lines = vec![
            words.with("White: %1", &describe(summary.field("white"))),
            words.with("Black: %1", &describe(summary.field("black"))),
        ];
        let (done, count) = (self.evaluations.len(), self.positions().len());
        if done < count {
            let said = "Analysed %1 of %2 positions; the rest were not looked at.";
            lines.push(words.with(said, &done.to_string()).replace("%2", &count.to_string()));
        }
        if !self.said.is_empty() {
            lines.insert(0, std::mem::take(&mut self.said));
        }
        self.said = lines.join("\n");
    }

    fn list(&mut self, ui: &mut Ui, words: &Words) {
        let columns: &[Column] = [&MOVES[..], &FINDINGS, &DIAGRAMS][self.list];
        table::head(ui, words, columns);
        let height = (ui.ctx().content_rect().height() - 420.0).max(120.0);
        let (rows, chosen) = (&mut self.lists[self.list], &mut self.chosen);
        let mut shown = None;
        table::rows(ui, "analysis", height, rows.len(), |ui, index| {
            let row = &mut rows[index];
            let texts: Vec<&str> = row.texts.iter().map(String::as_str).collect();
            let is_chosen = *chosen == Some(index);
            let response = table::row(ui, columns, &texts, is_chosen, row.tick.as_mut());
            if response.clicked() {
                *chosen = Some(index);
                shown = Some(row.fen.clone());
            }
        });
        if let Some(fen) = shown {
            self.board.load(&fen);
        }
        // The list has room for one line of it.
        if self.list > 0
            && let Some(row) = self.chosen.and_then(|index| self.lists[self.list].get(index))
        {
            ui.label(&row.texts[2]);
        }
    }

    fn where_to(&mut self, ui: &mut Ui, words: &Words) {
        ui.horizontal(|ui| {
            let label = ui.label(words.get("Add the diagrams at the end of which file?"));
            let present = self.chapter.as_deref().map_or("", studio_book::path::name);
            let combo = ComboBox::from_id_salt("chapter").width(260.0).selected_text(present);
            let combo = combo.show_ui(ui, |ui| {
                for chapter in &self.chapters {
                    let is_it = self.chapter.as_ref() == Some(chapter);
                    if ui.selectable_label(is_it, chapter).clicked() {
                        self.chapter = Some(chapter.clone());
                    }
                }
            });
            combo.response.labelled_by(label.id);
        });
    }
}

/// An annotation symbol as it is printed.
fn symbol(nag: i64) -> String {
    let known = ["!", "?", "!!", "??", "!?", "?!"];
    let known = usize::try_from(nag - 1).ok().and_then(|index| known.get(index));
    known.map_or_else(|| format!("${nag}"), |known| known.to_string())
}

impl Dialog for Analysis {
    fn title(&self) -> &'static str {
        "Analyse Game"
    }

    fn accept_label(&self) -> Option<&'static str> {
        Some("Apply Ticked")
    }

    fn can_accept(&self) -> bool {
        self.job.is_none()
    }

    fn width(&self) -> f32 {
        980.0
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        if let Some(hold) = self.hold {
            let never = "Annotations will not be written into the file until that is corrected.";
            let text = format!("{} {}", words.get(hold), words.get(never));
            ui.colored_label(ui.visuals().warn_fg_color, text);
        }
        ui.label(
            words.get(
                "The engine's opinion, offered rather than applied. Tick what you want to keep.",
            ),
        );
        let count = self.positions().len();
        ui.horizontal(|ui| {
            if self.is_running {
                if ui.button(words.get("Stop")).clicked() {
                    (self.job, self.is_running) = (None, false);
                    self.wants = Some(Want::Review);
                }
                let done = self.evaluations.len();
                let text = words.with("%1 of %2...", &done.to_string());
                let text = text.replace("%2", &count.to_string());
                ui.add(ProgressBar::new(done as f32 / count.max(1) as f32).text(text));
            } else {
                let can_run = self.job.is_none() && count > 0;
                let button = eframe::egui::Button::new(words.get("Analyse"));
                if ui.add_enabled(can_run, button).clicked() {
                    self.said.clear();
                    self.wants = Some(Want::Run);
                }
                if self.job.is_some() {
                    ui.spinner();
                }
            }
        });
        ui.label(&self.said);
        if self.lists.iter().all(Vec::is_empty) {
            return;
        }
        ui.horizontal(|ui| {
            for (index, name) in ["Moves (%1)", "Findings (%1)", "Diagrams (%1)"].iter().enumerate()
            {
                let name = words.with(name, &self.lists[index].len().to_string());
                if ui.selectable_label(self.list == index, name).clicked() {
                    (self.list, self.chosen) = (index, None);
                }
            }
        });
        ui.horizontal_top(|ui| {
            let side = 260.0;
            ui.vertical(|ui| {
                ui.set_width(ui.available_width() - side - 12.0);
                self.list(ui, words);
                if self.list == 2 {
                    self.where_to(ui, words);
                }
            });
            ui.vertical(|ui| self.board.show(ui, words, side));
        });
    }

    fn follow_up(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        while let Some(job) = &self.job {
            let news = match job.news() {
                News::Waiting => break,
                News::Some(news) => news,
                News::Done => {
                    self.job = None;
                    if std::mem::take(&mut self.is_running) {
                        self.wants = Some(Want::Review);
                    }
                    break;
                }
            };
            let words = &studio.words;
            match news {
                Told::Planned(plan) => {
                    self.job = None;
                    self.plan = Some(plan?);
                    let count = self.positions().len();
                    self.said = if count == 0 {
                        words.get("This game carries no positions to analyse.").to_string()
                    } else {
                        let said = "%1 position(s) to look at. Press Analyse to start.";
                        words.with(said, &count.to_string())
                    };
                }
                Told::Looked { fen, analysis } => {
                    self.evaluations.insert(fen, analysis);
                }
                Told::Failed(problem) => {
                    self.said = explain(words, "The engine stopped: %1", &problem);
                    (self.job, self.is_running) = (None, false);
                    self.wants = Some(Want::Review);
                }
                Told::Reviewed(reply) => {
                    self.job = None;
                    self.take(words, &reply?);
                }
            }
        }
        match self.wants.take() {
            // Nothing was looked at: there is nothing to judge.
            Some(Want::Review) if self.evaluations.is_empty() => {}
            Some(want) => self.start(ctx, want),
            None => {}
        }
        Ok(())
    }

    fn accept(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        let ticked = |list: usize| self.lists[list].iter().filter(|row| row.tick == Some(true));
        let changes: Vec<Value> =
            ticked(0).map(|row| json!({"path": row.path, "nags": row.nags})).collect();
        let fens: Vec<&str> = ticked(2).map(|row| row.fen.as_str()).collect();
        if changes.is_empty() && fens.is_empty() {
            studio.say("Nothing was applied.");
            return Ok(());
        }
        if !fens.is_empty() && self.chapter.is_none() {
            return Err(studio.words.get("Add the diagrams at the end of which file?").into());
        }
        let side = sigil_chess::board::Color::White;
        let options = &studio.chess.diagram;
        let drawn = fens.iter().map(|fen| draw(options, fen, side));
        let drawn: Vec<RenderResult> = drawn.collect::<Result<_, _>>()?;

        let mut applied = 0;
        if !changes.is_empty() {
            applied = studio.annotate_game(ctx, &json!({"game": self.game, "changes": changes}))?;
        }
        if let Some(chapter) = self.chapter.as_ref().filter(|_| !drawn.is_empty()) {
            studio.append_diagrams(ctx, chapter, &drawn)?;
        }
        let said = "%1 annotation(s) applied, %2 diagram(s) inserted.";
        let said = studio.words.with(said, &applied.to_string());
        studio.status = said.replace("%2", &drawn.len().to_string());
        Ok(())
    }
}

impl Studio {
    /// Annotates the game under the cursor in its file. Says how many moves
    /// were.
    fn annotate_game(&mut self, ctx: &Context, request: &Value) -> Result<usize, String> {
        let reply = deep(|| annotate(request))?;
        let applied = reply.integer("applied", 0);
        let (Some(source), Some(open)) = (&mut self.chess.pane.source, &mut self.open) else {
            return Ok(0);
        };
        source.game = deep(|| Game::from_value(reply.field("game")))?;
        if let Some(editor) = open.editor() {
            source.write(editor)?;
        }
        open.settle(ctx.input(|input| input.time));
        self.chess.pane.renew(open);
        Ok(usize::try_from(applied).unwrap_or(0))
    }

    pub(crate) fn analyse_game(&mut self) {
        let Some(open) = &mut self.open else { return };
        self.chess.pane.follow(&self.words, open);
        let Some(source) = &self.chess.pane.source else {
            let said = "There is no game to analyse.\n\nOpen a .pgn from the book and put the \
                        cursor in the game you want looked at.";
            self.question = Some(Question::Notice(self.words.get(said).to_string()));
            return;
        };
        let dialog = Analysis::new(source, self.chess.engine.clone(), &open.book);
        self.dialog = Some(Opened::new(dialog));
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    #[test]
    fn the_usual_symbols_are_shown_as_they_are_printed() {
        assert_eq!([1, 4, 6, 146].map(symbol), ["!", "??", "?!", "$146"]);
    }

    #[test]
    fn a_game_that_is_not_to_be_written_over_has_nothing_to_tick() {
        let text = "[White \"A\"]\n\n1. e4 e5 *\n";
        let mut source = Source::read("a.pgn", text, 0..text.len()).unwrap();
        let reply = json!({"rows": [{"label": "1. e4", "nags": [2], "path": [0]}], "review": {}});
        for (hold, tick) in [(None, Some(false)), (Some("x"), None)] {
            source.hold = hold;
            let book = Book::of(BTreeMap::<String, Vec<u8>>::new());
            let mut analysis = Analysis::new(&source, Settings::default(), &book);
            analysis.take(&Words::default(), &reply);
            assert_eq!(analysis.lists[0][0].tick, tick);
        }
    }
}
