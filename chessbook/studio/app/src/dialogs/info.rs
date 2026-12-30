//! All there is to know of some files.

use eframe::egui::{Context, Label, ScrollArea, Ui};
use studio_book::contents::Target;
use studio_book::{Book, Hiding, Kind, path};

use super::Dialog;
use crate::lang::Words;
use crate::spelling::Speller;
use crate::{Studio, reports, spelling};

pub struct Info(Vec<File>);

struct File {
    path: String,
    /// The name of each thing, in English, and what it is.
    facts: Vec<(&'static str, Vec<String>)>,
}

impl Info {
    pub fn new(book: &Book, speller: &Speller, words: &Words, files: &[String]) -> Info {
        let file = |path: &String| File {
            path: path.clone(),
            facts: facts(book, speller, words, path).unwrap_or_default(),
        };
        Info(files.iter().map(file).collect())
    }
}

fn facts(
    book: &Book,
    speller: &Speller,
    words: &Words,
    path: &str,
) -> Option<Vec<(&'static str, Vec<String>)>> {
    let one = |fact: &str| vec![fact.to_string()];
    let folder = match path::folder(path).trim_end_matches('/') {
        "" => words.get("(top of the book)"),
        folder => folder,
    };
    let size = book.bytes(path)?.len() as f64 / 1024.0;
    let mut facts = vec![
        ("FileName", one(path::name(path))),
        ("Folder", one(folder)),
        ("Media Type", one(book.media_type(path))),
        ("File Size(kb)", vec![format!("{size:.2}")]),
        ("Epub Version", one(&book.package().version)),
    ];
    let kind = book.kind(path);
    match kind {
        Kind::Chapter => facts.extend(of_chapter(book, speller, words, path)?),
        Kind::Font => {
            let hiding = match book.hiding(path) {
                None => "None",
                Some(Hiding::Adobe) => "Use Adobe's Method",
                Some(Hiding::Idpf) => "Use IDPF's Method",
            };
            let family = family(&book.bytes(path)?);
            let family = family.unwrap_or_else(|| words.get("No reliable font data").into());
            facts.push(("Description", vec![family]));
            facts.push(("Obfuscation Algorithm", one(words.get(hiding))));
        }
        Kind::Image | Kind::Drawing => {
            let said = match reports::measure(book, path) {
                Some((width, height, colours)) => {
                    format!("{width} × {height} px {}", words.get(colours))
                }
                None => words.get("The image cannot be read.").to_string(),
            };
            facts.push(("Description", one(said.trim())));
        }
        _ => {}
    }
    // Of who shows it, in place of the ones it shows.
    if matches!(kind, Kind::Image | Kind::Drawing | Kind::Style | Kind::Font | Kind::Script) {
        let users = book.linking_to(&[path.to_string()]);
        facts.push(("Used In", users.into_iter().map(str::to_string).collect()));
    }
    Some(facts)
}

fn of_chapter(
    book: &Book,
    speller: &Speller,
    words: &Words,
    path: &str,
) -> Option<Vec<(&'static str, Vec<String>)>> {
    let text = book.text(path)?;
    let language = book.language_of(path).unwrap_or_else(|| spelling::language(book));
    let count = speller.words(&text, &language).len();
    let is_well = if studio_book::check(&text).is_empty() { "Yes" } else { "No" };
    let linked = book.linked(path);
    let of = |kinds: &[Kind]| {
        let mut files = Vec::new();
        for (_, file) in linked.iter().filter(|(kind, _)| kinds.contains(kind)) {
            if !files.contains(file) {
                files.push(file.clone());
            }
        }
        files
    };
    let meanings = book.meanings().into_iter().filter(|it| it.target.path == path);
    let meanings = meanings.map(|meaning| {
        let known = book.meanings_known().iter().find(|(code, _)| *code == meaning.code);
        let name = known.map_or(meaning.code.as_str(), |(_, name)| words.get(name));
        let Target { id, .. } = &meaning.target;
        if id.is_empty() { name.to_string() } else { format!("{name} (#{id})") }
    });
    let properties = book.package().item(path).map_or("", |item| &item.properties);
    Some(vec![
        ("Word Count", vec![count.to_string()]),
        ("Primary Language", vec![language]),
        ("WellFormed", vec![words.get(is_well).to_string()]),
        ("Linked Stylesheets", book.attached(Kind::Style, path)),
        ("Linked Javascripts", book.attached(Kind::Script, path)),
        ("Linked Images", of(&[Kind::Image, Kind::Drawing])),
        ("Linked Audio", of(&[Kind::Audio])),
        ("Linked Video", of(&[Kind::Video])),
        ("Semantics", meanings.collect()),
        ("Manifest Properties", properties.split_whitespace().map(str::to_string).collect()),
        ("Defined Ids", book.ids(path)),
    ])
}

/// The family of a font and its style, if it can be read.
fn family(data: &[u8]) -> Option<String> {
    let mut fonts = fontdb::Database::new();
    fonts.load_font_data(data.to_vec());
    let face = fonts.faces().next()?;
    let (family, _) = face.families.first()?;
    let style = match face.style {
        fontdb::Style::Normal => "",
        fontdb::Style::Italic => " Italic",
        fontdb::Style::Oblique => " Oblique",
    };
    Some(format!("{family} {}{style}", face.weight.0))
}

impl Dialog for Info {
    fn title(&self) -> &'static str {
        "Get Info..."
    }

    fn accept_label(&self) -> Option<&'static str> {
        None
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        let height = ui.ctx().content_rect().height() - 200.0;
        ScrollArea::vertical().max_height(height).auto_shrink([false, true]).show(ui, |ui| {
            for (place, File { path, facts }) in self.0.iter().enumerate() {
                if place > 0 {
                    ui.separator();
                }
                ui.heading(path);
                for (name, facts) in facts {
                    let name = words.get(name);
                    match &facts[..] {
                        // Most chapters have no sound and no video.
                        [] => ui.weak(format!("{name}: {}", words.get("None"))),
                        [fact] => ui.add(Label::new(format!("{name}: {fact}")).selectable(true)),
                        _ => {
                            ui.label(format!("{name}:"));
                            let facts: String =
                                facts.iter().map(|fact| format!("    {fact}\n")).collect();
                            ui.add(Label::new(facts.trim_end()).selectable(true))
                        }
                    };
                }
            }
        });
    }

    fn accept(&mut self, _: &mut Studio, _: &Context) -> Result<(), String> {
        Ok(())
    }
}
