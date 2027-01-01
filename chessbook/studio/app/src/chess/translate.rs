//! The book, or a file of games, in another language: the question and what
//! comes of it.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use eframe::egui::{Context, Grid, ProgressBar, TextEdit, Ui};
use serde::{Deserialize, Serialize};
use sigil_chess::core::pgn::read_pgn_bytes;
use sigil_chess::core::san::PIECE_LETTERS;
use sigil_chess::translate::language::{declare, from_script};
use sigil_chess::translate::notation::convert_notation;
use sigil_chess::translate::service::{LANGUAGE_NAMES, language_name};
use studio_book::Book;

use super::core::{Job, News};
use super::export::write_whole;
use super::marks::Chapters;
use super::settings::{check, choose, row};
use super::terms::Terms;
use super::translator::{
    AUTO, Home, Offer, Order, Product, Provider, Told, Translated, Work, losses, main_language,
    offer, translate,
};
use crate::dialogs::{Dialog, Opened};
use crate::lang::Words;
use crate::{Ask, Question, Studio};

/// Chapters enough to tell the alphabet a book is written in.
const SNIFFED: usize = 20;

/// What was asked for the last time.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Wishes {
    source: String,
    pub target: String,
    provider: String,
}

/// What was found in a file of games.
struct Read {
    count: usize,
    /// What could not be read, and so would be missing.
    lost: Vec<String>,
}

enum Subject {
    Book {
        chapters: Vec<String>,
        chosen: Vec<String>,
        is_only_chosen: bool,
        /// The language the book says and the one its letters say, when they are
        /// not the same.
        doubt: Option<(String, &'static str)>,
    },
    Games {
        path: PathBuf,
        data: Arc<Vec<u8>>,
        reading: Option<Job<Read>>,
        read: Option<Read>,
    },
}

/// A translation that was being asked for when the user went to the glossary.
pub struct Paused {
    subject: Subject,
    wishes: Wishes,
    converts: bool,
}

pub struct Translate {
    /// It is gone once the user goes to the glossary.
    subject: Subject,
    home: Home,
    wishes: Wishes,
    converts: bool,
    asking: Option<Job<Offer>>,
    offer: Option<Offer>,
    job: Option<Job<Told>>,
    done: (usize, usize),
    waits: Option<(f64, String)>,
    opens: bool,
    /// How far it is, when a list of the automation has it done and there is
    /// nobody to ask.
    alone: Option<Alone>,
}

#[derive(Clone, Copy, PartialEq)]
enum Alone {
    Waits,
    Begun,
    Over,
}

/// A language as the user reads it.
fn name_of(words: &Words, code: &str) -> String {
    words.get(&language_name(code)).to_string()
}

fn label(words: &Words, provider: &Provider) -> String {
    match provider.id.as_str() {
        "ollama" => words.with("Ollama, on this computer (%1)", &provider.model),
        "deepl" => words.get("DeepL, with your key").into(),
        "google-cloud" => words.get("Google Cloud Translation, with your key").into(),
        _ => words.get("Google Translate, free and without a key").into(),
    }
}

/// A field for the code of a language, and the names of the usual ones.
fn language_field(ui: &mut Ui, words: &Words, name: &str, code: &mut String, has_auto: bool) {
    row(ui, words, name, |ui| {
        ui.horizontal(|ui| {
            let field = ui.add(TextEdit::singleline(code).desired_width(70.0));
            let known = LANGUAGE_NAMES.iter().copied();
            // Two codes there are for the same.
            let known = known.filter(|(code, _)| !matches!(*code, AUTO | "pt-br" | "no"));
            let auto = has_auto.then_some((AUTO, "Let the service guess"));
            choose(ui, words, name, code, known.chain(auto)).accessible_name(words.get(name));
            field
        })
        .inner
    });
}

impl Translate {
    fn new(ctx: &Context, subject: Subject, home: Home, wishes: Wishes) -> Translate {
        let asked = home.clone();
        Translate {
            subject,
            home,
            wishes,
            converts: true,
            asking: Some(Job::start(ctx, move |teller| teller.tell(offer(&asked)))),
            offer: None,
            job: None,
            done: (0, 0),
            waits: None,
            opens: false,
            alone: None,
        }
    }

    /// The languages, when both have letters of their own for the pieces.
    fn notations(&self) -> Option<(&'static str, &'static str)> {
        let own = |code: &str| {
            let code = main_language(code.trim()).to_lowercase();
            PIECE_LETTERS.iter().map(|(known, _)| *known).find(|known| *known == code)
        };
        let pair = (own(&self.wishes.source)?, own(&self.wishes.target)?);
        (pair.0 != pair.1 && matches!(self.subject, Subject::Book { .. })).then_some(pair)
    }

    fn provider(&self) -> Option<&Provider> {
        let providers = &self.offer.as_ref()?.providers;
        let present = providers.iter().find(|it| it.id == self.wishes.provider);
        present.or(providers.first())
    }

    fn progress(&self, ui: &mut Ui, words: &Words) {
        let (done, total) = self.done;
        if total == 0 {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(words.get("Preparing the translation..."));
            });
        } else {
            let text = words.with("%1 of %2...", &done.to_string());
            let text = text.replace("%2", &total.to_string());
            ui.add(ProgressBar::new(done as f32 / total as f32).text(text));
        }
        if let Some((left, reason)) = &self.waits {
            let said = if reason == "HTTP 429" {
                words.get("The service asked to wait. It is asked again in %1 s.").to_string()
            } else {
                let said = "The service did not answer (%2). It is asked again in %1 s.";
                words.get(said).replace("%2", reason)
            };
            ui.label(said.replace("%1", &format!("{:.0}", left.ceil())));
        }
        ui.weak(words.get(
            "Cancel changes nothing. What was translated until then is kept, and is not asked \
             for again the next time.",
        ));
    }

    fn about(&mut self, ui: &mut Ui, words: &Words) {
        match &mut self.subject {
            Subject::Book { chapters, chosen, is_only_chosen, doubt } => {
                ui.label(words.get(
                    "Translates the prose of the book. The moves, the diagrams, the names of the \
                     players and the code stay as they are.",
                ));
                if let Some((said, seen)) = doubt {
                    let text = "The book says its language is %1, but it is written in the \
                                letters of %2.";
                    let text = words.with(text, &name_of(words, said));
                    let text = text.replace("%2", &name_of(words, seen));
                    ui.colored_label(ui.visuals().warn_fg_color, text);
                }
                if !chosen.is_empty() && chosen.len() < chapters.len() {
                    let text =
                        words.with("Only the selected chapters (%1)", &chosen.len().to_string());
                    ui.checkbox(is_only_chosen, text);
                }
            }
            Subject::Games { path, read, .. } => {
                ui.label(words.get(
                    "Translates the comments of the games into another file. The moves stay as \
                     they are, in English notation.",
                ));
                let name = path.file_name().unwrap_or_default().to_string_lossy();
                ui.horizontal(|ui| {
                    ui.weak(&*name);
                    match read {
                        Some(read) => ui.weak(words.with("Games: %1", &read.count.to_string())),
                        None => ui.spinner(),
                    };
                });
                if let Some(Read { lost, .. }) = read
                    && let Some(first) = lost.first()
                {
                    let text = "%1 part(s) of the file could not be read, and will not be in the \
                                translated one. The first: %2";
                    let text =
                        words.with(text, &lost.len().to_string()).replace("%2", &words.told(first));
                    ui.colored_label(ui.visuals().warn_fg_color, text);
                }
            }
        }
    }

    fn form(&mut self, ui: &mut Ui, words: &Words) {
        self.about(ui, words);
        ui.add_space(6.0);
        let notations = self.notations();
        let provider = self.provider().cloned();
        let (wishes, offer) = (&mut self.wishes, &self.offer);
        Grid::new("translation").num_columns(2).show(ui, |ui| {
            language_field(ui, words, "Translate from:", &mut wishes.source, true);
            language_field(ui, words, "Translate into:", &mut wishes.target, false);
            row(ui, words, "Service:", |ui| match offer {
                Some(offer) => {
                    let names = offer.providers.iter();
                    let names: Vec<_> =
                        names.map(|it| (it.id.as_str(), label(words, it))).collect();
                    let names = names.iter().map(|(id, name)| (*id, name.as_str()));
                    choose(ui, words, "service", &mut wishes.provider, names)
                }
                None => ui.spinner(),
            });
        });
        if main_language(wishes.source.trim()) == AUTO {
            ui.weak(
                words.get("In a short text, such as a comment, the service often guesses wrong."),
            );
        }
        if let Some((from, into)) = notations {
            let text = "Change the letters of the pieces in the prose (%1 to %2)";
            let text = words.with(text, &convert_notation("Nf3", "en", from));
            let text = text.replace("%2", &convert_notation("Nf3", "en", into));
            check(ui, words, true, &mut self.converts, &text).on_hover_text(words.get(
                "The moves of the games do not change here: their letters are chosen in Book Style.",
            ));
        }
        if provider.is_some_and(|it| it.id != "ollama") {
            ui.weak(words.get("The text is sent to this service over the internet."));
        }
        if let Some(problem) = self.offer.as_ref().and_then(|offer| offer.problem.as_ref()) {
            let text = words.with("The settings of the services could not be read: %1", problem);
            ui.colored_label(ui.visuals().warn_fg_color, text);
        }
        self.opens |= ui
            .button(words.get("Keys and glossary"))
            .on_hover_text(
                words.get("Your own words for the translation, and the keys of the services."),
            )
            .clicked();
    }

    fn work(&self, book: Option<&Book>) -> Work {
        match &self.subject {
            Subject::Book { chapters, chosen, is_only_chosen, .. } => {
                let chapters = if *is_only_chosen { chosen } else { chapters };
                let text = |path: &String| Some((path.clone(), book?.text(path)?));
                Work::Book(chapters.iter().filter_map(text).collect())
            }
            Subject::Games { data, .. } => Work::Games(data.clone()),
        }
    }
}

/// What a run did, for the user to read.
fn account(words: &Words, done: &Translated, report: &str) -> String {
    let counts = &done.report;
    let said = "Different texts: %1. Translated now: %2, from memory: %3, left as they were: %4, \
                to be checked: %5.";
    let mut lines = vec![
        words
            .with(said, &counts.total.to_string())
            .replace("%2", &counts.translated.to_string())
            .replace("%3", &counts.cached.to_string())
            .replace("%4", &counts.failures.len().to_string())
            .replace("%5", &counts.warnings.len().to_string()),
    ];
    if counts.skipped > 0 {
        let said = "Not in the letters of the language they are translated from, and left as they \
                    were: %1.";
        lines.push(words.with(said, &counts.skipped.to_string()));
    }
    let mut reasons: BTreeMap<&str, usize> = BTreeMap::new();
    for (_, reason) in &counts.failures {
        *reasons.entry(reason).or_default() += 1;
    }
    if let Some(reason) = &done.stopped {
        lines.push(words.with("The service stopped answering: %1", reason));
    } else if let Some((reason, _)) = reasons.into_iter().max_by_key(|(_, count)| *count) {
        lines.push(words.with("The most common reason: %1", reason));
    }
    let could_not = |problem: &String| words.with("These settings could not be read: %1", problem);
    lines.extend(done.problems.iter().map(could_not));
    lines.push(report.to_string());
    lines.join("\n\n")
}

/// Writes the report and says where it is.
fn write_report(words: &Words, path: &Path, text: &str) -> String {
    let name = path.display().to_string();
    let folder = path.parent().unwrap_or(Path::new(""));
    match std::fs::create_dir_all(folder).and_then(|()| std::fs::write(path, text)) {
        Ok(()) => words.with("What to check is in %1.", &name),
        Err(_) => words.with("Could not write %1.", &name),
    }
}

impl Translate {
    fn finish(&self, studio: &mut Studio, ctx: &Context, done: Translated) -> Result<(), String> {
        let is_alone = self.alone.is_some();
        if done.report.total == 0 {
            let said = "There is no prose to translate.";
            studio.say(said);
            return if is_alone { Ok(()) } else { Err(studio.words.get(said).into()) };
        }
        // A list is not to go on as if it were in the other language.
        if is_alone
            && done.stopped.is_none()
            && done.report.translated + done.report.cached == 0
            && let Some((_, reason)) = done.report.failures.first()
        {
            return Err(studio.words.with("Could not translate: %1", reason));
        }
        let target = &self.wishes.target;
        match (&done.product, &self.subject) {
            (Product::Book(changed), Subject::Book { chapters, chosen, is_only_chosen, .. }) => {
                if let Some(reason) = &done.stopped {
                    let said = "The service stopped answering, and the book was not changed: %1\n\
                                What was translated is kept, and is not asked for again the next \
                                time.";
                    return Err(studio.words.with(said, reason));
                }
                // Some chapters in Portuguese do not make a Portuguese book.
                let is_whole = !is_only_chosen || chosen.len() == chapters.len();
                studio.take_translation(
                    ctx,
                    changed,
                    (is_whole && done.took_effect()).then_some(target),
                );
                let name = studio.present_path();
                let name = name.file_stem().unwrap_or_default().to_string_lossy();
                let path = self.home.report(&name, target);
                let report = write_report(&studio.words, &path, &done.written);
                studio.say(if changed.is_empty() {
                    "There was nothing to change in the chapters."
                } else {
                    "Book translated in memory. Save it to keep the translation."
                });
                let count = studio.words.with("Chapters changed: %1", &changed.len().to_string());
                let text = account(&studio.words, &done, &report);
                let text = format!("{}\n\n{count}\n\n{text}", studio.status);
                if is_alone {
                    // The log has it.
                    studio.status = text.replace("\n\n", "\n");
                } else {
                    studio.question = Some(Question::Notice(text));
                }
            }
            (Product::Games(text), Subject::Games { path, .. }) => {
                // A copy with nothing translated in it is no use.
                if done.report.translated + done.report.cached == 0
                    && let Some(reason) = &done.stopped
                {
                    return Err(studio.words.with("Could not translate: %1", reason));
                }
                let stem = path.file_stem().unwrap_or_default().to_string_lossy();
                let present = path.with_file_name(format!("{stem}_{target}.pgn"));
                let place = (studio.ask)(&studio.words, Ask::Export(&present)).pop();
                let words = &studio.words;
                let Some(place) = place else {
                    let said = "Nothing was saved. What was translated is kept: translate again to \
                                choose where to save it.";
                    return Err(words.get(said).into());
                };
                let name = place.display().to_string();
                write_whole(&place, text.as_bytes())
                    .map_err(|_| words.with("Could not write %1.", &name))?;
                let report = write_report(words, &place.with_extension("qa.txt"), &done.written);
                let said = words.with("Translated games saved to %1.", &name);
                let text = account(words, &done, &report);
                studio.question = Some(Question::Notice(format!("{said}\n\n{text}")));
                studio.status = said;
            }
            _ => {}
        }
        Ok(())
    }

    /// Takes what was being found out beside the window.
    fn learn(&mut self, words: &Words) -> Result<(), String> {
        if let Some(job) = &self.asking {
            match job.news() {
                News::Waiting => {}
                News::Some(offer) => {
                    self.asking = None;
                    let has = |id: &str| offer.providers.iter().any(|it| it.id == id);
                    if self.alone.is_some() {
                        self.mind_service(words, &offer)?;
                    }
                    if !has(&self.wishes.provider) {
                        let usual = offer.providers.first().map(|it| it.id.clone());
                        let own = Some(offer.preferred.clone()).filter(|id| has(id));
                        self.wishes.provider = own.or(usual).unwrap_or_default();
                    }
                    self.offer = Some(offer);
                }
                News::Done => self.asking = None,
            }
        }
        if let Subject::Games { reading, read, .. } = &mut self.subject
            && let Some(job) = reading
        {
            match job.news() {
                News::Waiting => {}
                News::Some(found) => (*reading, *read) = (None, Some(found)),
                News::Done => (*reading, *read) = (None, Some(Read { count: 0, lost: Vec::new() })),
            }
        }
        Ok(())
    }

    /// Sees that the service is the one that was asked for. With nobody to look,
    /// the book is not to go to another one instead.
    fn mind_service(&mut self, words: &Words, offer: &Offer) -> Result<(), String> {
        if let Some(problem) = &offer.problem {
            let said = "The settings of the services could not be read: %1";
            return Err(words.with(said, problem));
        }
        if self.wishes.provider.is_empty() {
            self.wishes.provider.clone_from(&offer.preferred);
        }
        let wanted = &self.wishes.provider;
        if offer.providers.iter().any(|it| it.id == *wanted) {
            return Ok(());
        }
        let there: Vec<&str> = offer.providers.iter().map(|it| it.id.as_str()).collect();
        let said = "The service %1 cannot be used now. These can: %2";
        Err(words.with(said, wanted).replace("%2", &there.join(", ")))
    }

    /// Takes the news of the translation, and says whether it is over.
    fn go_on(&mut self, studio: &mut Studio, ctx: &Context) -> Result<bool, String> {
        self.learn(&studio.words)?;
        while let Some(job) = &self.job {
            let ended = match job.news() {
                News::Waiting => break,
                News::Some(Told::Done(done, total)) => {
                    (self.done, self.waits) = ((done, total), None);
                    continue;
                }
                News::Some(Told::Waits(left, reason)) => {
                    self.waits = Some((left, reason));
                    continue;
                }
                News::Some(Told::Ended(ended)) => ended,
                News::Done => Err(String::new()),
            };
            self.job = None;
            let explain = |reason: String| studio.words.with("Could not translate: %1", &reason);
            let done = ended.map_err(explain)?;
            return self.finish(studio, ctx, *done).map(|()| true);
        }
        Ok(false)
    }
}

impl Dialog for Translate {
    fn title(&self) -> &'static str {
        match self.subject {
            Subject::Book { .. } => "Translate Book",
            Subject::Games { .. } => "Translate PGN",
        }
    }

    fn accept_label(&self) -> Option<&'static str> {
        Some("Translate")
    }

    fn can_accept(&self) -> bool {
        let has_games = match &self.subject {
            Subject::Book { .. } => true,
            Subject::Games { read, .. } => read.as_ref().is_some_and(|read| read.count > 0),
        };
        let Wishes { source, target, .. } = &self.wishes;
        let has_languages = !source.trim().is_empty() && !target.trim().is_empty();
        has_games && has_languages && self.job.is_none() && self.provider().is_some()
    }

    fn wants_to_be_accepted(&mut self) -> bool {
        match self.alone {
            Some(Alone::Waits) => self.can_accept(),
            Some(Alone::Over) => true,
            Some(Alone::Begun) | None => false,
        }
    }

    fn goes_on(&self) -> bool {
        self.job.is_some()
    }

    fn width(&self) -> f32 {
        560.0
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        if self.job.is_some() || self.alone.is_some() {
            self.progress(ui, words);
        } else {
            self.form(ui, words);
        }
    }

    fn follow_up(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        if self.alone == Some(Alone::Over) {
            return Ok(());
        }
        if std::mem::take(&mut self.opens) {
            let gone = Subject::Games {
                path: PathBuf::new(),
                data: Arc::default(),
                reading: None,
                read: None,
            };
            let paused = Paused {
                subject: std::mem::replace(&mut self.subject, gone),
                wishes: std::mem::take(&mut self.wishes),
                converts: self.converts,
            };
            let scope = main_language(paused.wishes.target.trim()).to_lowercase();
            let terms = Terms::new(self.home.clone(), &scope, Some(paused));
            studio.dialog = Some(Opened::new(terms));
            return Ok(());
        }
        let done = self.go_on(studio, ctx);
        if self.alone.is_none() {
            return done.map(|_| ());
        }
        if done != Ok(false) {
            self.alone = Some(Alone::Over);
            studio.chess.translated = Some(done.map(|_| ()));
        }
        Ok(())
    }

    fn accept(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        if self.alone == Some(Alone::Over) {
            return Ok(());
        }
        let converts = self.converts && self.notations().is_some();
        let Some(provider) = self.provider().cloned() else { return Ok(()) };
        let Wishes { source, target, .. } = &mut self.wishes;
        for code in [&mut *source, &mut *target] {
            *code = code.trim().to_lowercase();
        }
        if source == target {
            return Err(studio.words.get("Choose two different languages.").into());
        }
        let (source, target) = (source.clone(), target.clone());
        if self.alone.is_some() {
            self.alone = Some(Alone::Begun);
        } else {
            studio.chess.wishes = self.wishes.clone();
        }
        let work = self.work(studio.book());
        let (order, home) = (Order { source, target, converts, provider, work }, self.home.clone());
        (self.done, self.waits) = ((0, 0), None);
        self.job = Some(Job::start(ctx, move |teller| translate(&order, &home, teller)));
        Ok(())
    }
}

impl Studio {
    /// Puts the translated chapters in the book, each as a change that can be
    /// undone, and has the book say it is in `language`, if it said any.
    fn take_translation(
        &mut self,
        ctx: &Context,
        chapters: &[(String, String)],
        language: Option<&String>,
    ) {
        self.rewrite_chapters(ctx, chapters);
        let Some(open) = &mut self.open else { return };
        let (Some(language), Some(opf)) = (language, open.book.opf().map(str::to_string)) else {
            return;
        };
        let new = open.book.text(&opf).and_then(|text| declare(&text, language));
        if let Some(new) = new {
            open.rewrite(&opf, &new);
            open.settle(ctx.input(|input| input.time));
        }
    }

    /// The open book as something to translate, and how it probably is to be.
    fn book_to_translate(&self) -> Option<(Subject, Wishes)> {
        let open = self.open.as_ref()?;
        let book = &open.book;
        let found = Chapters::of(open);
        let is_only_chosen = found.is_choice();
        let Chapters { all: chapters, selected: chosen } = found;
        if chapters.is_empty() {
            return None;
        }
        let texts: Vec<String> =
            chapters.iter().take(SNIFFED).filter_map(|path| book.text(path)).collect();
        let seen = from_script(&texts);
        let said = book.metadata().unwrap_or_default().into_iter();
        let said = said.into_iter().find(|entry| entry.name == "dc:language");
        let said = said.map_or(String::new(), |entry| entry.value.trim().to_lowercase());
        let is_doubtful = !seen.is_empty() && !said.is_empty() && main_language(&said) != seen;
        let mut wishes = self.chess.wishes.clone();
        let own = [seen, &said, &wishes.source, "en"].into_iter().find(|code| !code.is_empty());
        wishes.source = own.unwrap_or_default().to_string();
        if wishes.target.is_empty() {
            wishes.target = "pt".into();
        }
        let doubt = is_doubtful.then_some((said, seen));
        Some((Subject::Book { chapters, chosen, is_only_chosen, doubt }, wishes))
    }

    pub(crate) fn translate_book(&mut self, ctx: &Context) {
        match self.book_to_translate() {
            Some((subject, wishes)) => self.open_translation(ctx, subject, wishes),
            None => self.say("There is no prose to translate."),
        }
    }

    /// Translates the book for a list of the automation, which says from what
    /// into what, and may say by which service. Without it, it is as the last
    /// time in the window. Whether there is something to wait for.
    pub(crate) fn translate_alone(&mut self, ctx: &Context, how: &str) -> Result<bool, String> {
        let Some((subject, mut wishes)) = self.book_to_translate() else {
            self.say("There is no prose to translate.");
            return Ok(false);
        };
        let how = how.to_lowercase();
        let said: Vec<&str> = how.split_whitespace().collect();
        let is_code = |code: &str| code.chars().all(|it| it.is_ascii_alphanumeric() || it == '-');
        match said.as_slice() {
            [] if !self.chess.wishes.target.is_empty() => {}
            [source, target, service @ ..]
                if service.len() < 2 && is_code(source) && is_code(target) && *target != AUTO =>
            {
                (wishes.source, wishes.target) = (source.to_string(), target.to_string());
                if let [service] = service {
                    wishes.provider = service.to_string();
                }
            }
            _ => {
                let said = "Say from which language into which, as in: %1";
                return Err(self.words.with(said, "ChessTranslateBook en pt"));
            }
        }
        if wishes.source == wishes.target {
            return Err(self.words.get("Choose two different languages.").into());
        }
        self.chess.translated = None;
        let dialog = Translate::new(ctx, subject, self.chess.home.clone(), wishes);
        self.dialog = Some(Opened::new(Translate { alone: Some(Alone::Waits), ..dialog }));
        Ok(true)
    }

    pub(crate) fn translate_games(&mut self, ctx: &Context) {
        let Some(path) = (self.ask)(&self.words, Ask::Pgn).pop() else { return };
        let data = match std::fs::read(&path) {
            Ok(data) => Arc::new(data),
            Err(error) => {
                let said = self.words.with("Could not read %1.", &path.display().to_string());
                self.question = Some(Question::Notice(format!("{said}\n{error}")));
                return;
            }
        };
        let own = data.clone();
        let reading = Job::start(ctx, move |teller| {
            let report = read_pgn_bytes(&own, "");
            let lost = losses(&report).map(|issue| issue.message.clone()).collect();
            teller.tell(Read { count: report.games.len(), lost });
        });
        let mut wishes = self.chess.wishes.clone();
        if wishes.source.is_empty() {
            wishes.source = "en".into();
        }
        if wishes.target.is_empty() {
            wishes.target = "pt".into();
        }
        let subject = Subject::Games { path, data, reading: Some(reading), read: None };
        self.open_translation(ctx, subject, wishes);
    }

    /// Asks again what was being asked, with the services there are now.
    pub(crate) fn go_on_translating(&mut self, ctx: &Context, paused: Paused) {
        let Paused { subject, wishes, converts } = paused;
        let dialog = Translate::new(ctx, subject, self.chess.home.clone(), wishes);
        self.dialog = Some(Opened::new(Translate { converts, ..dialog }));
    }

    fn open_translation(&mut self, ctx: &Context, subject: Subject, wishes: Wishes) {
        let home = self.chess.home.clone();
        self.dialog = Some(Opened::new(Translate::new(ctx, subject, home, wishes)));
    }
}
