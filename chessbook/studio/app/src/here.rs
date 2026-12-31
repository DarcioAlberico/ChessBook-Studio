//! What is done where the cursor is, in the menu of the source.

use eframe::egui::Ui;
use studio_book::{Kind, Mending};

use crate::keys::Keys;
use crate::lang::Words;
use crate::saved::Shelves;
use crate::tools::Tool;
use crate::{Command, Entry, clips, format, plain, show_entries};

/// The first is called as the one of the Book menu, which has the keys.
pub const IMAGE: [Entry; 2] = [
    plain("View Image", Command::ViewImage { in_tab: false }),
    plain("Open Tab For Image", Command::ViewImage { in_tab: true }),
];

pub const REPAIR: [Entry; 2] = [
    plain("Mend and Prettify Code", Command::Tool(Tool::MendThis(Mending::Prettify))),
    plain("Mend Code", Command::Tool(Tool::MendThis(Mending::Mend))),
];

pub const ADD_CLIP: [Entry; 1] = [plain("Add To Clips...", Command::AddClip)];

pub const WRAP: [Entry; 1] = [plain("Toggle Line Wrap Mode", Command::ToggleWrap)];

// These are in the menus of the window too, and have their keys there.
const REPAIR_ALL: [Entry; 2] = [
    plain("Mend and Prettify Code - All HTML Files", Command::Tool(Tool::Prettify)),
    plain("Mend Code - All HTML Files", Command::Tool(Tool::Mend)),
];
const PLACES: [Entry; 2] = [
    plain("Go To Link Or Style", Command::Format(format::Act::Follow)),
    plain("Mark Selected Text", Command::Mark),
];

/// What the menu is of.
pub struct Here {
    pub kind: Kind,
    /// Whether the cursor is in the tag of an image of the book.
    pub has_image: bool,
    pub is_selected: bool,
}

/// The entries after the ones of every field.
pub fn menu(
    ui: &mut Ui,
    words: &Words,
    keys: &Keys,
    saved: &mut Shelves,
    here: &Here,
) -> Option<Command> {
    let mut chosen = None;
    ui.separator();
    if here.has_image {
        chosen = show_entries(ui, words, keys, &IMAGE, |_| true);
    }
    chosen = show_entries(ui, words, keys, &PLACES, |_| true).or(chosen);
    if here.kind == Kind::Chapter {
        ui.menu_button(words.get("Reformat HTML"), |ui| {
            chosen = show_entries(ui, words, keys, &REPAIR, |_| true).or(chosen);
            ui.separator();
            chosen = show_entries(ui, words, keys, &REPAIR_ALL, |_| true).or(chosen);
        });
    }
    ui.menu_button(words.get("Clips"), |ui| {
        chosen = show_entries(ui, words, keys, &ADD_CLIP, |_| here.is_selected).or(chosen);
        // The panel is where a broken file of clips is spoken of.
        if let Ok(rows) = saved.clips.rows()
            && let Some(at) = clips::entries(ui, rows)
        {
            chosen = Some(Command::Format(format::Act::Clip(at)));
            ui.close();
        }
    });
    show_entries(ui, words, keys, &WRAP, |_| true).or(chosen)
}
