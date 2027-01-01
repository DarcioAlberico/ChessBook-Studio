//! The user's own words for the translations, and the keys of the services.

use eframe::egui::{Button, ComboBox, Context, Grid, RichText, TextEdit, Ui};
use sigil_chess::json::{Get, Value, json, pretty};
use sigil_chess::translate::glossary::{Kind, Rule, seed_rules, seeds_kept};
use sigil_chess::translate::glossary_file::GlossaryFile;
use sigil_chess::translate::service;
use studio_book::Book;

use super::fonts::open_folder;
use super::settings::{check, row};
use super::translate::Paused;
use super::translator::{Draft, Home};
use crate::Studio;
use crate::dialogs::{Dialog, Opened, field, list_beside};
use crate::lang::Words;

const KINDS: [(Kind, &str); 3] = [
    (Kind::Automatic, "Replace in the translation"),
    (Kind::Cleanup, "Replace before translating"),
    (Kind::Suggestion, "Only warn in the report"),
];

fn name_of(kind: Kind) -> &'static str {
    KINDS.iter().find(|(known, _)| *known == kind).map_or("", |(_, name)| name)
}

/// What the columns take of the width, besides the two with the words.
const KIND_WIDTH: f32 = 200.0;
const SCOPE_WIDTH: f32 = 70.0;
const REMOVE_WIDTH: f32 = 30.0;

#[derive(Clone, Copy, PartialEq)]
enum Tab {
    Glossary,
    Services,
}

struct Row {
    /// Which rule of the file it was.
    was: Option<usize>,
    rule: Rule,
}

struct Glossary {
    draft: Draft,
    file: GlossaryFile,
    rows: Vec<Row>,
    filter: String,
    /// The rules of the program that those of the user leave room for, when they
    /// are to be seen.
    seeds: Option<Vec<Rule>>,
    /// The new row, which is to be written in.
    begun: Option<usize>,
}

impl Glossary {
    fn new((draft, file): (Draft, GlossaryFile)) -> Glossary {
        let rows = file.rules().cloned().enumerate();
        let rows = rows.map(|(index, rule)| Row { was: Some(index), rule }).collect();
        Glossary { draft, file, rows, filter: String::new(), seeds: None, begun: None }
    }

    fn is_shown(&self, rule: &Rule) -> bool {
        let filter = self.filter.to_lowercase();
        [&rule.pattern, &rule.replacement].iter().any(|text| text.to_lowercase().contains(&filter))
    }

    fn add(&mut self, scope: &str) {
        // One that is not in sight could not be written in.
        self.filter.clear();
        let scope = Some(self.file.scope()).filter(|scope| !scope.is_empty()).unwrap_or(scope);
        let rule = Rule {
            pattern: String::new(),
            replacement: String::new(),
            kind: Kind::Automatic,
            priority: 0,
            scope: scope.into(),
        };
        self.rows.insert(0, Row { was: None, rule });
        self.begun = Some(0);
    }

    fn head(&mut self, ui: &mut Ui, words: &Words, scope: &str) {
        ui.label(words.get(
            "Here you say how a word is to be in the translation. The moves are not touched.",
        ));
        ui.horizontal(|ui| {
            let name = words.get("Filter");
            ui.label(name);
            field(ui, "glossary filter", name, &mut self.filter, 200.0);
            if ui.button(words.get("Add Word")).clicked() {
                self.add(scope);
            }
            let mut shows = self.seeds.is_some();
            let name = "Show the words of the program too";
            if check(ui, words, true, &mut shows, name).changed() {
                self.seeds = shows.then(|| {
                    let own: Vec<Rule> = self.rows.iter().map(|row| row.rule.clone()).collect();
                    let seeds: Vec<Rule> = seed_rules().collect();
                    let kept = seeds_kept(&own, &seeds);
                    kept.into_iter().map(|index| seeds[index].clone()).collect()
                });
            }
        });
    }

    fn list(&mut self, ui: &mut Ui, words: &Words) {
        let fixed = KIND_WIDTH + SCOPE_WIDTH + REMOVE_WIDTH + 48.0;
        let wide = ((ui.available_width() - fixed) / 2.0).max(80.0);
        let names = [("Word", wide), ("Replace by", wide), ("What to do", KIND_WIDTH)];
        ui.horizontal(|ui| {
            for (name, width) in names.into_iter().chain([("Languages", SCOPE_WIDTH)]) {
                let size = [width, ui.spacing().interact_size.y];
                ui.allocate_ui(size.into(), |ui| {
                    ui.set_min_width(width);
                    ui.strong(words.get(name));
                });
            }
        });
        let own: Vec<usize> =
            (0..self.rows.len()).filter(|&index| self.is_shown(&self.rows[index].rule)).collect();
        let seeds: Vec<&Rule> =
            self.seeds.iter().flatten().filter(|rule| self.is_shown(rule)).collect();
        let mut gone = None;
        let (rows, begun) = (&mut self.rows, &mut self.begun);
        list_beside(ui, 330.0, "glossary", own.len() + seeds.len(), |ui, place| {
            let Some(&index) = own.get(place) else {
                let rule = seeds[place - own.len()];
                ui.horizontal(|ui| {
                    let size = ui.spacing().interact_size.y;
                    for (text, width) in [
                        (rule.pattern.as_str(), wide),
                        (&rule.replacement, wide),
                        (words.get(name_of(rule.kind)), KIND_WIDTH),
                        (&rule.scope, SCOPE_WIDTH),
                    ] {
                        ui.allocate_ui([width, size].into(), |ui| {
                            ui.set_min_width(width);
                            ui.add(eframe::egui::Label::new(RichText::new(text).weak()).truncate());
                        });
                    }
                });
                return;
            };
            let rule = &mut rows[index].rule;
            ui.push_id(("glossary row", index), |ui| {
                ui.horizontal(|ui| {
                    let text = TextEdit::singleline(&mut rule.pattern).desired_width(wide - 8.0);
                    let first = ui.add(text).accessible_name(words.get("Word"));
                    if begun.take_if(|begun| *begun == index).is_some() {
                        first.request_focus();
                    }
                    let text =
                        TextEdit::singleline(&mut rule.replacement).desired_width(wide - 8.0);
                    ui.add(text).accessible_name(words.get("Replace by"));
                    let combo = ComboBox::from_id_salt("kind").width(KIND_WIDTH - 8.0);
                    let shown = words.get(name_of(rule.kind));
                    let chosen = combo.selected_text(shown).show_ui(ui, |ui| {
                        for (kind, name) in KINDS {
                            ui.selectable_value(&mut rule.kind, kind, words.get(name));
                        }
                    });
                    chosen.response.accessible_name(words.get("What to do"));
                    let scope = TextEdit::singleline(&mut rule.scope);
                    ui.add(scope.desired_width(SCOPE_WIDTH - 8.0))
                        .accessible_name(words.get("Languages"))
                        .on_hover_text(words.get(
                            "Into which language, as pt; from which into which, as en>pt; or * for \
                             all of them.",
                        ));
                    let remove = ui.small_button("×").on_hover_text(words.get("Remove"));
                    if remove.accessible_name(words.get("Remove")).clicked() {
                        gone = Some(index);
                    }
                });
            });
        });
        if let Some(index) = gone {
            self.rows.remove(index);
        }
        ui.weak(words.with("Your words: %1", &self.rows.len().to_string()));
    }

    /// The text of the file with what was changed.
    fn written(&self, words: &Words) -> Result<String, String> {
        let is_begun = |row: &&Row| {
            row.was.is_some() || !row.rule.pattern.is_empty() || !row.rule.replacement.is_empty()
        };
        let rules = self.rows.iter().filter(is_begun).map(|row| {
            let scope = row.rule.scope.trim().to_string();
            (row.was, Rule { scope, ..row.rule.clone() })
        });
        let rules: Vec<(Option<usize>, Rule)> = rules.collect();
        if let Some((_, rule)) = rules.iter().find(|(_, rule)| rule.pattern.trim().is_empty()) {
            let said = "Say which word is to be replaced by \"%1\".";
            return Err(words.with(said, &rule.replacement));
        }
        self.file.with(&rules).map_err(|error| words.told(&error.message))
    }
}

struct Services {
    draft: Draft,
    /// What the file has, with what this program does not know of.
    value: Value,
    deepl: String,
    google: String,
    url: String,
    model: String,
    shows_keys: bool,
}

impl Services {
    fn new((draft, value): (Draft, Value)) -> Services {
        let all = service::merge_config(&value);
        let ollama = all.field("ollama");
        Services {
            draft,
            deepl: all.text("deepl_key"),
            google: all.text("google_cloud_key"),
            url: ollama.text("url"),
            model: ollama.text("model"),
            value,
            shows_keys: false,
        }
    }

    fn show(&mut self, ui: &mut Ui, words: &Words) {
        ui.label(words.get(
            "Google Translate needs no key. The others are offered when they have one, or when \
             Ollama is running.",
        ));
        ui.add_space(6.0);
        let is_hidden = !self.shows_keys;
        Grid::new("services").num_columns(2).show(ui, |ui| {
            let key = |text| TextEdit::singleline(text).password(is_hidden).desired_width(420.0);
            row(ui, words, "DeepL key:", |ui| ui.add(key(&mut self.deepl)));
            row(ui, words, "Google Cloud key:", |ui| ui.add(key(&mut self.google)));
            let plain = |text| TextEdit::singleline(text).desired_width(420.0);
            row(ui, words, "Address of Ollama:", |ui| ui.add(plain(&mut self.url)));
            row(ui, words, "Model of Ollama:", |ui| ui.add(plain(&mut self.model)));
        });
        check(ui, words, true, &mut self.shows_keys, "Show the keys");
        ui.weak(words.get(
            "The keys are kept on this computer, in a file that anyone who uses your account can \
             read.",
        ));
    }

    /// The text of the file with what was changed.
    fn written(&self) -> String {
        let was = service::merge_config(&self.value);
        let mut value = self.value.clone();
        for (name, new) in [("deepl_key", &self.deepl), ("google_cloud_key", &self.google)] {
            if new.trim() != was.text(name) {
                value[name] = json!(new.trim());
            }
        }
        for (name, new) in [("url", &self.url), ("model", &self.model)] {
            if new.trim() != was.field("ollama").text(name) {
                if !value["ollama"].is_object() {
                    value["ollama"] = json!({});
                }
                value["ollama"][name] = json!(new.trim());
            }
        }
        if value == self.value { self.draft.text().into() } else { pretty(&value) }
    }
}

pub struct Terms {
    home: Home,
    tab: Tab,
    /// Or why it cannot be read.
    glossary: Result<Glossary, String>,
    services: Result<Services, String>,
    /// What a new rule is for, if the file does not say.
    scope: String,
    opens: bool,
    /// The translation that was being asked for, to go back to.
    back: Option<Paused>,
}

impl Terms {
    pub fn new(home: Home, scope: &str, back: Option<Paused>) -> Terms {
        Terms {
            tab: Tab::Glossary,
            glossary: home.words().map(Glossary::new),
            services: home.services().map(Services::new),
            scope: scope.into(),
            opens: false,
            back,
            home,
        }
    }
}

/// Says that a file cannot be read, and why.
fn refuse(ui: &mut Ui, words: &Words, reason: &str) {
    // The reason is after the name of the file.
    let (path, reason) = reason.split_once(": ").unwrap_or(("", reason));
    let text = words.with("This file could not be read, and is left as it is: %1", path);
    ui.colored_label(ui.visuals().warn_fg_color, format!("{text}\n{}", words.told(reason)));
}

impl Dialog for Terms {
    fn title(&self) -> &'static str {
        "Glossary and Keys..."
    }

    fn accept_label(&self) -> Option<&'static str> {
        Some("Save")
    }

    fn can_accept(&self) -> bool {
        self.glossary.is_ok() || self.services.is_ok()
    }

    fn width(&self) -> f32 {
        900.0
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        ui.horizontal(|ui| {
            for (tab, name) in
                [(Tab::Glossary, "Glossary"), (Tab::Services, "Translation services")]
            {
                ui.selectable_value(&mut self.tab, tab, words.get(name));
            }
        });
        ui.add_space(4.0);
        match self.tab {
            Tab::Glossary => match &mut self.glossary {
                Ok(glossary) => {
                    glossary.head(ui, words, &self.scope);
                    glossary.list(ui, words);
                }
                Err(reason) => refuse(ui, words, reason),
            },
            Tab::Services => match &mut self.services {
                Ok(services) => services.show(ui, words),
                Err(reason) => refuse(ui, words, reason),
            },
        }
        let open = Button::new(words.get("Open the folder of these files"));
        self.opens |= ui.add(open).clicked();
    }

    fn follow_up(&mut self, _: &mut Studio, _: &Context) -> Result<(), String> {
        if std::mem::take(&mut self.opens) {
            open_folder(&self.home.0).map_err(|error| error.to_string())?;
        }
        Ok(())
    }

    fn accept(&mut self, studio: &mut Studio, _: &Context) -> Result<(), String> {
        let words = &studio.words;
        let mut all: Vec<(&mut Draft, String)> = Vec::new();
        if let Ok(glossary) = &mut self.glossary {
            let text = glossary.written(words)?;
            all.push((&mut glossary.draft, text));
        }
        if let Ok(services) = &mut self.services {
            let text = services.written();
            all.push((&mut services.draft, text));
        }
        all.retain(|(draft, text)| draft.text() != text);
        // Both or none.
        if let Some((draft, _)) = all.iter().find(|(draft, _)| draft.is_old()) {
            let said = "Another program changed %1 while this window was open. Nothing was saved: \
                        close it and open it again.";
            return Err(words.with(said, &draft.path().display().to_string()));
        }
        let is_changed = !all.is_empty();
        for (draft, text) in all {
            draft.write(text)?;
        }
        if is_changed {
            studio.say("Glossary and keys saved.");
        }
        Ok(())
    }

    fn closed(&mut self, studio: &mut Studio, ctx: &Context) {
        if let Some(paused) = self.back.take() {
            studio.go_on_translating(ctx, paused);
        }
    }
}

impl Studio {
    pub(crate) fn open_terms(&mut self) {
        let scope = super::translator::main_language(&self.chess.wishes.target).to_string();
        self.dialog = Some(Opened::new(Terms::new(self.chess.home.clone(), &scope, None)));
    }
}
