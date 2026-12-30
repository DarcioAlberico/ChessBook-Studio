//! The panel to find and replace.

use eframe::egui::text::CCursor;
use eframe::egui::text_selection::CCursorRange;
use eframe::egui::widgets::text_edit::TextEditState;
use eframe::egui::{ComboBox, Context, Id, Key, Modifiers, TextEdit, Ui};
use serde::{Deserialize, Serialize};

use crate::Command;
use crate::lang::Words;
use crate::saved::Shelf;
use crate::search::{Mode, Query};

/// How many of the last searches are offered again.
const REMEMBERED: usize = 25;

/// Where to search.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Scope {
    #[default]
    File,
    Chapters,
    TabbedChapters,
    Styles,
    TabbedStyles,
    Package,
    Contents,
    SelectedChapters,
    SelectedStyles,
    SelectedDrawings,
    SelectedScripts,
    SelectedOthers,
}

const SCOPES: [(Scope, &str); 12] = [
    (Scope::File, "Current File"),
    (Scope::Chapters, "All HTML Files"),
    (Scope::SelectedChapters, "Selected HTML Files"),
    (Scope::TabbedChapters, "Tabbed HTML Files"),
    (Scope::Styles, "All CSS Files"),
    (Scope::SelectedStyles, "Selected CSS Files"),
    (Scope::TabbedStyles, "Tabbed CSS Files"),
    (Scope::Package, "OPF File"),
    (Scope::Contents, "NCX File"),
    (Scope::SelectedDrawings, "Selected SVG Files"),
    (Scope::SelectedScripts, "Selected Javascript Files"),
    (Scope::SelectedOthers, "Selected Misc XML Files"),
];

impl Scope {
    /// In English.
    pub fn name(self) -> &'static str {
        SCOPES.iter().find(|(scope, _)| *scope == self).map_or("", |(_, name)| name)
    }
}

const MODES: [(Mode, &str); 3] =
    [(Mode::Normal, "Normal"), (Mode::CaseSensitive, "Case Sensitive"), (Mode::Regex, "Regex")];

/// How Sigil writes each of them in a saved search.
const SCOPE_CODES: [(Scope, &str); 12] = [
    (Scope::File, "CF"),
    (Scope::Chapters, "AH"),
    (Scope::SelectedChapters, "SH"),
    (Scope::TabbedChapters, "TH"),
    (Scope::Styles, "AC"),
    (Scope::SelectedStyles, "SC"),
    (Scope::TabbedStyles, "TC"),
    (Scope::Package, "OP"),
    (Scope::Contents, "NX"),
    (Scope::SelectedDrawings, "SV"),
    (Scope::SelectedScripts, "SJ"),
    (Scope::SelectedOthers, "SX"),
];

const MODE_CODES: [(Mode, &str); 3] =
    [(Mode::Normal, "NL"), (Mode::CaseSensitive, "CS"), (Mode::Regex, "RX")];

/// The ones of what may be on or off.
const FLAG_CODES: [&str; 4] = ["DA", "MM", "TO", "WR"];

/// A search with all there is to say of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Search {
    pub query: Query,
    pub replacement: String,
    pub scope: Scope,
    pub wrap: bool,
}

impl Search {
    /// Takes the options from what a saved search says of them. One that says
    /// nothing leaves them as they are.
    pub fn read_options(&mut self, codes: &str) {
        let codes: Vec<&str> = codes.split_whitespace().collect();
        if codes.is_empty() {
            return;
        }
        let has = |code: &str| codes.contains(&code);
        if let Some((mode, _)) = MODE_CODES.iter().find(|(_, code)| has(code)) {
            self.query.mode = *mode;
        }
        if let Some((scope, _)) = SCOPE_CODES.iter().find(|(_, code)| has(code)) {
            self.scope = *scope;
        }
        let flags = FLAG_CODES.map(has);
        [self.query.dot_all, self.query.minimal, self.query.text_only, self.wrap] = flags;
    }

    /// The options as a saved search says them. What `present` says that is
    /// only of Sigil stays.
    pub fn write_options(&self, present: &str) -> String {
        let known = |code: &&str| {
            FLAG_CODES.contains(code)
                || SCOPE_CODES.iter().any(|(_, it)| it == code)
                || MODE_CODES.iter().any(|(_, it)| it == code)
        };
        let Query { mode, dot_all, minimal, text_only, .. } = self.query;
        let mode = MODE_CODES.iter().find(|(it, _)| *it == mode).map(|(_, code)| *code);
        let scope = SCOPE_CODES.iter().find(|(it, _)| *it == self.scope).map(|(_, code)| *code);
        let flags = FLAG_CODES.into_iter().zip([dot_all, minimal, text_only, self.wrap]);
        let mut codes: Vec<&str> = mode.into_iter().collect();
        codes.extend(flags.filter(|(_, is_on)| *is_on).map(|(code, _)| code));
        codes.extend(present.split_whitespace().filter(|code| !known(code)));
        if !codes.contains(&"UP") && !codes.contains(&"DN") {
            codes.push("DN");
        }
        codes.extend(scope);
        codes.join(" ")
    }

    /// The options, to be chosen.
    pub fn show_options(&mut self, ui: &mut Ui, words: &Words) {
        choose(ui, words, "Mode", &mut self.query.mode, &MODES);
        choose(ui, words, "Where to search", &mut self.scope, &SCOPES);
        ui.checkbox(&mut self.wrap, words.get("Wrap"));
        ui.checkbox(&mut self.query.text_only, words.get("Text Only"));
        if self.query.mode == Mode::Regex {
            ui.checkbox(&mut self.query.dot_all, words.get("Dot All"));
            ui.checkbox(&mut self.query.minimal, words.get("Minimal Match"));
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    Next,
    Previous,
    Replace,
    ReplaceNext,
    ReplacePrevious,
    ReplaceAll,
    Count,
}

/// What is kept from one day to the next.
#[derive(Serialize, Deserialize)]
#[serde(default)]
pub struct Find {
    pub query: Query,
    pub replacement: String,
    pub scope: Scope,
    /// Whether the search begins again when it gets to the end.
    pub wrap: bool,
    finds: Vec<String>,
    replacements: Vec<String>,
    #[serde(skip)]
    pub shown: bool,
    #[serde(skip)]
    pub message: Option<Message>,
    /// Whether to put the cursor in the field.
    #[serde(skip)]
    focus: bool,
    /// The query last looked at, and what is wrong with it.
    #[serde(skip)]
    checked: (Query, Option<String>),
}

pub enum Message {
    Note(String),
    Problem(String),
}

impl Default for Find {
    fn default() -> Find {
        Find {
            query: Query::default(),
            replacement: String::new(),
            scope: Scope::default(),
            wrap: true,
            finds: Vec::new(),
            replacements: Vec::new(),
            shown: false,
            message: None,
            focus: false,
            checked: Default::default(),
        }
    }
}

impl Find {
    /// Opens the panel, to look for what is selected if anything is.
    pub fn open(&mut self, selected: &str) {
        if !selected.is_empty() {
            self.query.text = self.query.quote(selected);
        }
        (self.shown, self.focus, self.message) = (true, true, None);
    }

    pub fn search(&self) -> Search {
        let Find { query, replacement, scope, wrap, .. } = self;
        let (query, replacement) = (query.clone(), replacement.clone());
        Search { query, replacement, scope: *scope, wrap: *wrap }
    }

    /// Has the panel be about a text, just as it is, in all the chapters.
    pub fn look_for(&mut self, text: &str) {
        self.query = Query { text: text.into(), mode: Mode::CaseSensitive, ..Query::default() };
        (self.scope, self.wrap) = (Scope::Chapters, true);
    }

    /// Shows the panel with what it has.
    pub fn show_again(&mut self) {
        (self.shown, self.message) = (true, None);
    }

    /// Has the panel be about this search.
    pub fn take(&mut self, search: Search) {
        Search {
            query: self.query,
            replacement: self.replacement,
            scope: self.scope,
            wrap: self.wrap,
        } = search;
    }

    pub fn remember(&mut self, act: Act) {
        remember(&mut self.finds, &self.query.text);
        if !matches!(act, Act::Next | Act::Previous | Act::Count) {
            remember(&mut self.replacements, &self.replacement);
        }
    }

    /// What is wrong with the expression.
    fn problem(&mut self) -> Option<&str> {
        if self.checked.0 != self.query {
            self.checked = (self.query.clone(), self.query.compile().err());
            // It was about the other query.
            self.message = None;
        }
        self.checked.1.as_deref()
    }

    pub fn show(&mut self, ui: &mut Ui, words: &Words) -> Option<Command> {
        let mut chosen = None;
        let is_wrong = self.problem().is_some();
        ui.add_space(4.0);
        let field = Field { name: "Find", acts: (Act::Next, Act::Previous), is_wrong };
        chosen = field.show(ui, words, &mut self.query.text, &self.finds).or(chosen);
        if std::mem::take(&mut self.focus) {
            select_all_of(ui.ctx(), field.id(), self.query.text.chars().count());
        }
        let field = Field {
            name: "Replace",
            acts: (Act::ReplaceNext, Act::ReplacePrevious),
            is_wrong: false,
        };
        chosen = field.show(ui, words, &mut self.replacement, &self.replacements).or(chosen);

        ui.horizontal_wrapped(|ui| {
            for (label, act) in [
                ("Find Previous", Act::Previous),
                ("Find Next", Act::Next),
                ("Replace", Act::Replace),
                ("Replace/Find Next", Act::ReplaceNext),
                ("Replace All", Act::ReplaceAll),
                ("Count All", Act::Count),
            ] {
                if ui.button(words.get(label)).clicked() {
                    chosen = Some(Command::Search(act));
                }
            }
            for (label, command) in [
                ("Filter Replacements", Command::ChooseReplacements),
                ("Python Function Replace", Command::Functions),
                ("Save Search", Command::SaveSearch),
                ("Saved Searches", Command::Shelf(Shelf::Searches)),
            ] {
                if ui.button(words.get(label)).clicked() {
                    chosen = Some(command);
                }
            }
        });
        ui.horizontal_wrapped(|ui| {
            let mut search = self.search();
            search.show_options(ui, words);
            self.take(search);
        });
        let problem = self.problem().map(str::to_string).filter(|_| !self.query.text.is_empty());
        match (&problem, &self.message) {
            (Some(problem), _) | (None, Some(Message::Problem(problem))) => {
                ui.colored_label(ui.visuals().error_fg_color, problem);
            }
            (None, Some(Message::Note(note))) => {
                ui.label(note);
            }
            // The place is kept, for the text not to move when there is one.
            (None, None) => {
                ui.label("");
            }
        }
        chosen
    }
}

struct Field {
    name: &'static str,
    /// What Enter does, and Enter with Shift.
    acts: (Act, Act),
    is_wrong: bool,
}

impl Field {
    fn id(&self) -> Id {
        Id::unique(("find", self.name))
    }

    fn show(
        &self,
        ui: &mut Ui,
        words: &Words,
        text: &mut String,
        earlier: &[String],
    ) -> Option<Command> {
        let id = self.id();
        let name = words.get(self.name);
        let mut chosen = None;
        if ui.memory(|memory| memory.has_focus(id)) {
            // Taken before the field sees it, which would let the keyboard go.
            let enter = |modifiers| ui.input_mut(|input| input.consume_key(modifiers, Key::Enter));
            if enter(Modifiers::SHIFT) {
                chosen = Some(Command::Search(self.acts.1));
            } else if enter(Modifiers::NONE) {
                chosen = Some(Command::Search(self.acts.0));
            }
        }
        ui.horizontal(|ui| {
            let colour = self.is_wrong.then_some(ui.visuals().error_fg_color);
            let field = TextEdit::singleline(text)
                .id(id)
                .hint_text(name)
                .text_color_opt(colour)
                .desired_width(ui.available_width() - 40.0);
            ui.add(field).accessible_name(name);
            ui.add_enabled_ui(!earlier.is_empty(), |ui| {
                let name = words.get("Earlier searches");
                let menu = ui.menu_button("…", |ui| {
                    for earlier in earlier {
                        if ui.button(earlier).clicked() {
                            text.clone_from(earlier);
                        }
                    }
                });
                menu.response.on_hover_text(name).accessible_name(name);
            });
        });
        chosen
    }
}

fn choose<T: Copy + PartialEq>(
    ui: &mut Ui,
    words: &Words,
    name: &str,
    chosen: &mut T,
    choices: &[(T, &str)],
) {
    let present = choices.iter().find(|(choice, _)| choice == chosen).map_or("", |(_, name)| name);
    let list = ComboBox::from_id_salt(name).selected_text(words.get(present)).show_ui(ui, |ui| {
        for (choice, name) in choices {
            ui.selectable_value(chosen, *choice, words.get(name));
        }
    });
    list.response.accessible_name(words.get(name));
}

/// Gives a field the keyboard, with all its text selected.
pub fn select_all_of(ctx: &Context, id: Id, length: usize) {
    select_in(ctx, id, CCursorRange::two(CCursor::new(0), CCursor::new(length)));
}

pub fn select_in(ctx: &Context, id: Id, range: CCursorRange) {
    ctx.memory_mut(|memory| memory.request_focus(id));
    let mut state = TextEditState::load(ctx, id).unwrap_or_default();
    state.cursor.set_char_range(Some(range));
    state.store(ctx, id);
}

fn remember(list: &mut Vec<String>, text: &str) {
    if !text.is_empty() {
        list.retain(|earlier| earlier != text);
        list.insert(0, text.to_string());
        list.truncate(REMEMBERED);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_options_of_a_saved_search_are_the_ones_of_sigil() {
        let mut search = Search::default();
        search.read_options("RX DA MM UP TC AT");
        let Query { mode, dot_all, minimal, text_only, .. } = search.query;
        assert_eq!((mode, dot_all, minimal, text_only), (Mode::Regex, true, true, false));
        assert_eq!((search.scope, search.wrap), (Scope::TabbedStyles, false));
        // What the program does not know stays.
        assert_eq!(search.write_options("RX DA MM UP TC AT"), "RX DA MM UP AT TC");
        assert_eq!(search.write_options(""), "RX DA MM DN TC");
        let before = search.clone();
        search.read_options("");
        assert_eq!(search, before);
        for (scope, code) in SCOPE_CODES {
            search.read_options(&format!("CS WR {code}"));
            assert_eq!((search.scope, search.wrap), (scope, true));
        }
    }
}
