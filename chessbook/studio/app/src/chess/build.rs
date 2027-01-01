//! Books made out of games: a new one, and the open one made again.

use std::collections::BTreeMap;

use eframe::egui::{Context, OpenUrl, ScrollArea, Ui};
use sigil_chess::core::desk::collection_title;
use sigil_chess::core::game::Game;
use sigil_chess::core::pgn::read_pgn_bytes;
use sigil_chess::json::{Value, json};
use sigil_chess::layout::book::{BookSpec, BuiltBook, build};
use sigil_chess::layout::package::{Role, place};
use sigil_chess::translate::protect::restore_game;
use studio_book::{Book, Built, path};

use super::core::{Job, News};
use super::export::page_of;
use super::settings::Settings;
use crate::correct::address;
use crate::dialogs::{Dialog, Opened};
use crate::lang::Words;
use crate::python::Scratch;
use crate::{Question, Studio};

/// A book that was built, and what there is to say of it.
pub struct Made {
    pub book: BuiltBook,
    pub notes: Vec<String>,
}

/// Makes a book of the games at `chosen` in a PGN file, which are in order.
pub fn from_pgn(
    data: &[u8],
    name: &str,
    chosen: &[usize],
    mut spec: BookSpec,
) -> Result<Made, String> {
    let report = read_pgn_bytes(data, name);
    let games = report.games.into_iter().enumerate();
    let games = games.filter(|(index, _)| chosen.binary_search(index).is_ok());
    let mut games: Vec<Game> = games.map(|(_, game)| game).collect();
    if games.is_empty() {
        return Err("None of the selected games could be read.".into());
    }
    if spec.title.trim().is_empty() {
        let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
        spec.title = collection_title(&games, stem);
    }
    let book = build(&mut games, &spec, None).map_err(|error| error.message)?;
    let mut notes: Vec<String> = report.issues.into_iter().map(|issue| issue.message).collect();
    notes.extend(book.warnings.iter().cloned());
    Ok(Made { book, notes })
}

/// The files of a book that was built, for a book of its own.
pub fn files(book: BuiltBook) -> Vec<Built> {
    book.files.into_iter().collect()
}

/// What is said of a book that was built.
pub fn said(words: &Words, book: &BuiltBook) -> String {
    let said = words
        .with("Built %1 game(s) into %2 chapter(s), %3 diagram(s).", &book.game_count.to_string());
    said.replace("%2", &book.chapter_count.to_string())
        .replace("%3", &book.diagram_count.to_string())
}

/// The first of many lines, and how many more there are.
pub fn first_of(words: &Words, lines: &[String]) -> String {
    const MOST: usize = 12;
    let mut shown =
        lines.iter().take(MOST).map(|line| words.told(line)).collect::<Vec<_>>().join("\n");
    if lines.len() > MOST {
        shown +=
            &format!("\n{}", words.with("... and %1 more.", &(lines.len() - MOST).to_string()));
    }
    shown
}

/// What a rebuild starts from.
struct Sources {
    /// The files of games, by their paths.
    games: Vec<Built>,
    /// The settings as they are in the book, whatever else is written there.
    project: Option<(String, Value)>,
    spec: BookSpec,
    /// Why the settings of the book are not used, if they are not.
    problem: Option<String>,
}

fn with_role(book: &Book, role: Role) -> Vec<String> {
    book.paths().filter(|path| Role::of(path) == role).map(str::to_string).collect()
}

impl Sources {
    fn of(book: &Book) -> Sources {
        let bytes = |path: String| {
            let data = book.bytes(&path)?.to_vec();
            Some((path, data))
        };
        let games = with_role(book, Role::Games).into_iter().filter_map(bytes).collect();
        let project = with_role(book, Role::Project).into_iter().next();
        let text = project.as_ref().and_then(|path| book.text(path));
        let mut problem = None;
        let read = |text: String| -> Result<(Value, BookSpec), String> {
            let value: Value = text.parse().map_err(|error| format!("{error}"))?;
            let spec = BookSpec::from_project(&value).map_err(|error| error.message)?;
            Ok((value, spec))
        };
        let read = text.and_then(|text| read(text).map_err(|error| problem = Some(error)).ok());
        let (project, spec) = match (project, read) {
            (Some(path), Some((value, spec))) => (Some((path, value)), spec),
            (Some(path), None) => (Some((path, json!({}))), BookSpec::default()),
            _ => (None, BookSpec::default()),
        };
        Sources { games, project, spec, problem }
    }
}

/// What a rebuild puts in the open book.
struct Rebuilt {
    made: Made,
    /// The files of games that were not read whole, whose text is kept.
    lossy: Vec<String>,
}

fn rebuild(sources: &[Built], was_protected: bool, spec: &BookSpec) -> Result<Rebuilt, String> {
    let (mut games, mut lossy, mut notes) = (Vec::new(), Vec::new(), Vec::new());
    for (path, data) in sources {
        let report = read_pgn_bytes(data, path);
        if !report.lossless() {
            lossy.push(path.clone());
        }
        notes.extend(report.issues.into_iter().map(|issue| issue.message));
        games.extend(report.games);
    }
    if games.is_empty() {
        return Err("The book has no games to be built from.".into());
    }
    if was_protected {
        games = games.iter().map(restore_game).collect();
    }
    let book = build(&mut games, spec, None).map_err(|error| error.message)?;
    notes.extend(book.warnings.iter().cloned());
    Ok(Rebuilt { made: Made { book, notes }, lossy })
}

/// The first game that can be read as a page of its own, to show what a design
/// looks like.
fn sample(sources: &[Built], was_protected: bool, spec: &BookSpec) -> Result<String, String> {
    let games = sources.iter().flat_map(|(path, data)| read_pgn_bytes(data, path).games);
    let game = games.into_iter().next().ok_or("The sample game could not be read.")?;
    let mut games = vec![if was_protected { restore_game(&game) } else { game }];
    // A page, not a book: an index of one entry would only cost time.
    let spec = BookSpec { indexes: Vec::new(), keep_source: false, ..spec.clone() };
    let book = build(&mut games, &spec, None).map_err(|error| error.message)?;
    Ok(page_of(&Book::of(files(book))))
}

/// The open book made again out of its games, with its settings as they are or
/// after the user went through them.
pub struct Rebuild {
    settings: Settings,
    has_form: bool,
    sources: Sources,
    job: Option<Job<Result<Rebuilt, String>>>,
    begun: bool,
    wants_sample: bool,
    sample: Option<Job<Result<String, String>>>,
    /// Why there was no sample.
    unmade: Option<String>,
}

impl Rebuild {
    /// The settings to build with, and whether the names were protected.
    fn wanted(&self) -> (BookSpec, bool) {
        let was_protected = self.sources.spec.translation_mode;
        let mut spec = self.settings.spec.clone();
        if was_protected && spec.translation_mode {
            // It came back translated: now it gets what was left out for that.
            spec.translation_mode = false;
            spec.diagram_mode = "font".into();
            spec.font_profile = "chessmerida".into();
            spec.embed_font = true;
        }
        (spec, was_protected)
    }

    /// Has the sample made, and shown by the browser once it is.
    fn mind_sample(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        if std::mem::take(&mut self.wants_sample) {
            self.unmade = None;
            let ((spec, was_protected), games) = (self.wanted(), self.sources.games.clone());
            self.sample = Some(Job::start(ctx, move |teller| {
                teller.tell(sample(&games, was_protected, &spec));
            }));
        }
        let Some(job) = &self.sample else { return Ok(()) };
        let made = match job.news() {
            News::Waiting => return Ok(()),
            News::Some(made) => made,
            News::Done => Err("The sample produced no page.".into()),
        };
        self.sample = None;
        let page = made.map_err(|reason| studio.words.told(&reason))?;
        let explain = |error: std::io::Error| error.to_string();
        let scratch = Scratch::new().map_err(explain)?;
        let path = scratch.folder("sample").map_err(explain)?.join("sample.html");
        std::fs::write(&path, page).map_err(explain)?;
        studio.chess.sample = Some(scratch);
        ctx.open_url(OpenUrl::new_tab(address(&path.to_string_lossy())));
        Ok(())
    }

    fn put(&mut self, studio: &mut Studio, ctx: &Context, built: Rebuilt) -> Result<(), String> {
        let Rebuilt { made, lossy } = built;
        let book = studio.book().ok_or_else(String::new)?;
        let root = path::folder(book.opf().unwrap_or_default()).to_string();
        // Where the book keeps its games already.
        let present = self.sources.project.as_ref().map(|(path, _)| path.as_str());
        let present = present.or(self.sources.games.first().map(|(path, _)| path.as_str()));
        let folder = present.and_then(|path| path.find("chess/").map(|at| path[..at].to_string()));
        let folder = folder.unwrap_or_else(|| root.clone());
        let old: Vec<String> = with_role(book, Role::Generated);

        let said = said(&studio.words, &made.book);
        let mut files: Vec<Built> = Vec::new();
        for (href, data) in &made.book.files {
            let Some(placed) = place(href, b"") else { continue };
            let is_source = placed.path.starts_with("chess/");
            if placed.media_type.is_none() && !is_source {
                continue;
            }
            let data = match (&self.sources.project, Role::of(&placed.path)) {
                (Some((_, present)), Role::Project) => merged(present, data),
                _ => data.clone(),
            };
            let base = if is_source { &folder } else { &root };
            files.push((format!("{base}{}", placed.path), data));
        }
        // The games now live in the files that were built. Read again, the ones
        // before would double them; what could not be read of one is only there.
        let is_written = |path: &str| files.iter().any(|(new, _)| new == path);
        let keeps_games = files.iter().any(|(path, _)| Role::of(path) == Role::Games);
        let retired: Vec<String> = if keeps_games {
            let paths = self.sources.games.iter().map(|(path, _)| path.clone());
            paths.filter(|path| !is_written(path)).collect()
        } else {
            Vec::new()
        };
        let mut notes = made.notes;
        for (path, data) in &self.sources.games {
            if keeps_games && lossy.contains(path) {
                let kept = free(book, &format!("{path}.orig"));
                let said = "%1 was not read in full; the original is kept as %2.";
                notes.push(studio.words.with(said, path).replace("%2", &kept));
                files.push((kept, data.clone()));
            }
        }
        studio.alter(ctx, &BTreeMap::new(), |book| {
            let old: Vec<String> = old.into_iter().chain(retired).collect();
            book.rebuild(&old, files)
        })?;
        studio.chess.pane.leave();
        studio.status = said;
        notes.splice(
            0..0,
            self.sources.problem.take().map(|problem| {
                studio.words.with(
                    "The settings of the book could not be read (%1); the usual ones were used.",
                    &studio.words.told(&problem),
                )
            }),
        );
        if !notes.is_empty() {
            let text = format!("{}\n\n{}", studio.status, first_of(&studio.words, &notes));
            studio.question = Some(Question::Notice(text));
        }
        Ok(())
    }
}

/// The settings that were built with over the ones there were, which may say
/// more, such as which fonts were licensed.
fn merged(present: &Value, new: &[u8]) -> Vec<u8> {
    let new: Option<Value> = std::str::from_utf8(new).ok().and_then(|text| text.parse().ok());
    let mut whole = present.as_object().cloned().unwrap_or_default();
    match new {
        Some(Value::Object(new)) => whole.extend(new),
        _ => return Value::Object(whole).to_string().into_bytes(),
    }
    format!("{:#}\n", Value::Object(whole)).into_bytes()
}

fn free(book: &Book, path: &str) -> String {
    let names =
        std::iter::once(path.to_string()).chain((2..).map(|number| format!("{path}{number}")));
    names.into_iter().find(|name| !book.contains(name)).unwrap_or_default()
}

impl Dialog for Rebuild {
    fn title(&self) -> &'static str {
        if self.has_form { "Book Style" } else { "Rebuild Book from PGN" }
    }

    fn accept_label(&self) -> Option<&'static str> {
        self.has_form.then_some("Apply and rebuild")
    }

    fn width(&self) -> f32 {
        900.0
    }

    fn wants_to_be_accepted(&mut self) -> bool {
        !self.has_form && !std::mem::replace(&mut self.begun, true)
    }

    fn goes_on(&self) -> bool {
        self.job.is_some()
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        if self.job.is_some() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(words.get("Building the book..."));
            });
        } else if self.has_form {
            if let Some(problem) = &self.sources.problem {
                ui.colored_label(ui.visuals().warn_fg_color, words.told(problem));
            }
            let height = (ui.ctx().content_rect().height() - 200.0).max(160.0);
            ScrollArea::vertical()
                .max_height(height)
                .min_scrolled_height(height)
                .show(ui, |ui| self.settings.show(ui, words));
            ui.add_enabled_ui(self.sample.is_none(), |ui| {
                let button = ui.button(words.get("Sample page"));
                let said = "Shows the first game with this design in your web browser.";
                self.wants_sample = button.on_hover_text(words.get(said)).clicked();
            });
            if let Some(reason) = &self.unmade {
                ui.colored_label(ui.visuals().error_fg_color, reason);
            }
        }
    }

    fn follow_up(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        if let Err(reason) = self.mind_sample(studio, ctx) {
            self.unmade = Some(reason);
        }
        let Some(job) = &self.job else { return Ok(()) };
        let built = match job.news() {
            News::Waiting => return Ok(()),
            News::Some(built) => built,
            News::Done => Err(String::new()),
        };
        self.job = None;
        let done = built.and_then(|built| self.put(studio, ctx, built));
        done.map_err(|reason| studio.words.told(&reason))
    }

    fn accept(&mut self, _: &mut Studio, ctx: &Context) -> Result<(), String> {
        let (spec, was_protected) = self.wanted();
        let games = self.sources.games.clone();
        self.job = Some(Job::start(ctx, move |teller| {
            teller.tell(rebuild(&games, was_protected, &spec));
        }));
        Ok(())
    }
}

impl Studio {
    /// Whether there is something to wait for.
    pub(crate) fn rebuild_book(&mut self, ctx: &Context, has_form: bool) -> bool {
        let Some(book) = self.book() else { return false };
        let sources = Sources::of(book);
        if sources.games.is_empty() {
            let recovered = if has_form { Ok(false) } else { self.recover_chapters(ctx) };
            match recovered {
                Ok(true) => {}
                Ok(false) => self.question = Some(Question::Notice(self.no_games())),
                Err(reason) => self.question = Some(Question::Notice(reason)),
            }
            return false;
        }
        let settings = Settings::new(sources.spec.clone());
        let dialog = Rebuild {
            settings,
            has_form,
            sources,
            job: None,
            begun: false,
            wants_sample: false,
            sample: None,
            unmade: None,
        };
        self.dialog = Some(Opened::new(dialog));
        true
    }

    pub(crate) fn no_games(&self) -> String {
        let said = "This book carries no PGN.\n\nBooks built by ChessBook Studio keep their games \
                    under chess/games/ unless they were exported clean.";
        self.words.get(said).to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PGN: &str =
        "[White \"A\"]\n\n1. e4 e5 *\n\n[White \"B\"]\n\n1. d4 *\n\n[White \"C\"]\n\n1. c4 *\n";

    #[test]
    fn only_the_chosen_games_are_in_the_book() {
        let made = from_pgn(
            PGN.as_bytes(),
            "torneio.pgn",
            &[0, 2],
            BookSpec { title: String::new(), ..BookSpec::default() },
        );
        let made = made.unwrap();
        assert_eq!(made.book.game_count, 2);
        let book = Book::of(files(made.book));
        assert_eq!((book.problem(), book.package().title.as_str()), (None, "torneio"));
        assert!(from_pgn(PGN.as_bytes(), "a.pgn", &[9], BookSpec::default()).is_err());
    }

    #[test]
    fn a_sample_is_the_first_game_with_its_diagrams() {
        let sources = [("a.pgn".to_string(), PGN.replace("e5 *", "{[#]} e5 *").into_bytes())];
        let page = sample(&sources, false, &BookSpec::default()).unwrap();
        assert!(page.contains("data:image/svg+xml") && page.contains("cb-move"), "{page}");
        assert!(!page.contains("d4"));
        assert!(sample(&[], false, &BookSpec::default()).is_err());
    }

    #[test]
    fn a_setting_that_is_not_of_the_form_stays() {
        let present = json!({"title": "a", "fonts": {"licensed": ["x"]}});
        let new = merged(&present, b"{\"title\":\"b\"}");
        let new: Value = std::str::from_utf8(&new).unwrap().parse().unwrap();
        assert_eq!(new, json!({"title": "b", "fonts": {"licensed": ["x"]}}));
    }

    #[test]
    fn the_original_of_a_file_goes_under_a_free_name() {
        let book = Book::of([("a.orig".to_string(), Vec::new())]);
        assert_eq!(
            (free(&book, "a.orig"), free(&book, "b.orig")),
            ("a.orig2".into(), "b.orig".into())
        );
    }
}
