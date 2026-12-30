//! A new book laid out as the user wants: which folders there are, and in which
//! the files of each kind go.

use std::collections::BTreeSet;

use eframe::egui::{Button, Context, Ui};
use studio_book::{Book, Layout, LayoutRole, PARTS, check_folder, check_name, path, text};

use super::{Dialog, field, list_beside};
use crate::lang::Words;
use crate::templates::{DESIGN, read_design, write_design};
use crate::{Ask, Next, Studio};

/// What there is to do out of the window.
#[derive(Clone, Copy, PartialEq)]
enum Wish {
    Load,
    Save,
}

pub struct EmptyBook {
    is_epub3: bool,
    /// The paths of the files and of the folders, which end in `/`. In this
    /// order what is in a folder follows it.
    entries: BTreeSet<String>,
    chosen: Option<String>,
    /// For a new folder, or for what is chosen.
    name: String,
    /// Whether every new book is to be like this one.
    is_usual: bool,
    wish: Option<Wish>,
    said: &'static str,
}

/// Every folder a path is in, with its own if it is one.
fn folders(path: &str) -> impl Iterator<Item = String> {
    path.match_indices('/').map(|(at, _)| path[..=at].to_string())
}

/// The folder something put beside `chosen` goes in.
fn home(chosen: Option<&String>) -> &str {
    chosen.map_or("", |chosen| path::folder(chosen))
}

impl EmptyBook {
    pub fn new(design: Option<Layout>, is_epub3: bool) -> EmptyBook {
        let mut dialog = EmptyBook {
            is_epub3,
            entries: BTreeSet::new(),
            chosen: None,
            name: String::new(),
            is_usual: design.is_some(),
            wish: None,
            said: "",
        };
        // One for the other version is still the user's.
        if let Some(design) = &design {
            let fits = |is_epub3| design.problems(is_epub3).is_empty();
            dialog.is_epub3 = if fits(is_epub3) { is_epub3 } else { fits(true) };
        }
        dialog.take(&design.unwrap_or_else(|| Layout::usual(is_epub3)));
        dialog
    }

    fn take(&mut self, layout: &Layout) {
        self.entries = layout.0.iter().flat_map(|path| folders(path)).collect();
        self.entries.extend(layout.0.iter().cloned());
        self.chosen = None;
    }

    fn layout(&self) -> Layout {
        Layout(self.entries.iter().filter(|path| !path.ends_with('/')).cloned().collect())
    }

    /// Goes to the other version, whose usual layout takes the place of the one
    /// of this if nothing was changed in it.
    fn turn(&mut self, is_epub3: bool) {
        let is_usual = self.layout() == Self::new(None, self.is_epub3).layout();
        self.is_epub3 = is_epub3;
        if is_usual {
            self.take(&Layout::usual(is_epub3));
        }
    }

    fn add_folder(&mut self) {
        let home = home(self.chosen.as_ref()).to_string();
        match check_folder(&format!("{home}{}", self.name.trim())) {
            Ok(folder) if !self.name.trim().is_empty() => {
                self.entries.extend(folders(&folder));
                self.chosen = Some(folder);
                self.name.clear();
            }
            _ => self.said = "Write the name of the new folder first.",
        }
    }

    fn add_file(&mut self, name: &str) {
        let path = format!("{}{name}", home(self.chosen.as_ref()));
        self.entries.insert(path);
    }

    fn rename(&mut self) {
        let Some(chosen) = &self.chosen else { return };
        let bare = chosen.trim_end_matches('/');
        let name = self.name.trim();
        let new = format!("{}{name}{}", path::folder(bare), &chosen[bare.len()..]);
        // What a file is comes from its name.
        let is_same = chosen.ends_with('/')
            || LayoutRole::of(&new) == LayoutRole::of(chosen)
                && !matches!(LayoutRole::of(chosen), LayoutRole::Marker(_));
        if check_name(name).is_err() || !is_same {
            self.said = "It cannot have this name.";
        } else if self.entries.contains(&new) {
            self.said = "There is one with this name already.";
        } else {
            let entries = std::mem::take(&mut self.entries).into_iter();
            let now = |path: String| match path.strip_prefix(chosen.as_str()) {
                Some(rest) => format!("{new}{rest}"),
                None => path,
            };
            self.entries = entries.map(now).collect();
            self.chosen = Some(new);
            self.name.clear();
        }
    }

    fn delete(&mut self) {
        if let Some(chosen) = self.chosen.take() {
            let is_out = |path: &String| {
                if chosen.ends_with('/') { !path.starts_with(&chosen) } else { *path != chosen }
            };
            self.entries.retain(is_out);
        }
    }
}

impl Dialog for EmptyBook {
    fn title(&self) -> &'static str {
        "Create a Custom Empty Epub"
    }

    fn can_accept(&self) -> bool {
        self.layout().problems(self.is_epub3).is_empty()
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        let mut version = self.is_epub3;
        ui.horizontal(|ui| {
            ui.radio_value(&mut version, false, words.get("Version 2"));
            ui.radio_value(&mut version, true, words.get("Version 3"));
        });
        if version != self.is_epub3 {
            self.turn(version);
        }
        let entries: Vec<String> = self.entries.iter().cloned().collect();
        list_beside(ui, 330.0, "layout", entries.len(), |ui, place| {
            let entry = &entries[place];
            let bare = entry.trim_end_matches('/');
            ui.horizontal(|ui| {
                ui.add_space(18.0 * bare.matches('/').count() as f32);
                let name = format!("{}{}", path::name(bare), &entry[bare.len()..]);
                let is_chosen = self.chosen.as_ref() == Some(entry);
                let row = ui.add(Button::selectable(is_chosen, name)).on_hover_text(entry);
                if row.clicked() {
                    self.chosen = (!is_chosen).then(|| entry.clone());
                    self.said = "";
                }
            });
        });
        ui.horizontal(|ui| {
            let label = words.get("Name");
            ui.label(label);
            field(ui, "layout name", label, &mut self.name, 180.0);
            if ui.button(words.get("Add Folder")).clicked() {
                self.add_folder();
            }
            let has_one = self.chosen.is_some();
            if ui.add_enabled(has_one, Button::new(words.get("Rename"))).clicked() {
                self.rename();
            }
            if ui.add_enabled(has_one, Button::new(words.get("Delete"))).clicked() {
                self.delete();
            }
            ui.menu_button(words.get("Add File"), |ui| {
                for (label, name) in PARTS {
                    let is_fit = match LayoutRole::of(name) {
                        LayoutRole::Nav => self.is_epub3,
                        LayoutRole::Marker(studio_book::Kind::Script) => self.is_epub3,
                        _ => true,
                    };
                    if is_fit && ui.button(words.get(label)).clicked() {
                        self.add_file(name);
                    }
                }
            });
        });
        ui.weak(words.get("A marker says where the files of its kind go. It is not in the book."));
        ui.horizontal(|ui| {
            if ui.button(words.get("Load Design...")).clicked() {
                self.wish = Some(Wish::Load);
            }
            if ui.button(words.get("Save Design...")).clicked() {
                self.wish = Some(Wish::Save);
            }
        });
        ui.checkbox(&mut self.is_usual, words.get("Every new book is to be like this"));
        let error = ui.visuals().error_fg_color;
        for problem in self.layout().problems(self.is_epub3) {
            ui.colored_label(error, words.get(problem));
        }
        if !self.said.is_empty() {
            ui.colored_label(error, words.get(self.said));
        }
    }

    fn follow_up(&mut self, studio: &mut Studio, _: &Context) -> Result<(), String> {
        let Some(wish) = self.wish.take() else { return Ok(()) };
        let ask = if wish == Wish::Load { Ask::Design } else { Ask::SaveDesign };
        let Some(path) = (studio.ask)(&studio.words, ask).pop() else { return Ok(()) };
        let explain = |error: std::io::Error| format!("{}: {error}", path.display());
        if wish == Wish::Save {
            return std::fs::write(&path, write_design(&self.layout())).map_err(explain);
        }
        let source = text::decode(&std::fs::read(&path).map_err(explain)?);
        match source.and_then(|source| read_design(&source)) {
            Some(layout) => {
                self.take(&layout);
                Ok(())
            }
            None => Err(studio.words.get("This file has no design of a book.").into()),
        }
    }

    fn accept(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        let layout = self.layout();
        let place = studio.plugins.user.join(DESIGN);
        let explain = |error: std::io::Error| format!("{}: {error}", place.display());
        if self.is_usual {
            std::fs::create_dir_all(&studio.plugins.user).map_err(explain)?;
            std::fs::write(&place, write_design(&layout)).map_err(explain)?;
        } else if place.is_file() {
            std::fs::remove_file(&place).map_err(explain)?;
        }
        studio.go_on(ctx, Next::New { is_epub3: self.is_epub3, layout: Some(layout) });
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_layout_is_drawn_and_becomes_a_book() {
        let mut dialog = EmptyBook::new(None, true);
        assert!(dialog.can_accept() && !dialog.is_usual);
        dialog.chosen = Some("OEBPS/Text/".into());
        dialog.name = "Partes".into();
        dialog.rename();
        assert!(dialog.entries.contains("OEBPS/Partes/nav.xhtml"));
        assert_eq!(dialog.chosen.as_deref(), Some("OEBPS/Partes/"));
        dialog.name = "Dois".into();
        dialog.add_folder();
        dialog.add_file("marker.xhtml");
        assert!(dialog.entries.contains("OEBPS/Partes/Dois/marker.xhtml"));
        // A marker is known by its name, and the navigation by its kind.
        for (chosen, name, is_done) in [
            ("OEBPS/Partes/marker.xhtml", "a.xhtml", false),
            ("OEBPS/Partes/nav.xhtml", "nav.css", false),
            ("OEBPS/Partes/nav.xhtml", "sumario.xhtml", true),
        ] {
            (dialog.chosen, dialog.name) = (Some(chosen.into()), name.into());
            dialog.rename();
            assert_eq!(dialog.entries.contains(chosen), !is_done, "{name}");
        }
        dialog.chosen = Some("OEBPS/Images/".into());
        dialog.delete();
        assert!(!dialog.can_accept());
        // What the user drew stays when the version is another.
        dialog.turn(false);
        assert!(dialog.entries.contains("OEBPS/Partes/Dois/"));
        let mut usual = EmptyBook::new(None, false);
        usual.turn(true);
        assert_eq!(usual.layout().problems(true).len(), 0);
    }

    #[test]
    fn the_design_of_the_user_comes_with_its_version() {
        for is_epub3 in [false, true] {
            let dialog = EmptyBook::new(Some(Layout::usual(is_epub3)), !is_epub3);
            assert!(dialog.is_usual && dialog.is_epub3 == is_epub3);
        }
    }
}
