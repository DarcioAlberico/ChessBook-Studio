//! What the plugins of chess have to work with, for when one does not.

use std::time::{Duration, Instant};

use eframe::egui::{Context, Ui};
use sigil_chess::json::{Get, Value};
use studio_book::Book;

use super::core::{Job, News, Teller};
use crate::Studio;
use crate::dialogs::{Dialog, Opened};
use crate::lang::Words;
use crate::python::{Python, run};

/// What asks the Python of the plugins.
const CODE: &str = "from sigil_chess.bridge import diagnostics; print(diagnostics())";

/// How long it may take to load everything.
const LIMIT: Duration = Duration::from_secs(60);

type Told = Result<Value, String>;

fn ask(python: &Python, teller: &Teller<Told>) -> Told {
    let start = Instant::now();
    let is_over = || teller.is_stopped() || start.elapsed() > LIMIT;
    let done = run(python.say(CODE), Vec::new(), is_over, |_| ());
    let done = done.map_err(|error| format!("{}: {error}", python.program().display()))?;
    let done = done.ok_or("Python did not answer.")?;
    String::from_utf8_lossy(&done.said).parse().map_err(|_| done.complained.trim().to_string())
}

/// The answer as the user reads it. What is missing is called by its name.
fn lines(words: &Words, told: &Value) -> String {
    let mut lines = vec![
        words.with("Core version: %1", &told.text("core_version")),
        words.with("Python: %1", &told.text("python")),
        String::new(),
    ];
    for package in told.list("dependencies") {
        let name = package.text("name");
        lines.push(match (package.flag("present"), package.flag("required")) {
            (true, _) => format!("{name} {}", package.text("version")),
            (false, true) => words.with("%1 MISSING - required", &name),
            (false, false) => words.with("%1 not installed - optional", &name),
        });
    }
    lines.join("\n")
}

struct Diagnosis {
    job: Option<Job<Told>>,
    said: String,
}

impl Dialog for Diagnosis {
    fn title(&self) -> &'static str {
        "Chess Diagnostics"
    }

    fn accept_label(&self) -> Option<&'static str> {
        None
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        if let Some(job) = &self.job {
            let told = match job.news() {
                News::Waiting => {
                    ui.spinner();
                    return;
                }
                News::Some(told) => told,
                News::Done => Err(String::new()),
            };
            self.job = None;
            self.said = match told {
                Ok(told) => lines(words, &told),
                Err(reason) => refusal(words, words.get(&reason)),
            };
        }
        ui.label(&self.said);
    }

    fn accept(&mut self, _: &mut Studio, _: &Context) -> Result<(), String> {
        Ok(())
    }
}

fn refusal(words: &Words, reason: &str) -> String {
    words.with("The chess plugins cannot work: %1", reason)
}

impl Studio {
    pub(crate) fn diagnose(&mut self, ctx: &Context) {
        let dialog = match self.plugins.python() {
            Ok(python) => {
                let job = Job::start(ctx, move |teller| teller.tell(ask(&python, teller)));
                Diagnosis { job: Some(job), said: String::new() }
            }
            Err((said, what)) => {
                let said = refusal(&self.words, &self.words.with(said, &what));
                Diagnosis { job: None, said }
            }
        };
        self.dialog = Some(Opened::new(dialog));
    }
}

#[cfg(test)]
mod tests {
    use sigil_chess::json::json;

    use super::*;

    #[test]
    fn what_is_missing_is_called_by_its_name() {
        let told = json!({"core_version": "1", "python": "3.14.5", "dependencies": [
            {"name": "python-chess", "required": true, "present": false, "version": null},
            {"name": "NumPy", "required": false, "present": false, "version": null},
            {"name": "Pillow", "required": false, "present": true, "version": "12.3.0"},
        ]});
        let said = lines(&Words::new("en"), &told);
        let all = "Core version: 1\nPython: 3.14.5\n\npython-chess MISSING - required\n\
                   NumPy not installed - optional\nPillow 12.3.0";
        assert_eq!(said, all);
    }
}
