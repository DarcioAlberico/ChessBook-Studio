//! What a translation takes besides its window: the services, the memory, the
//! glossary and the report. The files are those of the plugins that translate.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use sigil_chess::core::game::{Game, Move};
use sigil_chess::core::pgn::{ParseIssue, ParseReport, game_to_pgn, read_pgn_bytes};
use sigil_chess::json::{Get, Value, json, pretty};
use sigil_chess::translate::document::{Document, Rendering};
use sigil_chess::translate::glossary::{Rule, with_seeds};
use sigil_chess::translate::glossary_file::{self, GlossaryFile};
use sigil_chess::translate::run::{
    Answer, Host, Options, Outcome, Report, translate_comments, translate_units,
};
use sigil_chess::translate::service;
use sigil_chess_io::memory::Memory;
use sigil_chess_io::model::Model;
use sigil_chess_io::proxy::proxy_for;
use sigil_chess_io::translator::{Job as Request, Translator};
use sigil_chess_io::wait::{Listener, Stop};
use sigil_chess_io::web::Web;

use super::core::Teller;
use super::export::write_whole;

/// Letters in one request, for a service that takes many texts at once.
const BATCH: usize = 4500;
/// Requests in a row without an answer that end a run.
const MOST_DEAD: usize = 3;
/// Seconds a model may think, and to find out whether there is one.
const PATIENCE: f64 = 300.0;
const GLANCE: f64 = 2.0;
/// The code for a language the service is to find out by itself.
pub const AUTO: &str = "auto";

/// Where the memory, the glossary and the settings of the services are.
#[derive(Clone)]
pub struct Home(pub PathBuf);

impl Default for Home {
    fn default() -> Home {
        let variable = |name| std::env::var_os(name).filter(|value| !value.is_empty());
        let home = variable("HOME").or_else(|| variable("USERPROFILE"));
        // The plugins look there on every system.
        let root = variable("APPDATA").or(home).unwrap_or_default();
        Home(PathBuf::from(root).join("ChessBook Studio"))
    }
}

fn explain(path: &Path, reason: impl ToString) -> String {
    format!("{}: {}", path.display(), reason.to_string())
}

impl Home {
    fn read_or_begin(&self, name: &str, first: &str) -> Result<(PathBuf, String), String> {
        let path = self.0.join(name);
        match std::fs::read(&path) {
            Ok(data) => {
                let text = String::from_utf8(data).map_err(|error| explain(&path, error))?;
                Ok((path, text.trim_start_matches('\u{feff}').to_string()))
            }
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                std::fs::create_dir_all(&self.0)
                    .and_then(|()| std::fs::write(&path, first))
                    .map_err(|error| explain(&path, error))?;
                Ok((path, first.to_string()))
            }
            Err(error) => Err(explain(&path, error)),
        }
    }

    /// The settings of the services, or the usual ones and what is wrong with
    /// those of the user.
    fn config(&self) -> (Value, Option<String>) {
        let usual = service::default_config();
        let read = self.read_or_begin("translator.json", &pretty(&usual));
        let read = read
            .and_then(|(path, text)| text.parse::<Value>().map_err(|error| explain(&path, error)));
        match read {
            Ok(loaded) => (service::merge_config(&loaded), None),
            Err(reason) => (usual, Some(reason)),
        }
    }

    /// The rules of the user and the ones of the program, or only these.
    fn glossary(&self) -> (Vec<Rule>, Option<String>) {
        let read = self.read_or_begin("glossary.txt", glossary_file::TEMPLATE);
        let read = read.and_then(|(path, text)| {
            glossary_file::parse(&text, "").map_err(|error| explain(&path, error.message))
        });
        match read {
            Ok(rules) => (with_seeds(rules), None),
            Err(reason) => (with_seeds(Vec::new()), Some(reason)),
        }
    }

    pub fn report(&self, book: &str, target: &str) -> PathBuf {
        let is_plain = |letter: char| letter.is_alphanumeric() || "._-".contains(letter);
        let plain = |text: &str| -> String {
            text.chars().map(|letter| if is_plain(letter) { letter } else { '_' }).collect()
        };
        let moment: String = studio_book::now().chars().filter(char::is_ascii_digit).collect();
        let name = format!("{}_{}_{moment}.qa.txt", plain(book), plain(target));
        self.0.join("reports").join(name)
    }
}

/// One of the files of the user as it was read, for what another program writes in
/// it later not to be lost.
pub struct Draft {
    path: PathBuf,
    was: String,
}

impl Home {
    /// The settings of the services as the user has them, which may not be all.
    pub fn services(&self) -> Result<(Draft, Value), String> {
        let (path, was) =
            self.read_or_begin("translator.json", &pretty(&service::default_config()))?;
        let value = was.parse::<Value>().map_err(|error| explain(&path, error))?;
        if !value.is_object() {
            return Err(explain(&path, "{ }?"));
        }
        Ok((Draft { path, was }, value))
    }

    pub fn words(&self) -> Result<(Draft, GlossaryFile), String> {
        let (path, was) = self.read_or_begin("glossary.txt", glossary_file::TEMPLATE)?;
        let file = GlossaryFile::read(&was).map_err(|error| explain(&path, error.message))?;
        Ok((Draft { path, was }, file))
    }
}

impl Draft {
    /// Whether another program has changed the file since it was read.
    pub fn is_old(&self) -> bool {
        let present = std::fs::read(&self.path).unwrap_or_default();
        String::from_utf8_lossy(&present).trim_start_matches('\u{feff}') != self.was
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn text(&self) -> &str {
        &self.was
    }

    pub fn write(&mut self, text: String) -> Result<(), String> {
        if text != self.was {
            write_whole(&self.path, text.as_bytes()).map_err(|error| explain(&self.path, error))?;
            self.was = text;
        }
        Ok(())
    }
}

/// A service that can be used now.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Provider {
    pub id: String,
    /// Which model, for the one that has many.
    pub model: String,
}

/// The services there are, and which is the user's.
pub struct Offer {
    pub providers: Vec<Provider>,
    pub preferred: String,
    /// Why the settings of the user are not used, if they are not.
    pub problem: Option<String>,
}

pub fn offer(home: &Home) -> Offer {
    let (config, problem) = home.config();
    let url = config.field("ollama").text("url");
    let models = Web::new(&proxy_for(&url), GLANCE).ollama_models(&url).unwrap_or_default();
    let providers = service::available_providers(&config, &models).into_iter();
    let providers = providers.map(|[id, _, model]| Provider { id, model }).collect();
    Offer { providers, preferred: config.text("provider"), problem }
}

/// Whoever translates.
enum Service {
    Web(Translator),
    Model(Model),
}

impl Service {
    fn new(config: &Value, order: &Order) -> Service {
        let Order { source, target, provider, .. } = order;
        if provider.id == "ollama" {
            let ollama = config.field("ollama");
            let url = ollama.text("url");
            let mut models = vec![provider.model.clone(), ollama.text("fallback_model")];
            models.dedup();
            models.retain(|model| !model.is_empty());
            let proxy = proxy_for(&url);
            return Service::Model(Model::new(&url, models, source, target, &proxy, PATIENCE));
        }
        let service = service::Service::from_name(&provider.id);
        let key = match service {
            service::Service::Google => String::new(),
            service::Service::GoogleCloud => config.text("google_cloud_key"),
            service::Service::DeepL => config.text("deepl_key"),
        };
        let key = key.trim().to_string();
        let url = service.url(&key);
        let proxy = proxy_for(&url);
        let (source, target) = (source.clone(), target.clone());
        Service::Web(Translator::new(Request { service, url, source, target, key }, &proxy))
    }
}

/// How much goes in one request to a service: zero is one text at a time.
fn batch(provider: &Provider) -> usize {
    if matches!(provider.id.as_str(), "ollama" | "deepl") { 0 } else { BATCH }
}

pub enum Work {
    /// The path and the text of each chapter.
    Book(Vec<(String, String)>),
    /// A file of games.
    Games(Arc<Vec<u8>>),
}

pub struct Order {
    pub source: String,
    pub target: String,
    /// Whether the letters of the pieces in the prose change language too.
    pub converts: bool,
    pub provider: Provider,
    pub work: Work,
}

pub enum Told {
    Done(usize, usize),
    /// The seconds left before the service is asked again, and why.
    Waits(f64, String),
    Ended(Result<Box<Translated>, String>),
}

pub enum Product {
    /// The chapters that are different now, by their paths.
    Book(Vec<(String, String)>),
    /// The games as they are written in a file.
    Games(String),
}

pub struct Translated {
    pub product: Product,
    pub report: Report,
    /// The report as text, for the user to go through.
    pub written: String,
    /// Why it ended before the end, if it did.
    pub stopped: Option<String>,
    /// What of the user's settings could not be used.
    pub problems: Vec<String>,
}

impl Translated {
    /// Whether what it was made of is now in the other language.
    pub fn took_effect(&self) -> bool {
        self.stopped.is_none() && self.report.translated + self.report.cached > 0
    }
}

/// Why a run ends without a result.
enum Halt {
    Cancelled,
    Failed(String),
}

/// The side of the run that waits, and tells the window about it.
struct Ear<'a>(&'a Teller<Told>);

impl Listener for Ear<'_> {
    type Error = Halt;

    /// The reasons that matter are in the report.
    fn log(&mut self, _: &str) -> Result<(), Halt> {
        Ok(())
    }

    fn cancelled(&mut self) -> Result<bool, Halt> {
        Ok(self.0.is_stopped())
    }

    fn waiting(&mut self, left: f64, _: f64, reason: &str) -> Result<(), Halt> {
        // Without a reason it is only the pace between requests.
        if !reason.is_empty() {
            self.0.tell(Told::Waits(left, reason.into()));
        }
        Ok(())
    }
}

struct Desk<'a> {
    service: Service,
    memory: Memory,
    teller: &'a Teller<Told>,
}

fn failed(error: sigil_chess::error::Error) -> Halt {
    Halt::Failed(error.message)
}

impl Host for Desk<'_> {
    type Error = Halt;

    fn translate(&mut self, text: &str) -> Result<Answer, Halt> {
        let mut ear = Ear(self.teller);
        let answer = match &self.service {
            Service::Web(service) => service.translate(text, &mut ear),
            Service::Model(model) => model.translate(text, &mut ear),
        };
        match answer {
            Ok(answer) => Ok(Ok(answer)),
            Err(Stop::Service(reason)) => Ok(Err(reason)),
            Err(Stop::Cancelled) => Err(Halt::Cancelled),
            Err(Stop::Listener(halt)) => Err(halt),
        }
    }

    fn recall(&mut self, original: &str) -> Result<Option<String>, Halt> {
        self.memory.get(original).map_err(failed)
    }

    fn store(&mut self, original: &str, translation: &str) -> Result<(), Halt> {
        self.memory.set(original, translation).map_err(failed)
    }

    fn progress(&mut self, done: usize, total: usize, _: &str) -> Result<(), Halt> {
        if self.teller.is_stopped() {
            return Err(Halt::Cancelled);
        }
        self.teller.tell(Told::Done(done, total));
        Ok(())
    }
}

/// The part of a code that says the language, whatever the country.
pub fn main_language(code: &str) -> &str {
    code.split('-').next().unwrap_or_default()
}

/// What of a file of games was not read, which would be missing from a copy.
pub fn losses(report: &ParseReport) -> impl Iterator<Item = &ParseIssue> {
    let is_loss = |issue: &&ParseIssue| {
        issue.severity == sigil_chess::core::fen::Severity::Error
            || issue.code == "pgn.unparsed_token"
    };
    report.issues.iter().filter(is_loss)
}

/// Does something with each comment of a game, those of the variations too.
fn each_comment(game: &mut Game, act: &mut impl FnMut(&mut String)) {
    fn visit(line: &mut [Move], act: &mut impl FnMut(&mut String)) {
        for mv in line {
            act(&mut mv.comment_before);
            act(&mut mv.comment_after);
            for variation in &mut mv.variations {
                visit(variation, act);
            }
        }
    }
    act(&mut game.comment_before);
    act(&mut game.comment_after);
    visit(&mut game.moves, act);
}

/// Translates, and tells how it goes. One that is cancelled ends in silence.
pub fn translate(order: &Order, home: &Home, teller: &Teller<Told>) {
    match run(order, home, teller) {
        Ok(translated) => teller.tell(Told::Ended(Ok(Box::new(translated)))),
        Err(Halt::Failed(reason)) => teller.tell(Told::Ended(Err(reason))),
        Err(Halt::Cancelled) => {}
    }
}

fn run(order: &Order, home: &Home, teller: &Teller<Told>) -> Result<Translated, Halt> {
    let Order { source, target, provider, .. } = order;
    let (config, no_config) = home.config();
    let (glossary, no_glossary) = home.glossary();
    // What one service said is not to pass for what another would.
    let kept =
        if provider.id == "google" { target.clone() } else { format!("{target}@{}", provider.id) };
    std::fs::create_dir_all(&home.0).map_err(|error| Halt::Failed(explain(&home.0, error)))?;
    let memory = home.0.join("translation_cache.sqlite3");
    let memory = Memory::open(&memory, source, &kept).map_err(failed)?;
    let mut desk = Desk { service: Service::new(&config, order), memory, teller };

    // Notation that is not said to be of a language is read as English.
    let is_auto = main_language(source) == AUTO;
    let from = if is_auto { "en" } else { main_language(source) };
    let options = Options {
        glossary,
        source: from.into(),
        target: main_language(target).into(),
        max_batch_chars: batch(provider),
        max_consecutive_failures: MOST_DEAD,
    };
    let (product, outcome, unit) = match &order.work {
        Work::Book(chapters) => {
            let language = if is_auto { "" } else { from };
            let (chapters, outcome) =
                book(chapters, language, order.converts, &options, &mut desk)?;
            (Product::Book(chapters), outcome, "Blocos")
        }
        Work::Games(data) => {
            let (text, outcome) = games(data, &options, &mut desk)?;
            (Product::Games(text), outcome, "Comentários")
        }
    };
    let Outcome { translations, report, aborted } = outcome;
    let written =
        service::qa_report(&report.to_value(), &json!(translations), source, target, unit);
    // The last failures are of what was never sent.
    let was_sent = |reason: &&String| !reason.starts_with("não enviado");
    let reason = report.failures.iter().rev().map(|(_, reason)| reason).find(was_sent).cloned();
    let stopped = aborted.map(|aborted| reason.unwrap_or(aborted));
    let problems = [no_config, no_glossary].into_iter().flatten().collect();
    Ok(Translated { product, report, written, stopped, problems })
}

type Chapters = Vec<(String, String)>;

/// The chapters that change, unless the service stopped answering: half a book
/// in each language is no use, and the memory has what was done.
fn book(
    chapters: &Chapters,
    language: &str,
    converts: bool,
    options: &Options,
    desk: &mut Desk,
) -> Result<(Chapters, Outcome), Halt> {
    let documents: Vec<Document> =
        chapters.iter().map(|(_, text)| Document::new(text, language)).collect();
    let units = documents.iter().flat_map(|document| &document.units);
    let units = units.map(|unit| {
        let kinds = unit.tokens.iter().map(|token| token.kind().to_string());
        (unit.protected.clone(), kinds.collect())
    });
    let outcome = translate_units(units.collect(), options, desk)?;
    if outcome.aborted.is_some() {
        return Ok((Vec::new(), outcome));
    }
    let rendering = Rendering {
        source: &options.source,
        target: &options.target,
        convert: converts,
        set_language: outcome.report.translated + outcome.report.cached > 0,
    };
    let mut changed = Vec::new();
    for ((path, text), document) in chapters.iter().zip(&documents) {
        let units = document.units.iter();
        let translated: Vec<Option<String>> =
            units.map(|unit| outcome.translations.get(&unit.protected).cloned()).collect();
        let new = document.render(&translated, rendering).map_err(failed)?;
        if new != *text {
            changed.push((path.clone(), new));
        }
    }
    Ok((changed, outcome))
}

/// The games with what could be translated of their comments.
fn games(data: &[u8], options: &Options, desk: &mut Desk) -> Result<(String, Outcome), Halt> {
    let mut games = read_pgn_bytes(data, "").games;
    let mut comments = Vec::new();
    for game in &mut games {
        each_comment(game, &mut |comment| {
            if !comment.is_empty() {
                comments.push(comment.clone());
            }
        });
    }
    let outcome = translate_comments(&comments, options, desk)?;
    for game in &mut games {
        each_comment(game, &mut |comment| {
            if let Some(translated) = outcome.translations.get(comment) {
                comment.clone_from(translated);
            }
        });
    }
    let games: Vec<String> = games.iter().map(|game| game_to_pgn(game, 80)).collect();
    Ok((games.join("\n"), outcome))
}

#[cfg(test)]
#[path = "../../tests/window/ollama.rs"]
mod ollama;

#[cfg(test)]
mod tests {
    use eframe::egui::Context;

    use super::super::core::{Job, News};
    use super::ollama::Ollama;
    use super::*;

    fn home(ollama: &Ollama) -> Home {
        Home(ollama.folder.clone())
    }

    fn order(work: Work) -> Order {
        let provider = Provider { id: "ollama".into(), model: "teste".into() };
        Order { source: "en".into(), target: "pt".into(), converts: true, provider, work }
    }

    /// What it ends in, and how many texts it told of.
    fn go(order: Order, home: &Home) -> (Result<Box<Translated>, String>, usize) {
        let home = home.clone();
        let job = Job::start(&Context::default(), move |teller| translate(&order, &home, teller));
        let mut told = 0;
        loop {
            match job.news() {
                News::Some(Told::Ended(ended)) => return (ended, told),
                News::Some(Told::Done(done, _)) => told = done,
                News::Some(Told::Waits(..)) => {}
                News::Waiting => std::thread::sleep(std::time::Duration::from_millis(2)),
                News::Done => panic!("it ended in silence"),
            }
        }
    }

    const CHAPTER: &str = "<html lang=\"en\"><body><h1>The end</h1>\
        <p>White plays <b>Nf3</b> &amp; wins.</p><p>1. Nf3</p></body></html>";

    fn chapter() -> Work {
        Work::Book(vec![("a.xhtml".into(), CHAPTER.into()), ("b.xhtml".into(), "<p/>".into())])
    }

    #[test]
    fn a_book_is_translated_once_and_then_from_memory() {
        let fake = Ollama::new("tradutor-livro", 2);
        for (translated, cached) in [(2, 0), (0, 2)] {
            let (done, told) = go(order(chapter()), &home(&fake));
            let done = done.unwrap();
            assert_eq!((done.report.translated, done.report.cached, told), (translated, cached, 2));
            assert!(done.took_effect() && done.problems.is_empty(), "{:?}", done.problems);
            let Product::Book(chapters) = done.product else { panic!() };
            let [(path, text)] = chapters.as_slice() else { panic!("{chapters:?}") };
            assert_eq!(path, "a.xhtml");
            assert!(text.contains("<h1>PT The end</h1>"), "{text}");
            assert!(text.contains("PT White plays <b>Cf3</b> &amp; wins."), "{text}");
            assert!(text.contains("<p>1. Cf3</p>") && text.contains("lang=\"pt\""), "{text}");
        }
    }

    #[test]
    fn a_service_that_stops_leaves_the_book_alone_and_says_why() {
        let fake = Ollama::new("tradutor-parado", 0);
        let (done, _) = go(order(Work::Book(vec![("a".into(), CHAPTER.into())])), &home(&fake));
        let done = done.unwrap();
        // Two texts are not three requests in a row: it goes on to the end.
        assert_eq!((done.report.failures.len(), done.stopped.as_deref()), (2, None));
        assert!(!done.took_effect());
        let many: String =
            (0..5).map(|index| format!("<p>Text number {index} of it</p>")).collect();
        let (done, _) = go(order(Work::Book(vec![("a".into(), many)])), &home(&fake));
        let done = done.unwrap();
        assert!(done.stopped.as_ref().unwrap().contains("cansou"), "{:?}", done.stopped);
        assert!(matches!(&done.product, Product::Book(chapters) if chapters.is_empty()));
        assert!(done.written.contains("EXECUÇÃO ABORTADA"), "{}", done.written);
    }

    #[test]
    fn the_comments_of_games_are_translated_in_every_variation() {
        let fake = Ollama::new("tradutor-pgn", 9);
        let pgn = "[White \"Ana\"]\n\n{Start} 1. e4 {Good move} e5 (1... c5 {Sharp Nf3}) *\n\n\
                   [White \"Bia\"]\n\n1. d4 {Good move} *\n";
        let (done, told) = go(order(Work::Games(Arc::new(pgn.into()))), &home(&fake));
        let done = done.unwrap();
        // The same comment in two games is asked for once.
        assert_eq!((done.report.translated, told), (3, 3));
        let Product::Games(text) = &done.product else { panic!() };
        let again = read_pgn_bytes(text.as_bytes(), "").games;
        assert_eq!(again.len(), 2);
        assert_eq!(again[0].comment_before, "PT Start");
        assert_eq!(again[1].moves[0].comment_after, "PT Good move");
        // A file of games has its notation in English, whatever the language.
        assert_eq!(again[0].moves[1].variations[0][0].comment_after, "PT Sharp Nf3");
    }

    #[test]
    fn settings_that_cannot_be_read_are_told_of_and_left_alone() {
        let fake = Ollama::new("tradutor-ajustes", 9);
        for name in ["translator.json", "glossary.txt"] {
            std::fs::write(fake.folder.join(name), "[quebrado").unwrap();
        }
        let offer = offer(&home(&fake));
        assert!(offer.problem.unwrap().contains("translator.json"));
        assert_eq!(offer.providers[0].id, "google");
        let (rules, problem) = home(&fake).glossary();
        assert!(!rules.is_empty() && problem.unwrap().contains("glossary.txt"));
        let kept = std::fs::read_to_string(fake.folder.join("glossary.txt")).unwrap();
        assert_eq!(kept, "[quebrado");
    }

    #[test]
    fn the_services_are_the_ones_that_can_be_used() {
        let fake = Ollama::new("tradutor-oferta", 0);
        let found = offer(&home(&fake));
        let ids: Vec<&str> = found.providers.iter().map(|it| it.id.as_str()).collect();
        assert_eq!((ids, found.preferred.as_str()), (vec!["google", "ollama"], "ollama"));
        assert_eq!(found.providers[1].model, "teste");
    }

    #[test]
    fn what_was_not_read_of_a_file_is_a_loss() {
        let report = read_pgn_bytes(b"1. e4 e5 Zz9 2. Nf3 *", "");
        assert_eq!(losses(&report).count() > 0, !report.lossless());
        assert_eq!(losses(&read_pgn_bytes(b"1. e4 e5 *", "")).count(), 0);
    }
}
