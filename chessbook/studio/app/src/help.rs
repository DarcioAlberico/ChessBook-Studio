//! What tells the user more, most of it on the internet.

use eframe::egui::{Context, Key, Modifiers, OpenUrl};

use crate::{Command, Entry, NAME, Question, Studio, entry, plain};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Help {
    Guide,
    Site,
    Donate,
    About,
}

pub const HELP: [Entry; 4] = [
    entry("User Guide...", Command::Help(Help::Guide), Modifiers::NONE, Key::F1),
    plain("Sigil Website...", Command::Help(Help::Site)),
    plain("Donate...", Command::Help(Help::Donate)),
    plain("About...", Command::Help(Help::About)),
];

const ABOUT: &str = "%1 is an editor of EPUB books and of chess books, made from Sigil.\n\
                     It is free software under the GNU General Public License, version 3 or later.";

impl Studio {
    pub(crate) fn help(&mut self, ctx: &Context, help: Help) {
        let address = match help {
            Help::Guide => "https://sigil-ebook.com/sigil/guide",
            Help::Site => "https://sigil-ebook.com/sigil",
            Help::Donate => "https://sigil-ebook.com/donate",
            Help::About => {
                let version = self.words.with("Version %1", env!("CARGO_PKG_VERSION"));
                let about = self.words.with(ABOUT, NAME);
                self.question = Some(Question::Notice(format!("{NAME}\n{version}\n\n{about}")));
                return;
            }
        };
        ctx.open_url(OpenUrl::new_tab(address));
    }
}
