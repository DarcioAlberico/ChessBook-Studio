//! The plugins: one that runs, and the list of the ones there are.

use std::path::PathBuf;

use eframe::egui::{Button, ComboBox, Context, Grid, ScrollArea, TextEdit, Ui};
use studio_book::Book;
use studio_book::plugin::{About, Finding, Plugin, Reply, Role, Severity, install};

use super::{Dialog, Flaws, Opened, field};
use crate::browser::list;
use crate::chess::{Job, News};
use crate::lang::Words;
use crate::plugins::{self, Ended, Ending, Files, QUICK, Settings, Told};
use crate::python::Python;
use crate::table::{self, Column};
use crate::{Ask, Question, Studio};

enum State {
    Ready,
    Running,
    /// The answer is there, and the user has to say whether to take it.
    Doubt(Reply, Files),
    Over,
}

pub struct Runner {
    python: Python,
    plugin: Plugin,
    book: Option<(Book, About)>,
    state: State,
    job: Option<Job<Told>>,
    /// What it says, and how it goes, in English.
    text: String,
    status: &'static str,
    is_automated: bool,
    /// Whether to start without waiting for the button.
    starts: bool,
    closes: bool,
}

impl Runner {
    pub fn new(python: Python, plugin: Plugin, book: Book, about: About) -> Runner {
        let is_automated = about.is_automated;
        Runner {
            starts: plugin.starts_alone || is_automated,
            python,
            plugin,
            book: Some((book, about)),
            state: State::Ready,
            job: None,
            text: String::new(),
            status: "Status: ready",
            is_automated,
            closes: false,
        }
    }

    fn fail(&mut self, studio: &mut Studio, status: &'static str, text: String) {
        (self.state, self.status, self.text) = (State::Over, status, text);
        studio.plugins.ended = Some(Ended { is_success: false, findings: 0 });
        if self.is_automated {
            // The log has it.
            studio.status = format!("{}\n{}", studio.words.get(status), self.text);
            self.closes = true;
        }
    }

    /// Looks at the answer, and gives what there is to ask of the user.
    fn hear_out(&mut self, studio: &mut Studio, ctx: &Context, ending: Ending) -> Option<String> {
        let (reply, files) = match ending {
            Ending::Answer(reply, files) => (reply, files),
            Ending::Crashed(status, complained) => {
                let text = plugins::crash(&studio.words, status, &complained);
                self.fail(studio, "Status: failed", text);
                return None;
            }
            Ending::Lost(reason) => {
                self.fail(studio, "Status: failed", reason);
                return None;
            }
        };
        if !reply.is_success {
            self.fail(studio, "Status: failed", reply.message);
            return None;
        }
        self.text.clone_from(&reply.message);
        let words = &studio.words;
        let doubt = match studio.book() {
            Some(book) if self.plugin.role == Role::Input => {
                let loses = reply.made(&files.folder).is_some() && book.is_modified();
                let said = "Your current book will be completely replaced losing any unsaved \
                            changes ...  Are you sure you want to proceed";
                loses.then(|| words.get(said).to_string())
            }
            Some(book) => {
                let broken = book.broken_by(&reply, &files.folder);
                let said = "Incorrect XHTML/XML Detected\nAre you Sure You Want to Continue?";
                (!broken.is_empty()).then(|| format!("{}{}", words.get(said), list(&broken)))
            }
            None => None,
        };
        if doubt.is_some() {
            (self.state, self.status) = (State::Doubt(reply, files), "Status: finished");
        } else {
            self.take(studio, ctx, &reply, &files);
        }
        doubt
    }

    fn take(&mut self, studio: &mut Studio, ctx: &Context, reply: &Reply, files: &Files) {
        let role = self.plugin.role;
        if let Err(reason) = studio.take_reply(ctx, role, reply, files) {
            let text = format!("{}\n{reason}", self.text).trim().to_string();
            return self.fail(studio, "Status: No Changes Made", text);
        }
        (self.state, self.status) = (State::Over, "Status: finished");
        // One that finds nothing may say so in the list.
        let is_flaw = |finding: &&Finding| finding.severity != Severity::Info;
        let findings = reply.findings.iter().filter(is_flaw).count();
        studio.plugins.ended = Some(Ended { is_success: true, findings });
        self.closes = role == Role::Validation || self.plugin.ends_alone || self.is_automated;
        // The user may have given it up, and it says so.
        let is_translated = self.plugin.name == TRANSLATOR && !reply.modified.is_empty();
        studio.status = if is_translated {
            let said = "Book translated in memory. Save it to keep the translation.";
            studio.words.get(said).to_string()
        } else {
            format!("{}: {}", self.plugin.name, studio.words.get("finished"))
        };
        if role == Role::Validation {
            let flaws = Flaws::of_plugin(&studio.words, &reply.findings);
            if self.is_automated {
                studio.status = flaws.text();
            } else {
                studio.dialog = Some(Opened::new(flaws));
            }
        }
    }
}

/// The one that translates the book, which the menu of chess has too.
pub const TRANSLATOR: &str = "TranslateBook";

impl Dialog for Runner {
    fn title(&self) -> &'static str {
        "Plugin Runner"
    }

    fn accept_label(&self) -> Option<&'static str> {
        match self.state {
            State::Ready | State::Running => Some("Run Plugin"),
            State::Doubt(..) => Some("Continue"),
            State::Over => None,
        }
    }

    fn can_accept(&self) -> bool {
        !matches!(self.state, State::Running)
    }

    fn wants_to_be_accepted(&mut self) -> bool {
        std::mem::take(&mut self.starts)
    }

    fn goes_on(&self) -> bool {
        !self.closes && !matches!(self.state, State::Doubt(..))
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        ui.horizontal(|ui| {
            ui.strong(&self.plugin.name);
            ui.weak(&self.plugin.version);
            if self.job.is_some() {
                ui.spinner();
            }
            ui.label(words.get(self.status));
        });
        ui.label(&self.plugin.description);
        let height = (ui.ctx().content_rect().height() - 320.0).clamp(80.0, 360.0);
        ScrollArea::vertical()
            .max_height(height)
            .min_scrolled_height(height)
            .auto_shrink(false)
            .stick_to_bottom(true)
            .show(ui, |ui| {
                let text = &mut self.text.as_str();
                let text = TextEdit::multiline(text).code_editor().desired_width(f32::INFINITY);
                ui.add(text).accessible_name(words.get("Message"));
            });
    }

    fn follow_up(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        while let Some(job) = &self.job {
            match job.news() {
                News::Waiting => break,
                News::Some(Told::Said(new)) => self.text += &new,
                News::Some(Told::Ended(ending)) => {
                    self.job = None;
                    if let Some(doubt) = self.hear_out(studio, ctx, ending) {
                        return Err(doubt);
                    }
                }
                News::Done => {
                    self.job = None;
                    self.fail(studio, "Status: failed", String::new());
                }
            }
        }
        Ok(())
    }

    fn accept(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        match std::mem::replace(&mut self.state, State::Running) {
            State::Ready => {
                let Some((book, about)) = self.book.take() else { return Ok(()) };
                self.status = "Status: running";
                let python = self.python.clone();
                self.job = Some(plugins::start(ctx, python, &self.plugin, book, about));
            }
            State::Doubt(reply, files) => self.take(studio, ctx, &reply, &files),
            other => self.state = other,
        }
        Ok(())
    }
}

const COLUMNS: [Column; 5] =
    [("Name", 2.4), ("Version", 0.9), ("Author", 2.0), ("Type", 1.0), ("Interpreter", 1.4)];

#[derive(Clone, Copy, PartialEq)]
enum Asked {
    Add,
    Remove,
    RemoveAll,
    Sigil,
    Python,
}

pub struct Plugins {
    user: PathBuf,
    rows: Vec<Plugin>,
    chosen: Option<usize>,
    settings: Settings,
    quick: Vec<String>,
    asked: Option<Asked>,
}

impl Plugins {
    pub fn new(plugins: &mut plugins::Plugins) -> Plugins {
        plugins.renew();
        Plugins {
            user: plugins.user.clone(),
            rows: plugins.found().to_vec(),
            chosen: None,
            settings: plugins.settings.clone(),
            quick: plugins.quick(),
            asked: None,
        }
    }

    fn places(&mut self, ui: &mut Ui, words: &Words) {
        let of_python = "Path to Interpreter Executable";
        for (label, text, asked) in [
            ("Folder of Sigil", &mut self.settings.sigil, Asked::Sigil),
            (of_python, &mut self.settings.python, Asked::Python),
        ] {
            let name = words.get(label);
            ui.label(name);
            ui.horizontal(|ui| {
                let hint = words.get("Found by itself when empty");
                field(ui, label, name, text, 640.0).on_hover_text(hint);
                let button = ui.button("...").on_hover_text(words.get("Choose..."));
                if button.clicked() {
                    self.asked = Some(asked);
                }
            });
        }
    }
}

/// A choice of one name for each of some places.
pub fn slots(ui: &mut Ui, words: &Words, id: &str, chosen: &mut [String], names: &[&str]) {
    Grid::new(id).num_columns(4).show(ui, |ui| {
        for (index, slot) in chosen.iter_mut().enumerate() {
            let label = ui.label(format!("{}:", index + 1));
            // One that is not there now is not given up.
            let list = ComboBox::from_id_salt((id, index)).width(260.0);
            let list = list.selected_text(slot.as_str()).show_ui(ui, |ui| {
                ui.selectable_value(slot, String::new(), words.get("None"));
                for name in names {
                    ui.selectable_value(slot, name.to_string(), *name);
                }
            });
            list.response.labelled_by(label.id);
            if index % 2 == 1 {
                ui.end_row();
            }
        }
    });
}

impl Dialog for Plugins {
    fn title(&self) -> &'static str {
        "Manage Plugins"
    }

    fn width(&self) -> f32 {
        900.0
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        table::head(ui, words, &COLUMNS);
        let height = (ui.ctx().content_rect().height() - 560.0).clamp(90.0, 300.0);
        table::rows(ui, "plugins", height, self.rows.len(), |ui, index| {
            let Plugin { name, version, author, role, engine, .. } = &self.rows[index];
            let texts = [name.as_str(), version, author, words.get(role.name()), engine];
            if table::row(ui, &COLUMNS, &texts, self.chosen == Some(index), None).clicked() {
                self.chosen = Some(index);
            }
        });
        let chosen = self.chosen.and_then(|chosen| self.rows.get(chosen));
        ui.label(chosen.map_or("", |plugin| plugin.description.as_str()));
        let is_theirs = |plugin: &Plugin| plugin.is_of(&self.user);
        ui.horizontal(|ui| {
            for (label, asked, is_usable) in [
                ("Add Plugin", Asked::Add, true),
                ("Remove Plugin", Asked::Remove, chosen.is_some_and(is_theirs)),
                ("Remove All", Asked::RemoveAll, self.rows.iter().any(is_theirs)),
            ] {
                let button = ui.add_enabled(is_usable, Button::new(words.get(label)));
                let is_kept = asked == Asked::Remove && chosen.is_some();
                let button = if is_kept {
                    button.on_disabled_hover_text(words.get("It came with the program."))
                } else {
                    button
                };
                if button.clicked() {
                    self.asked = Some(asked);
                }
            }
        });
        ui.separator();
        self.places(ui, words);
        ui.separator();
        ui.label(words.get("Quick Launch Plugin Assignments"));
        let names: Vec<&str> = self.rows.iter().map(|plugin| plugin.name.as_str()).collect();
        slots(ui, words, "quick plugins", &mut self.quick, &names);
    }

    fn follow_up(&mut self, studio: &mut Studio, _: &Context) -> Result<(), String> {
        if studio.plugins.found() != self.rows {
            (self.rows, self.chosen) = (studio.plugins.found().to_vec(), None);
        }
        let Some(asked) = self.asked.take() else { return Ok(()) };
        let going: Vec<Plugin> = match asked {
            Asked::Add => {
                let source = (studio.ask)(&studio.words, Ask::Plugin).pop();
                let Some(source) = source else { return Ok(()) };
                let done = install(&studio.plugins.user, &source);
                studio.plugins.renew();
                let explain = |unfit: studio_book::plugin::Unfit| {
                    studio.words.get(unfit.message()).to_string()
                };
                return done.map(|_| ()).map_err(explain);
            }
            Asked::Sigil | Asked::Python => {
                let ask = if asked == Asked::Sigil { Ask::Sigil } else { Ask::Python };
                if let Some(path) = (studio.ask)(&studio.words, ask).pop() {
                    let path = path.display().to_string();
                    if asked == Asked::Sigil {
                        self.settings.sigil = path;
                    } else {
                        self.settings.python = path;
                    }
                }
                return Ok(());
            }
            Asked::Remove => {
                let chosen = self.chosen.and_then(|chosen| self.rows.get(chosen));
                chosen.cloned().into_iter().collect()
            }
            Asked::RemoveAll => {
                self.rows.iter().filter(|plugin| plugin.is_of(&self.user)).cloned().collect()
            }
        };
        let names: Vec<&String> = going.iter().map(|plugin| &plugin.name).collect();
        let text = "Are you sure you want to remove the plugins listed below, for Sigil too?\n\
                    This action cannot be reversed.";
        let text = format!("{}{}", studio.words.get(text), list(&names));
        let places = going.into_iter().map(|plugin| plugin.folder).collect();
        studio.question = Some(Question::Discard { places, text });
        Ok(())
    }

    fn accept(&mut self, studio: &mut Studio, _: &Context) -> Result<(), String> {
        let is_chosen =
            !self.settings.sigil.trim().is_empty() || !self.settings.python.trim().is_empty();
        if is_chosen {
            Python::find(&self.settings.sigil, &self.settings.python)
                .map_err(|(said, what)| studio.words.with(said, &what))?;
        }
        if self.quick != studio.plugins.quick() {
            self.quick.truncate(QUICK);
            self.settings.quick = Some(self.quick.clone());
        }
        studio.plugins.settings = self.settings.clone();
        Ok(())
    }
}
