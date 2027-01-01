//! One run over many texts: what is sent together, what is asked again, and
//! what stays in the original language.
//!
//! The service, the memory and the progress bar are the caller's ([`Host`]).
//! A text the service cannot translate, or gives back damaged, is left as it
//! was and reported: one bad sentence does not stop a book. A run of requests
//! with no answer at all does, because then the trouble is the connection.

use indexmap::{IndexMap, IndexSet};

use super::comment::{
    BATCH_SEPARATOR, batch_groups, collapse, protect_chess_text, split_batch, split_long_text,
};
use super::document::markup_problem;
use super::glossary::{Kind, Rule, apply_rules, matching, rules_for};
use super::notation::{has_prose, in_source_script};
use super::qa::quality_warnings;
use super::sentinel;
use crate::json::{Value, json};
use crate::pystr;

/// What a service said: a translation, or why there is none.
pub type Answer = Result<String, String>;

/// The caller's side of a run. An error of its own, such as the user pressing
/// Cancel, ends the run and comes out of it untouched.
pub trait Host {
    type Error;

    fn translate(&mut self, text: &str) -> Result<Answer, Self::Error>;
    /// The translation the memory has for a text.
    fn recall(&mut self, original: &str) -> Result<Option<String>, Self::Error>;
    fn store(&mut self, original: &str, translation: &str) -> Result<(), Self::Error>;
    /// Called once per text, as it is settled.
    fn progress(&mut self, done: usize, total: usize, original: &str) -> Result<(), Self::Error>;
}

pub struct Options {
    pub glossary: Vec<Rule>,
    /// Empty when the caller does not know it, as `target`.
    pub source: String,
    pub target: String,
    /// Zero sends one text per request, whole.
    pub max_batch_chars: usize,
    /// Requests in a row without an answer that end the run.
    pub max_consecutive_failures: usize,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    pub total: usize,
    pub cached: usize,
    pub translated: usize,
    pub cleaned_empty: usize,
    pub requests: usize,
    pub misaligned_batches: usize,
    pub skipped: usize,
    /// Each text left in the original language, and why.
    pub failures: Vec<(String, String)>,
    pub warnings: IndexMap<String, Vec<String>>,
    pub aborted: bool,
}

impl Report {
    pub fn to_value(&self) -> Value {
        let failures: Value = self
            .failures
            .iter()
            .map(|(text, reason)| json!({"text": text, "reason": reason}))
            .collect();
        json!({
            "total": self.total,
            "cached": self.cached,
            "translated": self.translated,
            "cleaned_empty": self.cleaned_empty,
            "requests": self.requests,
            "misaligned_batches": self.misaligned_batches,
            "skipped": self.skipped,
            "failures": failures,
            "warnings": self.warnings,
            "aborted": self.aborted,
        })
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct Outcome {
    /// Original to translation; a text that failed is not in it.
    pub translations: IndexMap<String, String>,
    pub report: Report,
    /// Why the run stopped early, if it did.
    pub aborted: Option<String>,
}

impl Outcome {
    pub fn to_value(&self) -> Value {
        json!({
            "translations": self.translations,
            "report": self.report.to_value(),
            "aborted": self.aborted,
        })
    }
}

/// Translates comments, with their notation hidden from the service.
pub fn translate_comments<H: Host>(
    texts: &[String],
    options: &Options,
    host: &mut H,
) -> Result<Outcome, H::Error> {
    let texts = texts.iter().filter(|text| !pystr::strip(text).is_empty());
    Run::new(options, host, Guard::Notation).translate(&texts.cloned().collect())
}

/// Translates the units of documents: what the service sees of each, and what
/// its sentinels stand for.
///
/// Units without prose are not sent, nor those outside the source language's
/// script, which are counted as skipped.
pub fn translate_units<H: Host>(
    units: Vec<(String, Vec<String>)>,
    options: &Options,
    host: &mut H,
) -> Result<Outcome, H::Error> {
    let mut skipped = 0;
    // The same words can stand under different markup in two places, and they
    // share one answer: it has to fit all of them.
    let mut markup: IndexMap<String, IndexSet<Vec<String>>> = IndexMap::new();
    for (text, kinds) in units {
        if !has_prose(&text) {
            continue;
        }
        if in_source_script(&text, &options.source) {
            markup.entry(text).or_default().insert(kinds);
        } else {
            skipped += 1;
        }
    }
    let texts = markup.keys().cloned().collect();
    let mut outcome = Run::new(options, host, Guard::Markup(markup)).translate(&texts)?;
    outcome.report.skipped = skipped;
    Ok(outcome)
}

/// How a text's protected parts are kept safe.
enum Guard {
    /// Notation is hidden here, and put back in the answer.
    Notation,
    /// The texts come with sentinels already, and so do their translations;
    /// what each one stands for says in which order they may be.
    Markup(IndexMap<String, IndexSet<Vec<String>>>),
}

impl Guard {
    fn protect(&self, text: String) -> (String, Vec<String>) {
        match self {
            Guard::Notation => protect_chess_text(&text),
            Guard::Markup(_) => (text, Vec::new()),
        }
    }

    /// The finished translation in a service's answer, or what is wrong with it.
    fn restore(&self, original: &str, answer: String, tokens: &[String]) -> Answer {
        if let Guard::Markup(_) = self {
            return self.check(original, &answer).map(|()| answer);
        }
        match sentinel::problem(&answer, tokens.len()) {
            Some(problem) => Err(problem),
            None => sentinel::restore(&answer, tokens, str::to_string).map_err(|e| e.message),
        }
    }

    /// Whether a finished translation can be used. One from the memory may
    /// have been made for other markup.
    fn check(&self, original: &str, translation: &str) -> Result<(), String> {
        let Guard::Markup(markup) = self else { return Ok(()) };
        for kinds in markup.get(original).into_iter().flatten() {
            let kinds: Vec<&str> = kinds.iter().map(String::as_str).collect();
            if let Some(problem) = markup_problem(translation, &kinds) {
                return Err(problem);
            }
        }
        Ok(())
    }
}

/// One text on its way through the service, possibly in pieces.
struct Entry {
    original: String,
    tokens: Vec<String>,
    answers: Vec<Option<String>>,
    settled: bool,
}

/// What one request carries of a text.
struct Piece {
    entry: usize,
    index: usize,
    text: String,
}

/// Why a run ends before its last text.
enum Stop<E> {
    /// The service stopped answering.
    Dead,
    Host(E),
}

impl<E> From<E> for Stop<E> {
    fn from(error: E) -> Stop<E> {
        Stop::Host(error)
    }
}

struct Run<'a, H> {
    options: &'a Options,
    host: &'a mut H,
    guard: Guard,
    automatic: Vec<Rule>,
    suggestions: Vec<Rule>,
    entries: Vec<Entry>,
    outcome: Outcome,
    done: usize,
    dead_requests: usize,
}

impl<'a, H: Host> Run<'a, H> {
    fn new(options: &'a Options, host: &'a mut H, guard: Guard) -> Run<'a, H> {
        Run {
            options,
            host,
            guard,
            automatic: rules(options, Kind::Automatic),
            suggestions: rules(options, Kind::Suggestion),
            entries: Vec::new(),
            outcome: Outcome::default(),
            done: 0,
            dead_requests: 0,
        }
    }

    fn translate(mut self, texts: &IndexSet<String>) -> Result<Outcome, H::Error> {
        self.outcome.report.total = texts.len();
        let pieces = self.prepare(texts)?;
        let sizes: Vec<usize> = pieces.iter().map(|piece| pystr::len(&piece.text)).collect();
        for group in batch_groups(&sizes, self.options.max_batch_chars) {
            let batch: Vec<&Piece> = group.into_iter().map(|index| &pieces[index]).collect();
            match self.send(&batch) {
                Ok(()) => {}
                Err(Stop::Dead) => {
                    self.abort()?;
                    break;
                }
                Err(Stop::Host(error)) => return Err(error),
            }
        }
        Ok(self.outcome)
    }

    /// Settles what needs no service, and cuts the rest into pieces to send.
    fn prepare(&mut self, texts: &IndexSet<String>) -> Result<Vec<Piece>, H::Error> {
        let cleanup = rules(self.options, Kind::Cleanup);
        let mut pieces = Vec::new();
        for original in texts {
            let cleaned = collapse(&apply_rules(original, &cleanup));
            let cleaned = pystr::strip(&cleaned);
            if cleaned.is_empty() {
                // Not stored: the rule may be gone tomorrow, the comment is not.
                self.outcome.report.cleaned_empty += 1;
                self.resolve(original, Some(String::new()))?;
            } else if !self.recall(original)? {
                let (protected, tokens) = self.guard.protect(cleaned.to_string());
                let entry = self.entries.len();
                let cut = split_long_text(&protected, self.options.max_batch_chars);
                self.entries.push(Entry {
                    original: original.clone(),
                    tokens,
                    answers: vec![None; cut.len()],
                    settled: false,
                });
                let cut = cut.into_iter().enumerate();
                pieces.extend(cut.map(|(index, text)| Piece { entry, index, text }));
            }
        }
        Ok(pieces)
    }

    /// Accounts for one text; without a translation it is left out.
    fn resolve(&mut self, original: &str, translation: Option<String>) -> Result<(), H::Error> {
        self.done += 1;
        if let Some(translation) = translation {
            let Options { source, target, .. } = self.options;
            let warnings =
                quality_warnings(original, &translation, source, target, &self.suggestions);
            if !warnings.is_empty() {
                self.outcome.report.warnings.insert(original.into(), warnings);
            }
            self.outcome.translations.insert(original.into(), translation);
        }
        self.host.progress(self.done, self.outcome.report.total, original)
    }

    /// Answers from the memory, unless what it holds cannot be used.
    fn recall(&mut self, original: &str) -> Result<bool, H::Error> {
        let known = self.host.recall(original)?;
        let Some(known) = known.filter(|known| {
            !pystr::strip(known).is_empty() && self.guard.check(original, known).is_ok()
        }) else {
            return Ok(false);
        };
        self.outcome.report.cached += 1;
        let known = self.renew(known);
        self.resolve(original, Some(known))?;
        Ok(true)
    }

    /// A translation from the memory with the rules written since then. The older
    /// ones are in it already, which is why none that could apply twice is used.
    fn renew(&self, known: String) -> String {
        // There may be thousands of them.
        let rules: Vec<Rule> = matching(&known, &self.automatic)
            .into_iter()
            .filter(|rule| matching(&rule.replacement, &self.automatic).is_empty())
            .cloned()
            .collect();
        if rules.is_empty() {
            return known;
        }
        let (protected, tokens) = self.guard.protect(known.clone());
        let renewed = self.guard.restore(&known, apply_rules(&protected, &rules), &tokens);
        renewed.unwrap_or(known)
    }

    fn fail(&mut self, entry: usize, reason: &str) -> Result<(), H::Error> {
        let entry = &mut self.entries[entry];
        if std::mem::replace(&mut entry.settled, true) {
            return Ok(());
        }
        let original = entry.original.clone();
        self.outcome.report.failures.push((original.clone(), reason.into()));
        self.resolve(&original, None)
    }

    /// Takes one piece's answer; the last one completes the text.
    fn deliver(&mut self, piece: &Piece, answer: &str) -> Result<(), H::Error> {
        let entry = &mut self.entries[piece.entry];
        entry.answers[piece.index] = Some(answer.into());
        if entry.settled {
            return Ok(());
        }
        let Some(answers) = entry.answers.iter().map(Option::as_deref).collect::<Option<Vec<_>>>()
        else {
            return Ok(());
        };
        let joined = apply_rules(&answers.join(" "), &self.automatic);
        match self.guard.restore(&entry.original, joined, &entry.tokens) {
            Err(problem) => self.fail(piece.entry, &problem),
            Ok(translation) => {
                entry.settled = true;
                let original = entry.original.clone();
                self.outcome.report.translated += 1;
                self.host.store(&original, &translation)?;
                self.resolve(&original, Some(translation))
            }
        }
    }

    /// Asks for `pieces` in one request; no answer fails all their texts.
    fn request(&mut self, pieces: &[&Piece]) -> Result<Option<String>, Stop<H::Error>> {
        self.outcome.report.requests += 1;
        let texts: Vec<&str> = pieces.iter().map(|piece| piece.text.as_str()).collect();
        let reason = match self.host.translate(&texts.join(BATCH_SEPARATOR))? {
            Ok(answer) if !pystr::strip(&answer).is_empty() => {
                self.dead_requests = 0;
                return Ok(Some(answer));
            }
            Ok(_) => "resposta vazia do serviço".into(),
            Err(reason) if reason.is_empty() => "sem resposta do serviço".into(),
            Err(reason) => reason,
        };
        self.dead_requests += 1;
        for piece in pieces {
            self.fail(piece.entry, &reason)?;
        }
        if self.dead_requests >= self.options.max_consecutive_failures {
            return Err(Stop::Dead);
        }
        Ok(None)
    }

    fn send(&mut self, pieces: &[&Piece]) -> Result<(), Stop<H::Error>> {
        let Some(answer) = self.request(pieces)? else { return Ok(()) };
        if let Some(parts) = split_batch(&answer, pieces.len()) {
            for (piece, part) in pieces.iter().zip(parts) {
                self.deliver(piece, part)?;
            }
            return Ok(());
        }
        // The service merged or split a separator. One request per piece is
        // the only safe way to tell again which answer is whose.
        self.outcome.report.misaligned_batches += 1;
        for piece in pieces {
            if self.entries[piece.entry].settled {
                continue;
            }
            if let Some(answer) = self.request(&[piece])? {
                self.deliver(piece, pystr::strip(&answer))?;
            }
        }
        Ok(())
    }

    fn abort(&mut self) -> Result<(), H::Error> {
        self.outcome.report.aborted = true;
        for entry in 0..self.entries.len() {
            self.fail(entry, "não enviado: execução abortada")?;
        }
        self.outcome.aborted = Some(format!(
            "{} pedidos seguidos sem resposta do serviço de tradução",
            self.dead_requests
        ));
        Ok(())
    }
}

fn rules(options: &Options, kind: Kind) -> Vec<Rule> {
    rules_for(options.glossary.iter().cloned(), kind, &options.source, &options.target)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A service that answers with `reply`, and a memory.
    struct Fake<F> {
        reply: F,
        memory: IndexMap<String, String>,
        settled: Vec<String>,
    }

    impl<F: FnMut(&str) -> Result<Answer, &'static str>> Host for Fake<F> {
        type Error = &'static str;

        fn translate(&mut self, text: &str) -> Result<Answer, Self::Error> {
            (self.reply)(text)
        }

        fn recall(&mut self, original: &str) -> Result<Option<String>, Self::Error> {
            Ok(self.memory.get(original).cloned())
        }

        fn store(&mut self, original: &str, translation: &str) -> Result<(), Self::Error> {
            self.memory.insert(original.into(), translation.into());
            Ok(())
        }

        fn progress(&mut self, done: usize, _: usize, text: &str) -> Result<(), Self::Error> {
            self.settled.push(text.into());
            assert_eq!(done, self.settled.len());
            Ok(())
        }
    }

    fn fake<F: FnMut(&str) -> Result<Answer, &'static str>>(reply: F) -> Fake<F> {
        Fake { reply, memory: IndexMap::new(), settled: Vec::new() }
    }

    fn options(max_batch_chars: usize) -> Options {
        Options {
            glossary: Vec::new(),
            source: "en".into(),
            target: "pt".into(),
            max_batch_chars,
            max_consecutive_failures: 2,
        }
    }

    fn texts(texts: &[&str]) -> Vec<String> {
        texts.iter().map(|text| text.to_string()).collect()
    }

    #[test]
    fn a_batch_that_does_not_line_up_is_asked_one_by_one() {
        let mut host = fake(|text| {
            Ok(Ok(if text.contains("|||") { "um só".into() } else { text.replace("go", "vai") }))
        });
        let outcome = translate_comments(
            &texts(&["go Rf6", " ", "go Kf6", "go Rf6"]),
            &options(99),
            &mut host,
        );
        let Outcome { translations, report, aborted } = outcome.unwrap();
        assert_eq!(translations["go Kf6"], "vai Kf6");
        assert_eq!((report.total, report.requests, report.misaligned_batches), (2, 3, 1));
        assert_eq!((host.memory, aborted), (translations, None));
    }

    #[test]
    fn a_dead_service_ends_the_run_with_what_was_done() {
        let mut answers = vec![Err("HTTP 503".into()), Ok(" ".into()), Ok("um".to_string())];
        let mut host = fake(|_| Ok(answers.pop().unwrap()));
        let outcome = translate_comments(&texts(&["a", "b", "c", "d"]), &options(0), &mut host);
        let Outcome { translations, report, aborted } = outcome.unwrap();
        assert_eq!(translations.len(), 1);
        let reasons: Vec<&str> = report.failures.iter().map(|(_, reason)| &reason[..]).collect();
        assert_eq!(
            reasons,
            ["resposta vazia do serviço", "HTTP 503", "não enviado: execução abortada"]
        );
        assert!(report.aborted && aborted.unwrap().starts_with("2 pedidos"));
        assert_eq!(host.settled, ["a", "b", "c", "d"]);
    }

    #[test]
    fn the_callers_own_error_comes_out_and_the_memory_stays() {
        let mut host =
            fake(|text| if text == "b" { Err("cancelled") } else { Ok(Ok("um".into())) });
        let outcome = translate_comments(&texts(&["a", "b"]), &options(0), &mut host);
        assert_eq!(outcome.unwrap_err(), "cancelled");
        assert_eq!(host.memory["a"], "um");
    }

    #[test]
    fn one_answer_has_to_fit_every_place_its_text_stands_in() {
        let kinds = |kinds: &[&str]| texts(kinds);
        let units = vec![
            ("⟦0⟧Good⟦1⟧ idea".to_string(), kinds(&["open", "close"])),
            ("⟦0⟧Good⟦1⟧ idea".to_string(), kinds(&["san", "san"])),
            ("⟦0⟧".to_string(), kinds(&["san"])),
        ];
        let mut host = fake(|_| Ok(Ok("⟦1⟧Boa⟦0⟧ ideia".into())));
        // Would do for two moves, and not for a pair of tags.
        host.memory.insert("⟦0⟧Good⟦1⟧ idea".into(), "⟦1⟧Boa⟦0⟧ ideia".into());
        let report = translate_units(units, &options(99), &mut host).unwrap().report;
        assert_eq!((report.total, report.cached, report.failures.len()), (1, 0, 1));
    }

    #[test]
    fn what_is_in_the_memory_takes_the_rules_written_since() {
        let rule = |pattern: &str, replacement: &str| Rule {
            pattern: pattern.into(),
            replacement: replacement.into(),
            kind: Kind::Automatic,
            priority: 0,
            scope: "pt".into(),
        };
        let glossary = vec![
            rule("cheque", "xeque"),
            // Once more would be one too many.
            rule("torre", "a torre"),
            rule("dama", "rainha"),
            rule("rainha", "dama"),
        ];
        let options = Options { glossary, ..options(99) };
        let mut host = fake(|_| Err("nothing is to be asked"));
        host.memory.insert("check Qh5".into(), "Cheque a torre, a dama Qh5".into());
        let outcome = translate_comments(&texts(&["check Qh5"]), &options, &mut host).unwrap();
        assert_eq!(outcome.translations["check Qh5"], "Xeque a torre, a dama Qh5");
        assert_eq!(outcome.report.cached, 1);
        // The rule may be gone tomorrow.
        assert!(host.memory["check Qh5"].starts_with("Cheque"));
    }
}
