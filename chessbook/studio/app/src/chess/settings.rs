//! How a book is made out of games: the form that the import and the style of
//! the book share.

use eframe::egui::{Checkbox, ComboBox, DragValue, Grid, Response, TextEdit, Ui, Widget};
use sigil_chess::core::san::PIECE_LETTERS;
use sigil_chess::json::float_number;
use sigil_chess::layout::basic::DiagramMode;
use sigil_chess::layout::book::BookSpec;
use sigil_chess::layout::indexes::INDEX_KINDS;
use sigil_chess::layout::templates::TEMPLATES;
use sigil_chess::render::fontprofile::available_profiles;

use crate::lang::Words;

const LANGUAGES: [(&str, &str); 8] = [
    ("en", "English"),
    ("pt", "Portuguese"),
    ("es", "Spanish"),
    ("de", "German"),
    ("fr", "French"),
    ("it", "Italian"),
    ("nl", "Dutch"),
    ("ru", "Russian"),
];

const CASTLING: [(&str, &str); 2] = [("O-O", "O-O"), ("0-0", "0-0")];

pub const ORIENTATIONS: [(&str, &str); 2] =
    [("white", "White at the bottom"), ("black", "Black at the bottom")];

const MODES: [(DiagramMode, &str); 3] = [
    (DiagramMode::Svg, "Vector images — works everywhere"),
    (DiagramMode::Font, "Chess font — smaller, needs the font"),
    (DiagramMode::Hybrid, "Chess font, with images as a fallback"),
];

const CHAPTERS: [(&str, &str); 3] = [
    ("none", "One sequence, no chapters"),
    ("header", "Group by a PGN tag"),
    ("count", "Every N games"),
];

const TAGS: [&str; 8] = ["Event", "Site", "Round", "White", "Black", "ECO", "Date", "Annotator"];

const INDEXES: [(&str, &str); 6] = [
    ("players", "Players"),
    ("openings", "Openings (ECO)"),
    ("games", "Games"),
    ("endgames", "Endgames"),
    ("themes", "Themes"),
    ("positions", "Positions"),
];

const ECO: [(&str, &str); 3] = [
    ("missing", "Only when the game has no ECO tag"),
    ("always", "Always, replacing the tag"),
    ("never", "Never"),
];

pub struct Settings {
    pub spec: BookSpec,
    fonts: Vec<String>,
}

impl Settings {
    pub fn new(spec: BookSpec) -> Settings {
        let mut fonts: Vec<String> = available_profiles().into_keys().collect();
        fonts.sort_unstable();
        Settings { spec, fonts }
    }

    pub fn show(&mut self, ui: &mut Ui, words: &Words) {
        ui.columns(2, |columns| {
            let [left, right] = columns else { return };
            left.push_id("left", |ui| self.left(ui, words));
            right.push_id("right", |ui| self.right(ui, words));
        });
    }

    fn left(&mut self, ui: &mut Ui, words: &Words) {
        let spec = &mut self.spec;
        group(ui, words, "Book", |ui| {
            row(ui, words, "Title:", |ui| {
                let hint = words.get("taken from the games if left empty");
                ui.add(TextEdit::singleline(&mut spec.title).hint_text(hint))
            });
            row(ui, words, "Author:", |ui| ui.text_edit_singleline(&mut spec.author));
            row(ui, words, "Language:", |ui| {
                ui.text_edit_singleline(&mut spec.language)
                    .on_hover_text(words.get("The language the book's prose is in"))
            });
        });
        group(ui, words, "Design", |ui| {
            row(ui, words, "Template:", |ui| {
                let templates = TEMPLATES.iter().map(|it| (it.identifier, it.display_name));
                choose(ui, words, "template", &mut spec.template, templates)
            });
        });
        let template = TEMPLATES.iter().find(|template| template.identifier == spec.template);
        ui.weak(template.map_or("", |template| template.description));
        group(ui, words, "Notation", |ui| {
            row(ui, words, "Piece letters:", |ui| {
                let mut codes: Vec<&str> = PIECE_LETTERS.iter().map(|(code, _)| *code).collect();
                codes.sort_unstable();
                let codes = codes.into_iter().map(|code| {
                    let known = LANGUAGES.iter().find(|(known, _)| *known == code);
                    (code, known.map_or(code, |(_, name)| name))
                });
                choose(ui, words, "notation", &mut spec.notation_language, codes)
            });
            row(ui, words, "Castling:", |ui| {
                choose(ui, words, "castling", &mut spec.castling, CASTLING)
            });
        });
        check(ui, words, true, &mut spec.figurine, "Figurine notation (♘f3 rather than Nf3)");
        check(
            ui,
            words,
            spec.figurine,
            &mut spec.figurine_font,
            "Draw figurines with the chess font (Informator style)",
        )
        .on_hover_text(words.get(
            "Uses the chess font chosen under Diagrams instead of the Unicode symbols. The move \
             still reads \"Nf3\" when the book is searched or copied — only the drawing changes.",
        ));
        ui.add_space(6.0);
        ui.strong(words.get("Indexes"));
        Grid::new("indexes").num_columns(2).show(ui, |ui| {
            for (place, (kind, name)) in INDEXES.into_iter().enumerate() {
                let mut is_wanted = spec.indexes.iter().any(|wanted| wanted == kind);
                if check(ui, words, true, &mut is_wanted, name).changed() {
                    // In the order the core has them, whatever the order of the clicks.
                    let present = std::mem::take(&mut spec.indexes);
                    let stays = |it: &&&str| {
                        if **it == kind { is_wanted } else { present.iter().any(|one| one == **it) }
                    };
                    spec.indexes =
                        INDEX_KINDS.iter().filter(stays).map(|it| it.to_string()).collect();
                }
                if place % 2 == 1 {
                    ui.end_row();
                }
            }
        });
    }

    fn right(&mut self, ui: &mut Ui, words: &Words) {
        let spec = &mut self.spec;
        let is_drawn = !spec.translation_mode;
        let has_font = is_drawn && spec.diagram_mode.starts_with("font");
        group(ui, words, "Diagrams", |ui| {
            row(ui, words, "Mode:", |ui| {
                let modes = MODES.map(|(mode, name)| (mode.name(), name));
                ui.add_enabled_ui(is_drawn, |ui| {
                    choose(ui, words, "mode", &mut spec.diagram_mode, modes)
                })
                .inner
            });
            row(ui, words, "Size:", |ui| {
                let mut size = spec.diagram_size_mm.as_f64().unwrap_or(0.0);
                let field = DragValue::new(&mut size).range(0.0..=160.0).speed(0.5);
                let field = or_words(field, words.get("template default"), " mm", 1);
                let field = ui.add_enabled(is_drawn, field);
                if field.changed() {
                    spec.diagram_size_mm = float_number((size * 10.0).round() / 10.0);
                }
                field
            });
            row(ui, words, "Orientation:", |ui| {
                ui.add_enabled_ui(is_drawn, |ui| {
                    choose(ui, words, "side", &mut spec.diagram_orientation, ORIENTATIONS)
                })
                .inner
            });
            row(ui, words, "Automatic every:", |ui| {
                let field = DragValue::new(&mut spec.auto_diagram_every).range(0..=200).speed(0.2);
                let field = or_words(field, words.get("only where asked"), "", 0);
                ui.add_enabled(is_drawn, field).on_hover_text(
                    words.get("Add a diagram every N plies, on top of the ones the games ask for"),
                )
            });
            row(ui, words, "Chess font:", |ui| {
                let fonts = self.fonts.iter().map(|font| (font.as_str(), font.as_str()));
                let is_used = has_font || spec.figurine_font;
                ui.add_enabled_ui(is_used, |ui| {
                    choose(ui, words, "font", &mut spec.font_profile, fonts)
                })
                .inner
            });
        });
        check(ui, words, is_drawn, &mut spec.diagram_coordinates, "Show coordinates");
        check(ui, words, has_font, &mut spec.embed_font, "Embed the chess font").on_hover_text(
            words.get(
                "Without this, readers see the diagrams only if they happen to have the font \
                 installed",
            ),
        );
        check(
            ui,
            words,
            true,
            &mut spec.translation_mode,
            "Prepare for online translation (protect headers; add diagrams later)",
        )
        .on_hover_text(words.get(
            "Creates a translator-safe EPUB without diagrams. Use Rebuild Book from PGN after \
             translation to restore headers and generate Chess Merida diagrams.",
        ));
        group(ui, words, "Chapters", |ui| {
            let chapters = &mut spec.chapters;
            row(ui, words, "Group:", |ui| {
                choose(ui, words, "chapters", &mut chapters.mode, CHAPTERS)
            });
            row(ui, words, "By tag:", |ui| {
                ui.add_enabled_ui(chapters.mode == "header", |ui| {
                    let tags = TAGS.map(|tag| (tag, tag));
                    let tag = &mut chapters.header;
                    ui.horizontal(|ui| {
                        let field = ui.add(TextEdit::singleline(tag).desired_width(90.0));
                        choose(ui, words, "tag", tag, tags).accessible_name(words.get("By tag:"));
                        field
                    })
                    .inner
                })
                .inner
            });
            row(ui, words, "Games per chapter:", |ui| {
                let field = DragValue::new(&mut chapters.size).range(1..=500).speed(0.5);
                ui.add_enabled(chapters.mode == "count", field)
            });
        });
        group(ui, words, "Source and classification", |ui| {
            row(ui, words, "Derive ECO codes:", |ui| {
                choose(ui, words, "eco", &mut spec.classify_eco, ECO).on_hover_text(words.get(
                    "A published source usually knows its own openings better than a table does, \
                     so its tag is kept unless you say otherwise",
                ))
            });
        });
        let keep = "Keep the PGN inside the book, so it can be rebuilt";
        check(ui, words, true, &mut spec.keep_source, keep);
    }
}

fn group(ui: &mut Ui, words: &Words, name: &str, rows: impl FnOnce(&mut Ui)) {
    ui.add_space(6.0);
    ui.strong(words.get(name));
    Grid::new(name).num_columns(2).show(ui, rows);
}

/// A field after its name.
pub fn row(ui: &mut Ui, words: &Words, name: &str, field: impl FnOnce(&mut Ui) -> Response) {
    let label = ui.label(words.get(name));
    field(ui).labelled_by(label.id);
    ui.end_row();
}

pub fn check(
    ui: &mut Ui,
    words: &Words,
    is_enabled: bool,
    value: &mut bool,
    name: &str,
) -> Response {
    ui.add_enabled_ui(is_enabled, |ui| Checkbox::new(value, words.get(name)).ui(ui)).inner
}

/// One of several values, by their names in English.
pub fn choose<'a>(
    ui: &mut Ui,
    words: &Words,
    id: &str,
    value: &mut String,
    options: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Response {
    let options: Vec<_> = options.into_iter().collect();
    let present = options.iter().find(|(code, _)| code == value);
    let present = present.map_or(value.as_str(), |(_, name)| words.get(name)).to_string();
    let mut is_changed = false;
    let combo = ComboBox::from_id_salt(id).width(200.0).selected_text(present);
    let mut response = combo
        .show_ui(ui, |ui| {
            for (code, name) in options {
                is_changed |=
                    ui.selectable_value(value, code.to_string(), words.get(name)).changed();
            }
        })
        .response;
    if is_changed {
        response.mark_changed();
    }
    response
}

/// A number that says something else when it is zero.
pub fn or_words<'a>(
    field: DragValue<'a>,
    zero: &str,
    unit: &'a str,
    places: usize,
) -> DragValue<'a> {
    let zero = zero.to_string();
    let field = field.custom_formatter(move |number, _| {
        if number == 0.0 { zero.clone() } else { format!("{number:.places$}{unit}") }
    });
    field.custom_parser(move |text| text.trim().trim_end_matches(unit.trim()).trim().parse().ok())
}

#[cfg(test)]
mod tests {
    use sigil_chess::json::json;

    use super::*;

    #[test]
    fn the_form_offers_everything_the_core_has() {
        assert_eq!(MODES.map(|(mode, _)| mode), DiagramMode::ALL);
        assert_eq!(INDEXES.map(|(kind, _)| kind), INDEX_KINDS);
        for (mode, _) in ECO {
            let spec = BookSpec::from_project(&json!({"classify_eco": mode})).unwrap();
            assert_eq!(spec.classify_eco, mode);
        }
    }
}
