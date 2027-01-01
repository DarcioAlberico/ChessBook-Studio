//! The engine: which one it is, what it says of the position on the board, and
//! where that is asked.

use std::path::Path;
use std::sync::{Mutex, PoisonError};
use std::thread;

use eframe::egui::{
    Align2, Context, DragValue, FontId, Grid, Rect, Role, ScrollArea, Sense, Slider, StrokeKind,
    TextStyle, Ui, WidgetInfo, vec2,
};
use serde::{Deserialize, Serialize};
use sigil_chess::board::{Board, Move};
use sigil_chess::engine::discovery::user_engine_dir;
use sigil_chess::engine::session;
use sigil_chess::json::{Get, Value, json};

use super::core::{Job, News, ask};
use super::settings::{check, or_words, row};
use crate::dialogs::{Dialog, field};
use crate::lang::Words;
use crate::{Ask, Studio};
use studio_book::Book;

/// How long the board stays as it is before the engine is asked about it.
const PAUSE: f64 = 0.25;

/// What is said when there is no engine, with where one can be put.
const NONE_FOUND: &str = "No engine found. Install Stockfish, or put a UCI engine in %1.";

/// The engine that was found the last time one was looked for.
static FOUND: Mutex<Option<String>> = Mutex::new(None);

/// The evaluation, in centipawns, that all but fills the bar.
const FULL: f64 = 400.0;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// Empty for whichever is found.
    pub path: String,
    /// What the engine needs to be told to start, for the ones that do.
    pub args: Vec<String>,
    /// 0 for what the engine does by itself, here and in `hash_mb`.
    pub threads: i64,
    pub hash_mb: i64,
    pub lines: i64,
    pub panel_ms: i64,
    pub game_ms: i64,
    pub has_variations: bool,
}

impl Default for Settings {
    fn default() -> Settings {
        Settings {
            path: String::new(),
            args: Vec::new(),
            threads: 0,
            hash_mb: 0,
            lines: 3,
            panel_ms: 300,
            game_ms: 500,
            has_variations: true,
        }
    }
}

impl Settings {
    /// The engine to run: the one that was chosen, or else the first that is
    /// found and answers.
    fn program(&self) -> Result<String, String> {
        let path = self.path.trim();
        if !path.is_empty() {
            return Ok(path.into());
        }
        let mut found = FOUND.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(path) = found.as_ref().filter(|path| Path::new(path).is_file()) {
            return Ok(path.clone());
        }
        let status = ask("engine_status", &json!({"path": "", "probe_all": true}))?;
        let path = status.field("selected").text("path");
        if path.is_empty() {
            return Err(NONE_FOUND.into());
        }
        Ok(found.insert(path).clone())
    }

    /// Asks about one position. This takes the time it was given.
    pub fn analyse(&self, fen: &str, time_ms: i64, lines: i64) -> Result<Value, String> {
        let request = json!({
            "fen": fen,
            "options": {
                "path": self.program()?,
                "args": self.args,
                "threads": self.threads,
                "hash_mb": self.hash_mb,
            },
            "limit": {"movetime_ms": time_ms},
            "multipv": lines,
        });
        let reply = ask("engine_analyse", &request)?;
        let analysis = reply.field("analysis");
        if analysis.flag("ok") { Ok(analysis.clone()) } else { Err(analysis.text("error")) }
    }
}

/// Why there is nothing from the engine, after what stopped for it.
pub fn explain(words: &Words, stopped: &str, problem: &str) -> String {
    if problem == NONE_FOUND {
        words.with(NONE_FOUND, &user_engine_dir().display().to_string())
    } else {
        words.with(stopped, &words.told(problem))
    }
}

/// Ends the engine that runs, without waiting for what it is doing.
pub fn close() {
    let _ = thread::Builder::new().spawn(session::close_shared);
}

/// What the engine says of the position on the board.
#[derive(Default)]
pub struct EnginePanel {
    pub is_on: bool,
    fen: String,
    /// When the position last changed.
    since: f64,
    /// The position being looked at, and the reply to come.
    search: Option<(String, Job<Result<Value, String>>)>,
    /// What is known of `fen`.
    found: Option<Value>,
    /// Why the engine stopped by itself.
    problem: Option<String>,
}

impl EnginePanel {
    pub fn turn(&mut self, is_on: bool) {
        if self.is_on == is_on {
            return;
        }
        self.is_on = is_on;
        self.found = None;
        self.since = f64::NEG_INFINITY;
        if is_on {
            self.problem = None;
        } else {
            self.search = None;
            close();
        }
    }

    /// Has the engine ask again, as when it is another.
    pub fn renew(&mut self) {
        self.found = None;
        self.search = None;
    }

    fn follow(&mut self, ctx: &Context, fen: &str, settings: &Settings) {
        let now = ctx.input(|input| input.time);
        if self.fen != fen {
            (self.fen, self.since, self.found) = (fen.into(), now, None);
        }
        if let Some((asked, job)) = &self.search {
            match job.news() {
                News::Waiting => return,
                News::Some(Ok(analysis)) => {
                    if *asked == self.fen {
                        self.found = Some(analysis);
                    }
                }
                News::Some(Err(problem)) => {
                    self.turn(false);
                    self.problem = Some(problem);
                    return;
                }
                News::Done => {
                    self.turn(false);
                    self.problem = Some(String::new());
                    return;
                }
            }
            self.search = None;
        }
        if self.found.is_some() {
            return;
        }
        let left = self.since + PAUSE - now;
        if left > 0.0 {
            ctx.request_repaint_after_secs(left as f32);
            return;
        }
        let (asked, settings) = (self.fen.clone(), settings.clone());
        let job = Job::start(ctx, {
            let fen = asked.clone();
            move |teller| teller.tell(settings.analyse(&fen, settings.panel_ms, settings.lines))
        });
        self.search = Some((asked, job));
    }

    /// Shows what the engine says of `board` and gives the position after the
    /// line the user chose.
    pub fn show(
        &mut self,
        ui: &mut Ui,
        words: &Words,
        board: &Board,
        settings: &Settings,
    ) -> Option<Board> {
        if self.is_on {
            self.follow(ui.ctx(), &board.fen(), settings);
        }
        ui.horizontal(|ui| {
            let mut is_on = self.is_on;
            let name = words.get("Analyse");
            let hint = words.get("Run the engine on whatever position is shown");
            if ui.toggle_value(&mut is_on, name).on_hover_text(hint).changed() {
                self.turn(is_on);
            }
            bar(ui, words, self.found.as_ref().map(|found| found.field("score")));
        });
        if let Some(problem) = &self.problem {
            ui.label(explain(words, "Engine analysis stopped: %1", problem));
        }
        let found = self.found.as_ref()?;
        let ending = found.text("terminal");
        if !ending.is_empty() {
            ui.label(words.with("The game is over here (%1).", words.get(&ending)));
            return None;
        }
        ui.weak(words.with("depth %1", &found.integer("depth", 0).to_string()));
        let mut chosen = None;
        Grid::new("engine lines").num_columns(2).striped(true).show(ui, |ui| {
            for line in found.list("lines") {
                ui.label(line.field("score").text("text"));
                let moves = line.texts("pv_san").join(" ");
                let hint = words.get("Double-click a line to play its first move");
                let label = eframe::egui::Label::new(moves).truncate().sense(Sense::click());
                if ui.add(label).on_hover_text(hint).double_clicked() {
                    chosen = line.texts("pv_uci").first().cloned();
                }
                ui.end_row();
            }
        });
        // An engine that proposes a move does not make it a legal one.
        let chosen = Move::from_uci(&chosen?).ok().filter(|it| board.is_legal(*it))?;
        board.after(chosen).ok()
    }
}

/// How much of the bar is White's.
fn share(value: f64) -> f64 {
    // It gets slower as it nears the end instead of stopping there.
    (0.5 + (value / FULL).tanh() / 2.0).clamp(0.02, 0.98)
}

/// The evaluation as a bar: the more of it is White's, the better for White.
fn bar(ui: &mut Ui, words: &Words, score: Option<&Value>) {
    let size = vec2(ui.available_width().max(60.0), 18.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let text = score.map(|score| score.text("text")).unwrap_or_default();
    let name = words.get("How the engine rates the position");
    response.widget_info(|| WidgetInfo::labeled(Role::Label, true, format!("{name}: {text}")));
    let (white, black) =
        (eframe::egui::Color32::from_gray(245), eframe::egui::Color32::from_gray(35));
    let painter = ui.painter();
    if let Some(score) = score {
        let share = share(score.number("value", 0.0));
        let middle = rect.left() + rect.width() * share as f32;
        painter.rect_filled(rect, 0.0, black);
        painter.rect_filled(
            Rect::from_min_max(rect.min, [middle, rect.bottom()].into()),
            0.0,
            white,
        );
        // On the longer side, where there is room for it.
        let (place, align, colour) = if share >= 0.5 {
            (rect.left_center() + vec2(4.0, 0.0), Align2::LEFT_CENTER, black)
        } else {
            (rect.right_center() - vec2(4.0, 0.0), Align2::RIGHT_CENTER, white)
        };
        painter.text(place, align, text, FontId::proportional(12.0), colour);
    }
    let stroke = ui.visuals().widgets.noninteractive.bg_stroke;
    painter.rect_stroke(rect, 0.0, stroke, StrokeKind::Inside);
}

/// What was found of the engines of this machine.
enum Found {
    Status(Result<Value, String>),
    /// What became of the one that was tried.
    Tried(Result<String, String>),
}

/// The choice of the engine and of how it is used.
pub struct EngineSetup {
    settings: Settings,
    /// The path the arguments belong to.
    first_path: String,
    engines: Vec<Value>,
    said: String,
    job: Option<Job<Found>>,
    wants: Option<Want>,
}

#[derive(Clone, Copy, PartialEq)]
enum Want {
    Scan { again: bool },
    Browse,
    Try,
}

impl EngineSetup {
    pub fn new(settings: Settings) -> EngineSetup {
        EngineSetup {
            first_path: settings.path.clone(),
            settings,
            engines: Vec::new(),
            said: String::new(),
            job: None,
            wants: Some(Want::Scan { again: false }),
        }
    }

    /// The arguments go with the engine they were given for.
    fn args(&self) -> Vec<String> {
        if self.settings.path.trim() == self.first_path.trim() {
            self.settings.args.clone()
        } else {
            Vec::new()
        }
    }

    fn hear(&mut self, words: &Words) {
        let Some(job) = &self.job else { return };
        match job.news() {
            News::Waiting => {}
            News::Done => self.job = None,
            News::Some(Found::Status(Ok(status))) => {
                self.engines =
                    status.list("engines").iter().filter(|it| it.flag("ok")).cloned().collect();
                self.said = if self.engines.is_empty() {
                    let place = status.text("user_dir");
                    words.with(NONE_FOUND, &place)
                } else {
                    words.with("Engines available: %1", &self.engines.len().to_string())
                };
            }
            News::Some(Found::Status(Err(problem))) => self.said = words.told(&problem),
            News::Some(Found::Tried(Ok(name))) => self.said = words.with("%1 answered.", &name),
            News::Some(Found::Tried(Err(problem))) => {
                self.said =
                    words.with("That is not a working UCI engine: %1", &words.told(&problem));
            }
        }
    }

    fn look(&mut self, ctx: &Context, again: bool) {
        let request = json!({"path": self.settings.path, "args": self.args(), "rescan": again, "probe_all": true});
        self.job = Some(Job::start(ctx, move |teller| {
            teller.tell(Found::Status(ask("engine_status", &request)));
        }));
    }

    fn try_it(&mut self, ctx: &Context) {
        let request = json!({
            "path": self.settings.path.trim(), "args": self.args(), "rescan": true, "probe_all": false,
        });
        self.job = Some(Job::start(ctx, move |teller| {
            let tried = ask("engine_status", &request).and_then(|status| {
                let engines = status.list("engines");
                let own = engines.iter().find(|engine| engine.text("source") == "configured");
                match own {
                    Some(engine) if engine.flag("ok") => Ok(engine.text("display_name")),
                    Some(engine) => Err(engine.text("error")),
                    None => Err(String::new()),
                }
            });
            teller.tell(Found::Tried(tried));
        }));
    }
}

impl Dialog for EngineSetup {
    fn title(&self) -> &'static str {
        "Chess Engine"
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        self.hear(words);
        ui.label(words.get(
            "ChessBook Studio does not ship an engine. It uses one already installed on this \
             computer -- Stockfish is the usual choice, and any UCI engine works.",
        ));
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            ui.strong(words.get("Found:"));
            if ui.button(words.get("Rescan")).clicked() {
                self.wants = Some(Want::Scan { again: true });
            }
            if self.job.is_some() {
                ui.spinner();
            }
        });
        let height = ui.text_style_height(&TextStyle::Body) * 6.0;
        ScrollArea::vertical()
            .id_salt("engines")
            .max_height(height)
            .min_scrolled_height(height)
            .show(ui, |ui| {
                let mut chosen = None;
                for engine in &self.engines {
                    let path = engine.text("path");
                    let name = format!("{}  —  {path}", engine.text("display_name"));
                    if ui.selectable_label(self.settings.path == path, name).clicked() {
                        chosen = Some((path, engine.texts("args")));
                    }
                }
                if let Some((path, args)) = chosen {
                    self.first_path = path.clone();
                    (self.settings.path, self.settings.args) = (path, args);
                }
            });
        ui.horizontal(|ui| {
            let label = ui.label(words.get("Engine:"));
            let width = ui.available_width() - 220.0;
            let path = &mut self.settings.path;
            field(ui, "engine", words.get("Engine:"), path, width)
                .labelled_by(label.id)
                .on_hover_text(words.get("Leave empty to use whichever engine is found"));
            if ui.button(words.get("Browse...")).clicked() {
                self.wants = Some(Want::Browse);
            }
            let has_path = !self.settings.path.trim().is_empty();
            if ui.add_enabled(has_path, eframe::egui::Button::new(words.get("Test"))).clicked() {
                self.wants = Some(Want::Try);
            }
        });
        ui.label(&self.said);
        ui.separator();
        let settings = &mut self.settings;
        Grid::new("engine settings").num_columns(2).show(ui, |ui| {
            let default = words.get("engine default");
            row(ui, words, "Threads:", |ui| {
                let field = DragValue::new(&mut settings.threads).range(0..=256).speed(0.1);
                ui.add(or_words(field, default, "", 0))
            });
            row(ui, words, "Hash:", |ui| {
                let field = DragValue::new(&mut settings.hash_mb).range(0..=65536).speed(8.0);
                ui.add(or_words(field, default, " MB", 0))
            });
            row(ui, words, "Lines shown:", |ui| ui.add(Slider::new(&mut settings.lines, 1..=8)));
            row(ui, words, "Time per position (pane):", |ui| {
                let field = DragValue::new(&mut settings.panel_ms).range(50..=5000).speed(10.0);
                ui.add(field.suffix(" ms")).on_hover_text(words.get(
                    "Time per position while following the cursor. The pane answers between \
                     keystrokes, so this has to stay short.",
                ))
            });
            row(ui, words, "Time per position (game):", |ui| {
                let field = DragValue::new(&mut settings.game_ms).range(50..=60000).speed(20.0);
                ui.add(field.suffix(" ms")).on_hover_text(words.get(
                    "Time per position when analysing a whole game. That run has a progress bar \
                     and a Cancel, so it may take as long as it needs.",
                ))
            });
        });
        let name = "Analyse variations as well as the main line";
        check(ui, words, true, &mut settings.has_variations, name);
    }

    fn follow_up(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        match self.wants.take() {
            Some(Want::Scan { again }) => self.look(ctx, again),
            Some(Want::Try) => self.try_it(ctx),
            Some(Want::Browse) => {
                if let Some(path) = (studio.ask)(&studio.words, Ask::Engine).pop() {
                    self.settings.path = path.display().to_string();
                }
            }
            None => {}
        }
        Ok(())
    }

    fn accept(&mut self, studio: &mut Studio, _: &Context) -> Result<(), String> {
        self.settings.args = self.args();
        self.settings.path = self.settings.path.trim().to_string();
        if studio.chess.engine != self.settings {
            studio.chess.engine = self.settings.clone();
            studio.chess.panel.renew();
            // The one that runs was started with the ones before.
            close();
        }
        studio.say("Engine settings saved.");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bar_leans_to_the_side_that_is_better_and_never_fills() {
        assert_eq!(share(0.0), 0.5);
        assert!(share(100.0) > 0.6 && share(-100.0) < 0.4);
        assert_eq!((share(10000.0), share(-10000.0)), (0.98, 0.02));
    }

    #[test]
    fn the_arguments_do_not_follow_to_another_engine() {
        let settings =
            Settings { path: "a".into(), args: vec!["-x".into()], ..Settings::default() };
        let mut setup = EngineSetup::new(settings);
        assert_eq!(setup.args(), ["-x"]);
        setup.settings.path = "b".into();
        assert!(setup.args().is_empty());
    }

    #[test]
    fn settings_of_an_earlier_version_are_still_read() {
        let old: Settings = serde_json_from("{\"path\":\"x\"}");
        assert_eq!(old, Settings { path: "x".into(), ..Settings::default() });
    }

    fn serde_json_from(text: &str) -> Settings {
        let value: Value = text.parse().unwrap();
        Settings::deserialize(value).unwrap()
    }
}
