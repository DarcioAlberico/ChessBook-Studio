//! The id of an element, or where a link leads.

use eframe::egui::{Button, Context, Key, Ui};
use studio_book::{Book, Kind, format, path};

use super::{Dialog, field, list};
use crate::Studio;
use crate::lang::Words;
use crate::open::Open;

pub struct Anchor {
    /// The attribute, `id` or `href`.
    key: &'static str,
    /// What it says, and what it said before.
    value: String,
    old: String,
    /// The ids there are in the file, or everything a link may lead to.
    targets: Vec<String>,
    filter: String,
    /// Whether the user is about to write in the field.
    needs_focus: bool,
    is_going: bool,
}

/// What the ids that only the index uses begin with.
const INDEX: &str = "sigil_index_id_";

impl Anchor {
    pub fn new(book: &Book, path: &str, key: &'static str, value: String) -> Anchor {
        let targets = if key == "id" { book.ids(path) } else { targets(book, path) };
        let old = value.clone();
        Anchor {
            key,
            value,
            old,
            targets,
            filter: String::new(),
            needs_focus: true,
            is_going: false,
        }
    }

    /// Why there can be none at a place, in English.
    pub fn refusal(key: &str) -> &'static str {
        if key == "id" {
            "You cannot insert an id at this position."
        } else {
            "You cannot insert a link at this position."
        }
    }

    /// Why what is written cannot be, in English.
    fn problem(&self) -> Option<&'static str> {
        let value = self.value.trim();
        if self.key != "id" {
            return value
                .contains(['<', '>'])
                .then_some("Link is invalid - cannot contain '<' or '>'");
        }
        let is_known = |letter: char| letter.is_ascii_alphanumeric() || "_:.-".contains(letter);
        if !value.is_empty()
            && !(value.starts_with(|letter: char| letter.is_ascii_alphabetic())
                && value.chars().all(is_known))
        {
            Some("ID is invalid - must start with a letter, followed by letter number _ : - or .")
        } else if value != self.old && self.targets.iter().any(|id| id == value) {
            Some("This file already has this ID.")
        } else {
            None
        }
    }
}

/// The ids of the file itself, and then each file and what is marked in it.
fn targets(book: &Book, own: &str) -> Vec<String> {
    let ids = |path: &str, address: &str| {
        let ids = book.ids(path).into_iter().filter(|id| !id.starts_with(INDEX));
        ids.map(|id| format!("{address}#{id}")).collect::<Vec<_>>()
    };
    let mut targets = ids(own, "");
    for (kind, files) in book.listing() {
        let is_target =
            matches!(kind, Kind::Chapter | Kind::Image | Kind::Drawing | Kind::Audio | Kind::Video);
        for file in files.into_iter().filter(|_| is_target) {
            let address = path::encode(&path::relative(path::folder(own), file));
            targets.push(address.clone());
            if kind == Kind::Chapter && file != own {
                targets.extend(ids(file, &address));
            }
        }
    }
    targets
}

impl Dialog for Anchor {
    fn title(&self) -> &'static str {
        if self.key == "id" { "Insert ID" } else { "Insert Link" }
    }

    fn width(&self) -> f32 {
        if self.key == "id" { 420.0 } else { 640.0 }
    }

    fn wants_to_be_accepted(&mut self) -> bool {
        std::mem::take(&mut self.is_going)
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        if self.key != "id" {
            ui.horizontal(|ui| {
                let name = words.get("Filter");
                ui.label(name);
                field(ui, "link filter", name, &mut self.filter, 300.0);
            });
            let filter = self.filter.to_lowercase();
            let is_shown = |target: &&String| target.to_lowercase().contains(&filter);
            let shown: Vec<_> = self.targets.iter().filter(is_shown).collect();
            list(ui, "links", shown.len(), |ui, place| {
                let row = ui.add(Button::selectable(self.value == *shown[place], shown[place]));
                if row.clicked() {
                    self.value.clone_from(shown[place]);
                }
                self.is_going |= row.double_clicked();
            });
        }
        ui.horizontal(|ui| {
            let name = words.get(if self.key == "id" { "ID" } else { "Target" });
            ui.label(name);
            let width = ui.available_width() - 8.0;
            let response = field(ui, "anchor", name, &mut self.value, width);
            if std::mem::take(&mut self.needs_focus) {
                response.request_focus();
            }
            self.is_going |=
                response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
        });
        if !self.old.is_empty() {
            ui.weak(words.get("Leave it empty to take it out."));
        }
    }

    fn accept(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        if let Some(problem) = self.problem() {
            self.needs_focus = true;
            return Err(studio.words.get(problem).into());
        }
        let value = self.value.trim();
        if value == self.old {
            return Ok(());
        }
        let editor = studio.open.as_mut().and_then(Open::editor);
        let edit = editor.and_then(|editor| {
            format::name(editor.text(), editor.cursor().range(), self.key, value)
        });
        studio.make_edit(ctx, edit, Anchor::refusal(self.key));
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn book() -> Book {
        let files = [
            ("O/a.xhtml", "<body><p id='x'>a</p><p id='sigil_index_id_1'/></body>"),
            ("O/T/b c.xhtml", "<body><p id='y'>b</p></body>"),
            ("O/d.png", ""),
            ("O/e.css", ""),
        ];
        Book::new(files.map(|(path, data)| (path.to_string(), data.into())).into())
    }

    #[test]
    fn a_link_may_lead_to_what_is_marked_and_to_every_file() {
        let anchor = Anchor::new(&book(), "O/a.xhtml", "href", String::new());
        assert_eq!(anchor.targets, ["#x", "T/b%20c.xhtml", "T/b%20c.xhtml#y", "a.xhtml", "d.png"]);
    }

    #[test]
    fn an_id_is_one_that_can_be() {
        let mut anchor = Anchor::new(&book(), "O/a.xhtml", "id", "n".into());
        for (value, is_right) in [
            ("n", true),
            ("", true),
            ("a:1.b-c_", true),
            ("1a", false),
            ("a b", false),
            ("x", false),
        ] {
            anchor.value = value.into();
            assert_eq!(anchor.problem().is_none(), is_right, "{value}");
        }
    }
}
