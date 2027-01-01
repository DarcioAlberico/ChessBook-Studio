//! What is wrong with the chess of the book.

use eframe::egui::{Context, Ui};
use sigil_chess::json::{Get, Value, json};
use sigil_chess::layout::package::{Role, declared_licences};
use studio_book::{Book, Kind};

use super::core::{Job, News, ask};
use crate::Studio;
use crate::dialogs::{Dialog, Opened};
use crate::lang::Words;
use crate::table::{self, Column};

const COLUMNS: [Column; 4] = [("Severity", 1.0), ("File", 2.0), ("Line", 0.6), ("What", 6.0)];

struct Issue {
    path: String,
    line: usize,
    texts: [String; 4],
}

pub struct Check {
    request: Option<Value>,
    job: Option<Job<Result<Value, String>>>,
    issues: Vec<Issue>,
    said: String,
    chosen: Option<usize>,
    is_going: bool,
}

/// The texts of the files of a kind, as the core takes them.
pub fn texts(book: &Book, kind: Kind) -> Vec<Value> {
    let paths = book.paths().filter(|path| book.kind(path) == kind);
    paths.filter_map(|path| Some(json!({"bookpath": path, "text": &*book.text(path)?}))).collect()
}

/// The book as the core checks one.
fn request(book: &Book) -> Value {
    let project = book.paths().find(|path| Role::of(path) == Role::Project);
    let project = project.and_then(|path| book.text(path)).unwrap_or_default();
    json!({
        "documents": texts(book, Kind::Chapter),
        "stylesheets": texts(book, Kind::Style),
        "files": book.paths().collect::<Vec<_>>(),
        "declared_licences": declared_licences(&project),
    })
}

impl Check {
    pub fn new(book: &Book) -> Check {
        Check { request: Some(request(book)), ..Check::empty() }
    }

    fn empty() -> Check {
        Check {
            request: None,
            job: None,
            issues: Vec::new(),
            said: String::new(),
            chosen: None,
            is_going: false,
        }
    }

    fn take(&mut self, words: &Words, reply: &Value) {
        let issue = |issue: &Value| {
            let line = usize::try_from(issue.integer("line", 0)).unwrap_or(0);
            let severity = match issue.text("severity").as_str() {
                "error" => words.get("Error"),
                "warning" => words.get("Warning"),
                _ => words.get("Info"),
            };
            let path = issue.text("bookpath");
            let name = studio_book::path::name(&path).to_string();
            let place = if line > 0 { line.to_string() } else { String::new() };
            Issue {
                texts: [severity.into(), name, place, words.told(&issue.text("message"))],
                path,
                line,
            }
        };
        self.issues = reply.list("issues").iter().map(issue).collect();
        let count = |key: &str| reply.integer(key, 0).to_string();
        self.said = if self.issues.is_empty() {
            words.get("No problems found in the chess.").to_string()
        } else {
            words
                .with("%1 error(s), %2 warning(s).", &count("error_count"))
                .replace("%2", &count("warning_count"))
        };
    }
}

impl Dialog for Check {
    fn title(&self) -> &'static str {
        "Validate Chess"
    }

    fn accept_label(&self) -> Option<&'static str> {
        (!self.issues.is_empty()).then_some("Go")
    }

    fn can_accept(&self) -> bool {
        self.chosen.is_some_and(|index| !self.issues[index].path.is_empty())
    }

    fn wants_to_be_accepted(&mut self) -> bool {
        std::mem::take(&mut self.is_going) && self.can_accept()
    }

    fn width(&self) -> f32 {
        900.0
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        if self.job.is_some() {
            ui.spinner();
        }
        ui.label(&self.said);
        if self.issues.is_empty() {
            return;
        }
        table::head(ui, words, &COLUMNS);
        let height = (ui.ctx().content_rect().height() - 300.0).max(120.0);
        table::rows(ui, "issues", height, self.issues.len(), |ui, index| {
            let texts = self.issues[index].texts.each_ref().map(String::as_str);
            let response = table::row(ui, &COLUMNS, &texts, self.chosen == Some(index), None);
            if response.clicked() {
                self.chosen = Some(index);
            }
            self.is_going |= response.double_clicked();
        });
        // The list has room for one line of it.
        if let Some(index) = self.chosen {
            ui.label(&self.issues[index].texts[3]);
        }
    }

    fn follow_up(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        if let Some(request) = self.request.take() {
            self.job =
                Some(Job::start(ctx, move |teller| teller.tell(ask("validate_book", &request))));
        }
        let Some(job) = &self.job else { return Ok(()) };
        let reply = match job.news() {
            News::Waiting => return Ok(()),
            News::Some(reply) => reply,
            News::Done => Err(String::new()),
        };
        self.job = None;
        self.take(&studio.words, &reply?);
        Ok(())
    }

    fn accept(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        let (Some(index), Some(open)) = (self.chosen, &mut studio.open) else { return Ok(()) };
        let issue = &self.issues[index];
        if open.book.contains(&issue.path) {
            open.show_file(ctx, &issue.path);
            if let Some(editor) = open.editor().filter(|_| issue.line > 0) {
                editor.go_to_line(issue.line);
            }
        }
        Ok(())
    }
}

/// What was found, a line for each thing.
pub fn texts_of_issues(words: &Words, reply: &Value) -> String {
    let mut check = Check::empty();
    check.take(words, reply);
    let lines = check.issues.iter().map(|issue| format!("\n{}", issue.texts.join("\t")));
    check.said + &lines.collect::<String>()
}

impl Studio {
    /// Begins to check the chess of the open book.
    pub(crate) fn check_chess(&self, ctx: &Context) -> Option<Job<Result<Value, String>>> {
        let request = request(self.book()?);
        Some(Job::start(ctx, move |teller| teller.tell(ask("validate_book", &request))))
    }

    pub(crate) fn validate_chess(&mut self) {
        let dialog = self.book().map(Check::new);
        self.dialog = dialog.map(Opened::new);
    }
}
