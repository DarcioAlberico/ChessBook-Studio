//! What is put in a chapter for who listens to it: the role of an element, and
//! clips that have one.

use eframe::egui::{Button, ComboBox, Context, TextEdit, Ui};
use studio_book::{Book, format};

use super::{Dialog, list_beside};
use crate::Studio;
use crate::aria::{Clip, Role, clips, roles};
use crate::lang::Words;
use crate::open::Open;

/// In the order of the names in the language of the user.
fn sorted<T: Copy>(all: impl Iterator<Item = T>, words: &Words, name: fn(&T) -> &str) -> Vec<T> {
    let mut all: Vec<T> = all.collect();
    all.sort_by_key(|it| words.get(name(it)).to_lowercase());
    all
}

/// What the rest of these dialogs takes of the height of the window.
const REST: f32 = 240.0;

pub struct Roles {
    roles: Vec<Role>,
    chosen: usize,
    /// The element that gets it.
    tag: String,
    is_going: bool,
}

impl Roles {
    pub fn new(words: &Words, tag: &str) -> Roles {
        let mut roles = sorted(roles(), words, |role| role.name);
        roles.retain(|role| role.tags().contains(&tag));
        Roles { roles, chosen: 0, tag: tag.into(), is_going: false }
    }
}

impl Dialog for Roles {
    fn title(&self) -> &'static str {
        "Role..."
    }

    fn can_accept(&self) -> bool {
        !self.roles.is_empty()
    }

    fn wants_to_be_accepted(&mut self) -> bool {
        std::mem::take(&mut self.is_going)
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        let tag = format!("<{}>", self.tag);
        ui.label(words.with("What the element %1 is for:", &tag));
        if self.roles.is_empty() {
            ui.weak(words.get("No role can be used on this tag."));
        }
        list_beside(ui, REST, "roles", self.roles.len(), |ui, place| {
            let role = &self.roles[place];
            let row = ui.add(Button::selectable(self.chosen == place, words.get(role.name)));
            if row.clicked() {
                self.chosen = place;
            }
            self.is_going |= row.double_clicked();
        });
        if let Some(role) = self.roles.get(self.chosen) {
            ui.separator();
            ui.label(words.get(role.meaning));
        }
    }

    fn accept(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        let Some(role) = self.roles.get(self.chosen) else { return Ok(()) };
        // One takes the place of the other.
        let mut attributes = role.attributes();
        for key in ["epub:type", "role"] {
            if !attributes.iter().any(|(own, _)| *own == key) {
                attributes.push((key, None));
            }
        }
        let editor = studio.open.as_mut().and_then(Open::editor);
        let edit =
            editor.and_then(|it| format::describe(it.text(), it.cursor().range(), &attributes));
        studio.make_edit(ctx, edit, "You cannot insert an aria role at this position.");
        Ok(())
    }
}

pub struct Clips {
    clips: Vec<Clip>,
    chosen: usize,
    selected: String,
    /// The words of the book, for what its reader hears.
    of_book: Words,
    roles: Vec<Role>,
    role: Option<Role>,
    is_going: bool,
}

impl Clips {
    pub fn new(words: &Words, of_book: Words, selected: &str) -> Clips {
        Clips {
            clips: sorted(clips(), words, |clip| clip.name),
            chosen: 0,
            selected: selected.into(),
            of_book,
            roles: sorted(roles(), words, |role| role.name),
            role: None,
            is_going: false,
        }
    }

    fn filled(&self, words: &Words) -> String {
        let role = self.role.filter(|role| self.is_fit(role));
        self.clips[self.chosen].filled(&self.selected, role, &self.of_book, words)
    }

    /// Whether the element of the clip may have a role.
    fn is_fit(&self, role: &Role) -> bool {
        let clip = &self.clips[self.chosen];
        clip.takes_role() && role.tags().contains(&clip.tag())
    }
}

impl Dialog for Clips {
    fn title(&self) -> &'static str {
        "Aria Clip..."
    }

    fn wants_to_be_accepted(&mut self) -> bool {
        std::mem::take(&mut self.is_going)
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        list_beside(ui, REST + 50.0, "aria clips", self.clips.len(), |ui, place| {
            let name = words.get(self.clips[place].name);
            let row = ui.add(Button::selectable(self.chosen == place, name));
            if row.clicked() {
                self.chosen = place;
            }
            self.is_going |= row.double_clicked();
        });
        ui.separator();
        if self.clips[self.chosen].takes_role() {
            ui.horizontal(|ui| {
                let label = ui.label(words.get("What it is for:"));
                let none = words.get("None");
                let present = self.role.filter(|role| self.is_fit(role));
                let name = present.map_or(none, |role| words.get(role.name));
                let choice = ComboBox::from_id_salt("aria role").selected_text(name).width(260.0);
                let fit: Vec<Role> =
                    self.roles.iter().filter(|role| self.is_fit(role)).copied().collect();
                let choice = choice.show_ui(ui, |ui| {
                    ui.selectable_value(&mut self.role, None, none);
                    for role in fit {
                        ui.selectable_value(&mut self.role, Some(role), words.get(role.name));
                    }
                });
                choice.response.labelled_by(label.id);
            });
            if let Some(role) = self.role.filter(|role| self.is_fit(role)) {
                ui.weak(words.get(role.meaning));
            }
        }
        let mut text = self.filled(words);
        // To be read, and not to be written in.
        let text = TextEdit::multiline(&mut text).code_editor().interactive(false).desired_rows(6);
        ui.add(text.desired_width(f32::INFINITY));
    }

    fn accept(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        let new = self.filled(&studio.words);
        let editor = studio.open.as_mut().and_then(Open::editor);
        let edit = editor.and_then(|it| format::insert(it.text(), it.cursor().range(), &new));
        studio.make_edit(ctx, edit, "You cannot insert an aria clip at this position.");
        Ok(())
    }
}
