//! What the user prefers, on pages as in Sigil.

mod keyboard;
mod lists;

use std::time::Duration;

use eframe::egui::{
    Align, ComboBox, Context, DragValue, Grid, Id, Layout, ScrollArea, TextStyle, ThemePreference,
    Ui, vec2,
};
use studio_book::{Book, KEPT, kept_letter};

use super::metadata::language_field;
use super::{Dialog, field};
use crate::clipboard::MOST;
use crate::editor::USUAL;
use crate::lang::{LANGUAGES, Words};
use crate::prefs::{self, CSS_LEVELS, Face};
use crate::spelling::Speller;
use crate::{Ask, Studio, fonts};
use keyboard::Keyboard;
use lists::Lists;

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Appearance,
    General,
    Keyboard,
    Language,
    Entities,
    Spelling,
}

const PAGES: [(&str, Page); 6] = [
    ("Appearance", Page::Appearance),
    ("General Settings", Page::General),
    ("Keyboard Shortcuts", Page::Keyboard),
    ("Language", Page::Language),
    ("Preserve Entities", Page::Entities),
    ("Spellcheck Dictionaries", Page::Spelling),
];

const THEMES: [(&str, ThemePreference); 3] = [
    ("As the system", ThemePreference::System),
    ("Light", ThemePreference::Light),
    ("Dark", ThemePreference::Dark),
];

/// What has a colour in a source, in the order of [`crate::editor::Colours`].
const COLOURED: [&str; 6] = ["Text", "Comments", "Tags", "Attributes", "Values", "Entities"];

/// How far the sizes of the letters go.
const SIZES: std::ops::RangeInclusive<f32> = 8.0..=40.0;

pub struct Preferences {
    page: Page,
    own: prefs::Preferences,
    keyboard: Keyboard,
    lists: Lists,
    /// The dictionaries there are.
    dictionaries: Vec<String>,
    marks_wrong: bool,
    entity: String,
    said: &'static str,
    /// Whether the user looks for the program that edits chapters.
    is_browsing: bool,
}

impl Preferences {
    pub fn new(own: &prefs::Preferences, speller: &Speller) -> Preferences {
        // It takes a moment, and the first page shows them.
        fonts::look();
        Preferences {
            page: Page::Appearance,
            own: own.clone(),
            keyboard: Keyboard::default(),
            lists: Lists::new(speller.folder()),
            dictionaries: speller.names(),
            marks_wrong: speller.is_shown,
            entity: String::new(),
            said: "",
            is_browsing: false,
        }
    }

    fn appearance(&mut self, ui: &mut Ui, words: &Words) {
        let own = &mut self.own;
        let families = fonts::families();
        if families.is_none() {
            ui.ctx().request_repaint_after(Duration::from_millis(200));
        }
        let families = families.unwrap_or_default();
        let all = || families.iter().map(|(name, _)| name.as_str());
        let even =
            || families.iter().filter(|(_, is_even)| *is_even).map(|(name, _)| name.as_str());
        Grid::new("appearance").num_columns(3).spacing(vec2(12.0, 8.0)).show(ui, |ui| {
            pick(ui, words, "Theme", &mut own.theme, &THEMES);
            ui.end_row();
            face(ui, words, "Interface font", &mut own.interface, all());
            face(ui, words, "Source font", &mut own.source, even());
            let mut page = Face::default();
            page.name(&own.page_font);
            page.size = own.page_size;
            face(ui, words, "Page font", &mut page, all());
            (own.page_font, own.page_size) = (page.family, page.size);
        });
        ui.weak(words.get("The page has this font only where the book does not say another."));
        ui.add_space(8.0);
        for (label, value) in [
            ("Dark page when the window is dark", &mut own.darkens_page),
            ("Wrap long lines in the source", &mut own.wraps),
            ("Highlight Matching Tags", &mut own.pairs_tags),
            ("Make Insertion Cursor Double Width", &mut own.has_wide_cursor),
            ("BookBrowser should show full paths.", &mut own.has_full_paths),
        ] {
            ui.checkbox(value, words.get(label));
        }
        let mut is_shown = !own.hides_automation;
        ui.checkbox(&mut is_shown, words.get("Show Automation menu."));
        own.hides_automation = !is_shown;
        ui.add_space(8.0);
        Grid::new("colours").num_columns(7).spacing(vec2(12.0, 6.0)).show(ui, |ui| {
            ui.label(words.get("Colors of the source"));
            for name in COLOURED {
                ui.label(words.get(name));
            }
            ui.end_row();
            for (name, colours) in ["Light", "Dark"].into_iter().zip(&mut own.colours) {
                ui.label(words.get(name));
                for (what, colour) in COLOURED.into_iter().zip(colours) {
                    let called = format!("{}, {}", words.get(name), words.get(what));
                    ui.color_edit_button_srgb(colour).accessible_name(called);
                }
                ui.end_row();
            }
        });
        if ui.button(words.get("Usual colors")).clicked() {
            own.colours = USUAL;
        }
    }

    fn general(&mut self, ui: &mut Ui, words: &Words) {
        let own = &mut self.own;
        ui.horizontal(|ui| {
            ui.label(words.get("Create New or Empty Epubs as:"));
            ui.radio_value(&mut own.is_epub3, false, words.get("Version 2"));
            ui.radio_value(&mut own.is_epub3, true, words.get("Version 3"));
        });
        ui.horizontal(|ui| {
            ui.label(words.get("Mend Not Well Formed HTML Source Code On:"));
            ui.checkbox(&mut own.mends_on_open, words.get("Open"));
            ui.checkbox(&mut own.mends_on_save, words.get("Save"));
        });
        ui.add_space(8.0);
        for (label, value) in [
            ("May use drag and drop to add files.", &mut own.takes_drops),
            ("Epubs may access all remote resources types.", &mut own.is_online),
            ("Epubs may use javascript.", &mut own.runs_scripts),
        ] {
            ui.checkbox(value, words.get(label));
        }
        ui.weak(words.get("Allow scripts only for books that you trust."));
        ui.add_space(8.0);
        Grid::new("css levels").num_columns(2).spacing(vec2(12.0, 8.0)).show(ui, |ui| {
            let labels = [
                "EPUB2 W3C Stylesheet Validation Level:",
                "EPUB3 W3C Stylesheet Validation Level:",
            ];
            for (label, level) in labels.into_iter().zip(&mut own.css_levels) {
                let levels = CSS_LEVELS.map(|(id, name)| (name, id.to_string()));
                pick(ui, words, label, level, &levels);
                ui.end_row();
            }
        });
        ui.add_space(8.0);
        let label = words.get("Set your preferred external xhtml editor:");
        ui.label(label);
        ui.horizontal(|ui| {
            field(ui, "chapter editor", label, &mut own.chapter_editor, 480.0);
            self.is_browsing = ui.button(words.get("Browse...")).clicked();
        });
        ui.add_space(8.0);
        ui.horizontal(|ui| {
            let label = words.get("Number of clipboard history items to save (0 disables):");
            let label = ui.label(label);
            let count = DragValue::new(&mut own.kept_copies).range(0..=MOST);
            ui.add(count).labelled_by(label.id);
        });
    }

    fn language(&mut self, ui: &mut Ui, words: &Words) {
        let own = &mut self.own;
        let mut languages = vec![(words.get(THEMES[0].0), String::new())];
        languages.extend(LANGUAGES.map(|(locale, name)| (name, locale.to_string())));
        ui.horizontal(|ui| {
            // Each language keeps its name, for those who read no other.
            let label = words.get("User Interface Language:");
            pick(ui, &Words::default(), label, &mut own.language, &languages);
        });
        ui.add_space(12.0);
        let label = words.get("Default Language For Metadata:");
        ui.label(label);
        ui.horizontal(|ui| {
            language_field(ui, "book language", label, &mut own.book_language, words, 500.0);
        });
        ui.weak(words.get("Leave it empty for the language of the system."));
    }

    fn entities(&mut self, ui: &mut Ui, words: &Words) {
        ui.label(words.get("These letters are written as entities when a chapter is mended."));
        let mut going = None;
        ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
            for (place, entity) in self.own.entities.iter().enumerate() {
                ui.horizontal(|ui| {
                    let label = format!("{} {entity}", words.get("Remove"));
                    if ui.button("✖").accessible_name(&label).clicked() {
                        going = Some(place);
                    }
                    let letter = kept_letter(entity).unwrap_or_default();
                    ui.monospace(entity);
                    ui.weak(format!("{letter}  U+{:04X}", u32::from(letter)));
                });
            }
        });
        if let Some(going) = going {
            self.own.entities.remove(going);
        }
        ui.horizontal(|ui| {
            field(ui, "entity", words.get("Entity"), &mut self.entity, 160.0);
            if ui.button(words.get("Add")).clicked() {
                let new = self.entity.trim().to_string();
                self.said = if kept_letter(&new).is_none() {
                    "This is not an entity of one letter, such as &#160; or &mdash;."
                } else {
                    if !self.own.entities.contains(&new) {
                        self.own.entities.push(new);
                    }
                    self.entity.clear();
                    ""
                };
            }
            if ui.button(words.get("Usual ones")).clicked() {
                self.own.entities = vec![KEPT.into()];
            }
        });
        ui.label(words.get(self.said));
        ui.weak(words.get("EPUB 3 has only the ones with numbers."));
    }

    fn spelling(&mut self, ui: &mut Ui, words: &Words) {
        ui.checkbox(&mut self.marks_wrong, words.get("Highlight Misspelled Words"));
        ui.checkbox(&mut self.own.spells_numbers, words.get("Check Numbers"));
        let mut dictionaries = vec![("None", String::new())];
        dictionaries.extend(self.dictionaries.iter().map(|name| (name.as_str(), name.clone())));
        ui.horizontal(|ui| {
            let label = "Secondary Language Dictionary:";
            pick(ui, words, label, &mut self.own.second_dictionary, &dictionaries);
        });
        ui.separator();
        self.lists.show(ui, words, &mut self.own);
    }
}

/// One of some values, by their names.
fn pick<T: Clone + PartialEq>(
    ui: &mut Ui,
    words: &Words,
    label: &str,
    value: &mut T,
    choices: &[(&str, T)],
) {
    let named = ui.label(words.get(label));
    let present = choices.iter().find(|(_, choice)| choice == value);
    let present = present.map_or("…", |(name, _)| words.get(name));
    let combo = ComboBox::from_id_salt(label).width(240.0).height(540.0).selected_text(present);
    let combo = combo.show_ui(ui, |ui| {
        for (name, choice) in choices {
            ui.selectable_value(value, choice.clone(), words.get(name));
        }
    });
    combo.response.labelled_by(named.id);
}

/// A row of a grid with a font and its size.
fn face<'a>(
    ui: &mut Ui,
    words: &Words,
    label: &str,
    face: &mut Face,
    families: impl Iterator<Item = &'a str>,
) {
    let named = ui.label(words.get(label));
    let usual = words.get("The usual one");
    let present = if face.family.is_empty() { usual } else { face.family.as_str() }.to_string();
    let combo = ComboBox::from_id_salt(label).width(240.0).height(540.0).selected_text(present);
    let combo = combo.show_ui(ui, |ui| {
        let mut chosen = None;
        if ui.selectable_label(face.family.is_empty(), usual).clicked() {
            chosen = Some("");
        }
        for family in families {
            if ui.selectable_label(face.family == family, family).clicked() {
                chosen = Some(family);
            }
        }
        if let Some(chosen) = chosen {
            face.name(chosen);
        }
    });
    combo.response.labelled_by(named.id);
    let size = DragValue::new(&mut face.size).range(SIZES).speed(0.1).max_decimals(0).suffix(" px");
    let called = format!("{}, {}", words.get(label), words.get("size"));
    ui.add(size).accessible_name(called);
    ui.end_row();
}

impl Dialog for Preferences {
    fn title(&self) -> &'static str {
        "Preferences..."
    }

    fn width(&self) -> f32 {
        900.0
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        let height = (ui.ctx().content_rect().height() - 180.0).clamp(240.0, 520.0);
        let size = vec2(ui.available_width(), height);
        ui.allocate_ui_with_layout(size, Layout::left_to_right(Align::TOP), |ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.text_style_height(&TextStyle::Body) * 12.0);
                for (name, page) in PAGES {
                    if ui.selectable_label(self.page == page, words.get(name)).clicked() {
                        (self.page, self.said) = (page, "");
                        self.keyboard.rest();
                    }
                }
            });
            ui.separator();
            ui.vertical(|ui| {
                ScrollArea::vertical()
                    .id_salt(Id::unique(("preferences", self.page as u8)))
                    .max_height(height)
                    .min_scrolled_height(height)
                    .auto_shrink(false)
                    .show(ui, |ui| match self.page {
                        Page::Appearance => self.appearance(ui, words),
                        Page::General => self.general(ui, words),
                        Page::Keyboard => self.keyboard.show(ui, words, &mut self.own.keys, height),
                        Page::Language => self.language(ui, words),
                        Page::Entities => self.entities(ui, words),
                        Page::Spelling => self.spelling(ui, words),
                    });
            });
        });
    }

    fn follow_up(&mut self, studio: &mut Studio, _: &Context) -> Result<(), String> {
        if std::mem::take(&mut self.is_browsing)
            && let Some(program) = (studio.ask)(&studio.words, Ask::Program).pop()
        {
            self.own.chapter_editor = program.to_string_lossy().into_owned();
        }
        Ok(())
    }

    fn accept(&mut self, studio: &mut Studio, _: &Context) -> Result<(), String> {
        self.lists.write()?;
        studio.speller.is_shown = self.marks_wrong;
        studio.adopt(self.own.clone());
        Ok(())
    }
}
