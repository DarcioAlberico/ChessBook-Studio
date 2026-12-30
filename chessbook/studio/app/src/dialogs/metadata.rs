//! What the book says of itself: its title, who wrote it, its dates.

use std::collections::BTreeMap;
use std::fmt::Debug;
use std::hash::Hash;
use std::sync::LazyLock;

use eframe::egui::{Align, Button, ComboBox, Context, Layout, ScrollArea, Ui, vec2};
use studio_book::metadata::{Detail, Entry, Form};
use studio_book::{Book, now};

use super::{Dialog, field};
use crate::Studio;
use crate::lang::Words;

pub struct Metadata {
    entries: Vec<Entry>,
    is_epub3: bool,
    selected: usize,
    custom: Option<Custom>,
    language: String,
}

/// The name of what this program does not know, while the user writes it.
struct Custom {
    name: String,
    /// Whether it is to be said of the selected entry.
    is_detail: bool,
}

/// What can be added, by code, and its name.
type Known = (&'static str, &'static str);

const ELEMENTS_3: [Known; 26] = [
    ("dc:creator-aut", "Author"),
    ("dc:title", "Title"),
    ("dc:creator", "Creator"),
    ("dc:contributor", "Contributor"),
    ("dc:subject", "Subject"),
    ("dc:description", "Description"),
    ("dc:publisher", "Publisher"),
    ("dc:date", "Date Published"),
    ("dcterms:created", "Date Created"),
    ("dcterms:modified", "Date Modified"),
    ("dc:type", "Type"),
    ("dc:format", "Format"),
    ("dc:source", "Source"),
    ("dc:language", "Language"),
    ("dc:relation", "Related To"),
    ("dc:coverage", "Coverage"),
    ("dc:rights", "Rights"),
    ("belongs-to-collection", "Belongs to a Collection"),
    ("dc:identifier-doi", "Identifier: DOI"),
    ("dc:identifier-isbn", "Identifier: ISBN"),
    ("dc:identifier-issn", "Identifier: ISSN"),
    ("dc:identifier-uuid", "Identifier: UUID"),
    ("dc:identifier-amazon", "Identifier: ASIN"),
    ("dc:identifier", "Identifier: Custom"),
    ("schema:accessibilitySummary", "Accessibility Summary"),
    ("", "Custom Element"),
];
const ELEMENTS_2: [Known; 27] = [
    ("dc:creator-aut", "Author"),
    ("dc:title", "Title"),
    ("dc:creator", "Creator"),
    ("dc:contributor", "Contributor"),
    ("dc:subject", "Subject"),
    ("dc:description", "Description"),
    ("dc:publisher", "Publisher"),
    ("dc:date", "Date"),
    ("dc:date-publication", "Date: Publication"),
    ("dc:date-creation", "Date: Creation"),
    ("dc:date-modification", "Date: Modification"),
    ("dc:type", "Type"),
    ("dc:format", "Format"),
    ("dc:source", "Source"),
    ("dc:language", "Language"),
    ("dc:relation", "Relation"),
    ("dc:coverage", "Coverage"),
    ("dc:rights", "Rights"),
    ("dc:identifier-doi", "Identifier: DOI"),
    ("dc:identifier-isbn", "Identifier: ISBN"),
    ("dc:identifier-issn", "Identifier: ISSN"),
    ("dc:identifier-uuid", "Identifier: UUID"),
    ("dc:identifier-amazon", "Identifier: ASIN"),
    ("dc:identifier", "Identifier: Custom"),
    ("calibre:series", "Series"),
    ("calibre:series_index", "Series Index"),
    ("", "Custom Element"),
];
const DETAILS_3: [Known; 21] = [
    ("id", "Id Attribute"),
    ("xml:lang", "XML Language"),
    ("dir:rtl", "Uses Right To Left Text"),
    ("dir:ltr", "Uses Left to Right Text"),
    ("title-type:main", "Title: Main Title"),
    ("title-type:subtitle", "Title: Subtitle"),
    ("title-type:short", "Title: Short Title"),
    ("title-type:collection", "Title: Collection Title"),
    ("title-type:edition", "Title: Edition Title"),
    ("title-type:expanded", "Title: Expanded Title"),
    ("alternate-script", "Alternate Script"),
    ("collection-type:set", "Collection is a Set"),
    ("collection-type:series", "Collection is a Series"),
    ("display-seq", "Display Sequence"),
    ("file-as", "File As"),
    ("group-position", "Position In Group"),
    ("identifier-type", "Identifier Type"),
    ("role", "Role"),
    ("scheme", "Scheme"),
    ("source-of", "Source of Pagination"),
    ("", "Custom Property"),
];
const DETAILS_2: [Known; 7] = [
    ("id", "Id Attribute"),
    ("xml:lang", "XML Language"),
    ("opf:file-as", "File As"),
    ("opf:role", "Role"),
    ("opf:scheme", "Scheme"),
    ("opf:event", "Event"),
    ("", "Custom Property"),
];
/// What is only seen in a book, with no way to add it alone.
const OTHERS: [Known; 5] = [
    ("altlang", "Alternate Language"),
    ("title-type", "Title Type"),
    ("collection-type", "Collection Type"),
    ("dir", "Text Direction"),
    ("cover", "Cover Image"),
];

/// Who did what in a book, by the codes of the Library of Congress.
static ROLES: LazyLock<Vec<Known>> = LazyLock::new(|| table(include_str!("relators.txt")));
static LANGUAGES: LazyLock<Vec<Known>> = LazyLock::new(|| table(include_str!("languages.txt")));

fn table(text: &'static str) -> Vec<Known> {
    text.lines().filter_map(|line| line.split_once('\t')).collect()
}

/// The values something is chosen from, if it is of the kind that is.
fn choices(name: &str) -> &'static [Known] {
    match name {
        "dc:language" | "xml:lang" | "altlang" => &LANGUAGES,
        "role" | "opf:role" => &ROLES,
        "title-type" => &[
            ("main", "main"),
            ("subtitle", "subtitle"),
            ("short", "short"),
            ("collection", "collection"),
            ("edition", "edition"),
            ("expanded", "expanded"),
        ],
        "collection-type" => &[("set", "set"), ("series", "series")],
        "dir" => &[("ltr", "ltr"), ("rtl", "rtl")],
        "opf:event" => &[
            ("publication", "Publication"),
            ("creation", "Creation"),
            ("modification", "Modification"),
        ],
        "opf:scheme" => &[
            ("DOI", "DOI"),
            ("ISBN", "ISBN"),
            ("ISSN", "ISSN"),
            ("UUID", "UUID"),
            ("AMAZON", "AMAZON"),
        ],
        _ => &[],
    }
}

/// `Portuguese - Brazil` in the words of the user.
fn translated(words: &Words, name: &str) -> String {
    name.split(" - ").map(|part| words.get(part)).collect::<Vec<_>>().join(" - ")
}

/// The entry a code of the lists stands for, with what it begins as.
fn new_entry(code: &str, is_epub3: bool, now: &str, language: &str) -> Entry {
    let today = now.split('T').next().unwrap_or(now);
    let element =
        |name: &str, value: &str, details| Entry::new(Form::Element, name, value, details);
    let property = |value: &str| Entry::new(Form::Property, code, value, Vec::new());
    match code {
        "dc:creator-aut" => element("dc:creator", "", new_details("role", is_epub3)),
        "dc:language" => element(code, language, Vec::new()),
        "dc:date" => element(code, today, Vec::new()),
        "dcterms:created" => property(today),
        "dcterms:modified" => property(now),
        _ => match code.split_once('-') {
            Some(("dc:date", event)) => {
                element("dc:date", today, vec![Detail::new("opf:event", event)])
            }
            Some(("dc:identifier", scheme)) => {
                if is_epub3 {
                    element("dc:identifier", &format!("urn:{scheme}:"), Vec::new())
                } else {
                    let scheme = Detail::new("opf:scheme", &scheme.to_uppercase());
                    element("dc:identifier", "", vec![scheme])
                }
            }
            _ if code.starts_with("dc:") => element(code, "", Vec::new()),
            _ if is_epub3 => property(""),
            _ => Entry::new(Form::Name, code, "", Vec::new()),
        },
    }
}

fn new_details(code: &str, is_epub3: bool) -> Vec<Detail> {
    match code {
        "role" | "opf:role" if !is_epub3 => vec![Detail::new("opf:role", "aut")],
        "role" => vec![Detail::new("role", "aut"), Detail::new("scheme", "marc:relators")],
        "alternate-script" => vec![Detail::new(code, ""), Detail::new("altlang", "")],
        "identifier-type" => vec![Detail::new(code, ""), Detail::new("scheme", "")],
        "display-seq" | "group-position" => vec![Detail::new(code, "1")],
        "source-of" => vec![Detail::new(code, "pagination")],
        "opf:event" => vec![Detail::new(code, "publication")],
        _ => match code.split_once(':') {
            Some((name @ ("title-type" | "collection-type" | "dir"), value)) => {
                vec![Detail::new(name, value)]
            }
            _ => vec![Detail::new(code, "")],
        },
    }
}

/// Whether an element or an attribute may be called so.
fn is_name(name: &str) -> bool {
    let is_part = |part: &str| {
        part.starts_with(|letter: char| letter.is_alphabetic() || letter == '_')
            && part.chars().all(|letter| letter.is_alphanumeric() || "_-.".contains(letter))
    };
    name.split(':').count() <= 2 && name.split(':').all(is_part)
}

impl Metadata {
    /// `language` is the one of what is added.
    pub fn new(book: &Book, language: String) -> Metadata {
        Metadata {
            // One that cannot be read has said so before.
            entries: book.metadata().unwrap_or_default(),
            is_epub3: book.package().is_epub3(),
            selected: 0,
            custom: None,
            language,
        }
    }

    fn elements(&self) -> &'static [Known] {
        if self.is_epub3 { &ELEMENTS_3 } else { &ELEMENTS_2 }
    }

    fn details(&self) -> &'static [Known] {
        if self.is_epub3 { &DETAILS_3 } else { &DETAILS_2 }
    }

    /// Adds an entry after the selected one, and selects it.
    fn add(&mut self, code: &str) {
        let place = (self.selected + 1).min(self.entries.len());
        self.entries.insert(place, new_entry(code, self.is_epub3, &now(), &self.language));
        self.selected = place;
    }

    fn add_detail(&mut self, code: &str) {
        if let Some(entry) = self.entries.get_mut(self.selected) {
            entry.details.extend(new_details(code, self.is_epub3));
        }
    }

    fn commands(&mut self, ui: &mut Ui, words: &Words) {
        let (elements, details) = (self.elements(), self.details());
        let has_entry = self.selected < self.entries.len();
        ui.horizontal_wrapped(|ui| {
            for (label, known, is_detail) in
                [("Add Metadata", elements, false), ("Add Property", details, true)]
            {
                let mut chosen = None;
                ui.add_enabled_ui(has_entry || !is_detail, |ui| {
                    ui.menu_button(words.get(label), |ui| {
                        ScrollArea::vertical().max_height(360.0).show(ui, |ui| {
                            for (code, name) in known {
                                if ui.button(words.get(name)).clicked() {
                                    chosen = Some(*code);
                                    ui.close();
                                }
                            }
                        });
                    });
                });
                match chosen {
                    Some("") => self.custom = Some(Custom { name: String::new(), is_detail }),
                    Some(code) if is_detail => self.add_detail(code),
                    Some(code) => self.add(code),
                    None => {}
                }
            }
            let at = self.selected;
            let up = Button::new(words.get("Move Up"));
            if ui.add_enabled(at > 0 && has_entry, up).clicked() {
                self.entries.swap(at - 1, at);
                self.selected -= 1;
            }
            let down = Button::new(words.get("Move Down"));
            if ui.add_enabled(at + 1 < self.entries.len(), down).clicked() {
                self.entries.swap(at, at + 1);
                self.selected += 1;
            }
        });
        let Some(Custom { name, is_detail }) = &mut self.custom else { return };
        let is_detail = *is_detail;
        let mut done = None;
        ui.horizontal(|ui| {
            let label = words.get(if is_detail { "Custom Property" } else { "Custom Element" });
            ui.label(label);
            field(ui, "custom", label, name, 240.0);
            let add = Button::new(words.get("Add"));
            if ui.add_enabled(is_name(name.trim()), add).clicked() {
                done = Some(name.trim().to_string());
            }
        });
        if let Some(name) = done {
            self.custom = None;
            if is_detail {
                self.add_detail(&name);
            } else {
                self.add(&name);
            }
        }
    }
}

/// How a name of the package document is called.
fn called(words: &Words, lists: [&[Known]; 2], name: &str) -> String {
    let mut known = lists.into_iter().flatten();
    let known = known.find(|(code, _)| *code == name).map(|(_, label)| words.get(label));
    known.unwrap_or(name).to_string()
}

/// A value, with the ones it is chosen from if there are any.
fn edit(
    ui: &mut Ui,
    id: (usize, usize),
    label: &str,
    name: &str,
    value: &mut String,
    words: &Words,
) {
    let choices = choices(name);
    let left = ui.available_width() - 40.0;
    if choices.is_empty() {
        field(ui, id, label, value, left);
        return;
    }
    choose(ui, id, label, value, choices, words, left);
}

/// A language, by its code or its name.
pub fn language_field(
    ui: &mut Ui,
    id: &str,
    label: &str,
    value: &mut String,
    words: &Words,
    width: f32,
) {
    choose(ui, id, label, value, &LANGUAGES, words, width);
}

/// A value with what it may be, in this width.
fn choose(
    ui: &mut Ui,
    id: impl Hash + Debug + Copy,
    label: &str,
    value: &mut String,
    choices: &[Known],
    words: &Words,
    left: f32,
) {
    field(ui, id, label, value, 90.0);
    let present = choices.iter().find(|(code, _)| code == value);
    let present = present.map_or("…".to_string(), |(_, name)| translated(words, name));
    let combo = ComboBox::from_id_salt(("choice", id)).width(left - 110.0).selected_text(present);
    let combo = combo.show_ui(ui, |ui| {
        let mut named: Vec<(&str, String)> =
            choices.iter().map(|(code, name)| (*code, translated(words, name))).collect();
        named.sort_by_key(|(_, name)| name.to_lowercase());
        for (code, name) in named {
            if ui.selectable_label(value == code, name).clicked() {
                *value = code.to_string();
            }
        }
    });
    combo.response.accessible_name(label);
}

impl Dialog for Metadata {
    fn title(&self) -> &'static str {
        "Metadata"
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        self.commands(ui, words);
        ui.add_space(4.0);
        let (elements, details) = (self.elements(), self.details());
        let height = (ui.ctx().content_rect().height() - 260.0).max(120.0);
        let (mut selected, mut gone, mut gone_detail) = (None, None, None);
        let remove = |ui: &mut Ui| {
            let button = ui.small_button("×").on_hover_text(words.get("Remove"));
            button.accessible_name(words.get("Remove")).clicked()
        };
        let area = ScrollArea::vertical()
            .max_height(height)
            .min_scrolled_height(height)
            .auto_shrink([false, true]);
        area.show(ui, |ui| {
            for (place, entry) in self.entries.iter_mut().enumerate() {
                let label = called(words, [elements, &OTHERS], &entry.name);
                ui.horizontal(|ui| {
                    let name = Button::selectable(place == self.selected, &label).truncate();
                    let size = vec2(200.0, ui.spacing().interact_size.y);
                    let row = Layout::left_to_right(Align::Center);
                    let name = ui.allocate_ui_with_layout(size, row, |ui| {
                        ui.set_min_width(size.x);
                        ui.add(name)
                    });
                    if name.inner.on_hover_text(&entry.name).clicked() {
                        selected = Some(place);
                    }
                    edit(ui, (place, 0), &label, &entry.name, &mut entry.value, words);
                    // Without it the book would not be one.
                    if !entry.is_identifier && remove(ui) {
                        gone = Some(place);
                    }
                });
                for (row, Detail { name, value, .. }) in entry.details.iter_mut().enumerate() {
                    ui.horizontal(|ui| {
                        ui.add_space(32.0);
                        let label = called(words, [details, &OTHERS], name);
                        let size = vec2(168.0, ui.spacing().interact_size.y);
                        ui.allocate_ui(size, |ui| {
                            ui.set_min_width(size.x);
                            ui.label(&label).on_hover_text(&*name);
                        });
                        edit(ui, (place, row + 1), &label, name, value, words);
                        if !(entry.is_identifier && name == "id") && remove(ui) {
                            gone_detail = Some((place, row));
                        }
                    });
                }
            }
        });
        if let Some(place) = selected {
            self.selected = place;
        }
        if let Some((place, row)) = gone_detail {
            self.entries[place].details.remove(row);
        }
        if let Some(place) = gone {
            self.entries.remove(place);
            self.selected = self.selected.min(self.entries.len().saturating_sub(1));
        }
    }

    fn accept(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        studio.alter(ctx, &BTreeMap::new(), |book| book.set_metadata(&self.entries))?;
        studio.say("Metadata edited.");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_added_begins_with_what_is_usual() {
        let now = "2026-12-26T09:30:00Z";
        let said = |code, is_epub3| {
            let entry = new_entry(code, is_epub3, now, "pt-BR");
            let details = entry.details.iter().map(|it| format!(" {}={}", it.name, it.value));
            format!("{}={}{}", entry.name, entry.value, details.collect::<String>())
        };
        for (code, new, old) in [
            (
                "dc:creator-aut",
                "dc:creator= role=aut scheme=marc:relators",
                "dc:creator= opf:role=aut",
            ),
            ("dc:language", "dc:language=pt-BR", "dc:language=pt-BR"),
            ("dc:date", "dc:date=2026-12-26", "dc:date=2026-12-26"),
            ("dc:identifier-isbn", "dc:identifier=urn:isbn:", "dc:identifier= opf:scheme=ISBN"),
        ] {
            assert_eq!((said(code, true).as_str(), said(code, false).as_str()), (new, old));
        }
        assert_eq!(said("dcterms:modified", true), format!("dcterms:modified={now}"));
        assert_eq!(said("dc:date-creation", false), "dc:date=2026-12-26 opf:event=creation");
        assert_eq!(new_entry("calibre:series", false, now, "").form, Form::Name);
        assert_eq!(new_entry("belongs-to-collection", true, now, "").form, Form::Property);
    }

    #[test]
    fn the_lists_have_the_usual_names() {
        let has = |name, code, called| choices(name).contains(&(code, called));
        assert!(has("role", "aut", "Author") && has("dc:language", "pt-BR", "Portuguese - Brazil"));
        assert!(ROLES.len() > 200 && LANGUAGES.len() > 150);
        let words = Words::new("pt-BR");
        assert_eq!(translated(&words, "Portuguese - Brazil"), "Português - Brasil");
    }

    #[test]
    fn only_names_that_can_be_written_are_taken() {
        for name in ["dc:title", "ibooks:version", "a", "_x.y-1"] {
            assert!(is_name(name), "{name}");
        }
        for name in ["", "a b", "1a", "a:", ":a", "a:b:c", "<a>"] {
            assert!(!is_name(name), "{name}");
        }
    }
}
