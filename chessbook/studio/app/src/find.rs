//! The panel to find and replace.

use eframe::egui::text::CCursor;
use eframe::egui::text_selection::CCursorRange;
use eframe::egui::widgets::text_edit::TextEditState;
use eframe::egui::{ComboBox, Context, Id, Key, Modifiers, TextEdit, Ui};
use serde::{Deserialize, Serialize};

use crate::Command;
use crate::lang::Words;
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
}

const SCOPES: [(Scope, &str); 9] = [
    (Scope::File, "Current File"),
    (Scope::Chapters, "All HTML Files"),
    (Scope::SelectedChapters, "Selected HTML Files"),
    (Scope::TabbedChapters, "Tabbed HTML Files"),
    (Scope::Styles, "All CSS Files"),
    (Scope::SelectedStyles, "Selected CSS Files"),
    (Scope::TabbedStyles, "Tabbed CSS Files"),
    (Scope::Package, "OPF File"),
    (Scope::Contents, "NCX File"),
];

const MODES: [(Mode, &str); 3] =
    [(Mode::Normal, "Normal"), (Mode::CaseSensitive, "Case Sensitive"), (Mode::Regex, "Regex")];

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
        });
        ui.horizontal_wrapped(|ui| {
            choose(ui, words, "Mode", &mut self.query.mode, &MODES);
            choose(ui, words, "Where to search", &mut self.scope, &SCOPES);
            ui.checkbox(&mut self.wrap, words.get("Wrap"));
            ui.checkbox(&mut self.query.text_only, words.get("Text Only"));
            if self.query.mode == Mode::Regex {
                ui.checkbox(&mut self.query.dot_all, words.get("Dot All"));
                ui.checkbox(&mut self.query.minimal, words.get("Minimal Match"));
            }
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
