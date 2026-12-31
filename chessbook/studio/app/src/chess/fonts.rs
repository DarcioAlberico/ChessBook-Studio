//! The chess fonts of this machine, and what a diagram looks like in each.

use std::path::Path;

use eframe::egui::{Context, Image, ScrollArea, Ui, vec2};
use sigil_chess::json::{Get, Value, json};
use sigil_chess::render::fontdiag::{FontDiagram, FontDiagramOptions, render_font_diagram};
use sigil_chess::render::fontembed::find_font_file;
use studio_book::Book;

use super::core::{Job, News, ask};
use super::drawing::{Shown, sheet_of};
use crate::Studio;
use crate::dialogs::Dialog;
use crate::lang::Words;

const SAMPLE: &str = "r1bqk2r/pppp1ppp/2n2n2/2b1p3/2B1P3/2N2N2/PPPP1PPP/R1BQK2R w KQkq - 0 1";

/// The sample in one font: its drawing and how high that is for its width.
type Sample = Result<(String, Vec<u8>), String>;

#[derive(Default)]
pub struct Fonts {
    profiles: Vec<Value>,
    folder: String,
    chosen: usize,
    /// Of which profile `sample` is.
    sampled: Option<usize>,
    sample: Option<Sample>,
    shown: Shown,
    job: Option<Job<Result<Value, String>>>,
    wants_list: bool,
    wants_folder: bool,
    said: String,
}

impl Fonts {
    pub fn new() -> Fonts {
        Fonts { wants_list: true, ..Fonts::default() }
    }

    fn details(&mut self, ui: &mut Ui, words: &Words) {
        let Some(profile) = self.profiles.get(self.chosen) else {
            return;
        };
        if profile.get("error").is_some() {
            ui.strong(profile.text("id"));
            ui.label(profile.text("error"));
            ui.label(words.get("This profile cannot be loaded, so it cannot be used."));
            return;
        }
        let is_installed = profile.flag("installed");
        ui.label(words.with("Family: %1", &profile.text("family")));
        ui.label(words.get(if is_installed {
            "Installed on this machine"
        } else {
            "NOT installed on this machine — diagrams in this font will show as letters here and \
             for any reader who also lacks it"
        }));
        if profile.flag("symbol_encoded") {
            ui.label(words.get("Symbol-encoded (glyphs at U+F0xx rather than ASCII)"));
        }
        if profile.flag("user") {
            ui.label(words.with("Your own profile: %1", &profile.text("path")));
        }
        let licence = profile.text("license");
        ui.label(if licence.is_empty() {
            let said = "Licence: not recorded. Confirm with the font's author before embedding it \
                        in a published book.";
            words.get(said).to_string()
        } else {
            words.with("Licence: %1", &licence)
        });
        ui.add_space(6.0);
        if self.sampled != Some(self.chosen) {
            self.sampled = Some(self.chosen);
            self.sample = Some(sample(&profile.text("id")));
        }
        match &self.sample {
            Some(Ok((svg, font))) => {
                let space = vec2(ui.available_width(), 260.0);
                let shown = self.shown.update_with(ui.ctx(), svg, font, 1.0, space);
                if let Some((texture, size)) = shown {
                    ui.add(Image::new((texture.id(), size)).alt_text(words.get("Diagram")));
                    let said = "This is the real renderer, not a picture of one: a profile whose \
                                square map is wrong looks wrong here.";
                    ui.weak(words.get(said));
                    return;
                }
                ui.weak(words.get("The diagram could not be drawn."));
            }
            Some(Err(problem)) if !problem.is_empty() => {
                ui.weak(problem);
            }
            _ => {
                ui.weak(words.get("The font is not on this machine, so there is no sample of it."));
            }
        }
    }
}

/// The sample as a drawing and the font it is written in.
fn sample(profile: &str) -> Sample {
    let options = FontDiagramOptions { profile: profile.into(), ..FontDiagramOptions::default() };
    let diagram = render_font_diagram(SAMPLE, &options).map_err(|error| error.message)?;
    let file = find_font_file(&diagram.profile, &[]).ok_or_else(String::new)?;
    let font = std::fs::read(&file).map_err(|error| error.to_string())?;
    let FontDiagram { rows, profile, .. } = &diagram;
    let sheet = sheet_of(&font, rows, profile.line_height, profile.letter_spacing);
    let sheet = sheet.ok_or("The diagram could not be drawn.")?;
    Ok((sheet, font))
}

/// Shows a folder in the program of the system for them.
pub fn open_folder(folder: &Path) -> std::io::Result<()> {
    std::fs::create_dir_all(folder)?;
    let program = if cfg!(windows) {
        "explorer"
    } else if cfg!(target_os = "macos") {
        "open"
    } else {
        "xdg-open"
    };
    std::process::Command::new(program).arg(folder).spawn().map(drop)
}

impl Dialog for Fonts {
    fn title(&self) -> &'static str {
        "Chess Fonts"
    }

    fn accept_label(&self) -> Option<&'static str> {
        None
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        ui.columns(2, |columns| {
            let [left, right] = columns else { return };
            let height = (left.ctx().content_rect().height() - 260.0).clamp(120.0, 420.0);
            ScrollArea::vertical()
                .id_salt("fonts")
                .max_height(height)
                .min_scrolled_height(height)
                .show(left, |ui| {
                    for (index, profile) in self.profiles.iter().enumerate() {
                        let name = profile.filled("display_name", &profile.text("id"));
                        let name = if profile.get("error").is_some() {
                            words.with("%1 — will not load", &name)
                        } else if !profile.flag("installed") {
                            words.with("%1 — font not installed", &name)
                        } else {
                            name
                        };
                        if ui.selectable_label(self.chosen == index, name).clicked() {
                            self.chosen = index;
                        }
                    }
                });
            self.details(right, words);
        });
        if self.job.is_some() {
            ui.spinner();
        } else if !self.said.is_empty() {
            ui.label(&self.said);
        }
        ui.horizontal(|ui| {
            self.wants_list |= ui.button(words.get("Refresh")).clicked();
            let hint = "Where profiles you add yourself are kept. Generate one with \
                        chessbook/tools/derive_font_profile.py.";
            let button = eframe::egui::Button::new(words.get("Open Profile Folder"));
            let button = ui.add_enabled(!self.folder.is_empty(), button);
            self.wants_folder |= button.on_hover_text(words.get(hint)).clicked();
        });
    }

    fn follow_up(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        if std::mem::take(&mut self.wants_list) {
            self.job =
                Some(Job::start(ctx, |teller| teller.tell(ask("font_profiles", &json!({})))));
        }
        if std::mem::take(&mut self.wants_folder) {
            open_folder(Path::new(&self.folder)).map_err(|error| error.to_string())?;
        }
        let Some(job) = &self.job else { return Ok(()) };
        let reply = match job.news() {
            News::Waiting => return Ok(()),
            News::Some(reply) => reply,
            News::Done => Err(String::new()),
        };
        self.job = None;
        let reply = reply?;
        (self.profiles, self.folder) = (reply.list("profiles").to_vec(), reply.text("user_dir"));
        (self.sampled, self.chosen) = (None, self.chosen.min(self.profiles.len().max(1) - 1));
        self.said.clear();
        if self.profiles.is_empty() {
            self.said = studio.words.get("No chess font profiles were found.").to_string();
        }
        Ok(())
    }

    fn accept(&mut self, _: &mut Studio, _: &Context) -> Result<(), String> {
        Ok(())
    }
}
