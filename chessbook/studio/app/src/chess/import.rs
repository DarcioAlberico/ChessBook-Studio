//! Games of a PGN file made into a book: which of them, and what book.

use std::path::PathBuf;
use std::sync::Arc;

use eframe::egui::{Context, DragValue, Grid, ScrollArea, TextEdit, Ui};
use sigil_chess::core::desk::filter_games;
use sigil_chess::core::pgn::read_pgn_bytes;
use sigil_chess::json::{Get, Value, json};
use sigil_chess::layout::book::BookSpec;
use studio_book::Book;

use super::build::{Made, first_of, from_pgn, said};
use super::core::{Job, News};
use super::settings::{Settings, or_words, row};
use crate::dialogs::Dialog;
use crate::lang::Words;
use crate::table::{self, Column};
use crate::{Question, Studio};

/// A file with no more games than these is a book to make; one with more is a
/// collection to look for them in.
const FEW: usize = 500;

const COLUMNS: [Column; 7] = [
    ("White", 3.0),
    ("Black", 3.0),
    ("Result", 1.0),
    ("Event", 3.0),
    ("Date", 1.5),
    ("ECO", 0.8),
    ("Moves", 0.8),
];

/// The tags of the columns but the last, which is a number.
const TAGS: [&str; 6] = ["White", "Black", "Result", "Event", "Date", "ECO"];

struct Listed {
    headers: Vec<Value>,
    moves: Vec<usize>,
    problems: usize,
}

#[derive(Clone, Debug, Default, PartialEq)]
struct Filter {
    player: String,
    event: String,
    eco: String,
    rating: i64,
    from: i64,
    to: i64,
}

impl Filter {
    fn keeps(&self, headers: &[Value]) -> Vec<usize> {
        let filter = json!({
            "player": self.player, "event": self.event, "eco": self.eco,
            "min_elo": self.rating, "from_year": self.from, "to_year": self.to,
        });
        let reply = filter_games(&json!({"games": headers, "filter": filter}));
        let shown = reply.list("shown").iter().enumerate();
        shown.filter(|(_, is_shown)| **is_shown == json!(true)).map(|(index, _)| index).collect()
    }
}

enum Told {
    Listed(Listed),
    Built(Result<Made, String>),
}

pub struct Import {
    name: String,
    data: Arc<Vec<u8>>,
    job: Option<Job<Told>>,
    has_asked: bool,
    listed: Option<Listed>,
    filter: Filter,
    /// The games the filter keeps, in the order they are shown.
    shown: Vec<usize>,
    /// The column they are sorted by, and whether from the end.
    order: Option<(usize, bool)>,
    ticked: Vec<bool>,
    settings: Settings,
    is_about_book: bool,
}

impl Import {
    pub fn new(path: PathBuf, data: Vec<u8>) -> Import {
        let name = path.file_name().unwrap_or_default().to_string_lossy().into_owned();
        Import {
            name,
            data: data.into(),
            job: None,
            has_asked: false,
            listed: None,
            filter: Filter::default(),
            shown: Vec::new(),
            order: None,
            ticked: Vec::new(),
            settings: Settings::new(BookSpec::default()),
            is_about_book: false,
        }
    }

    fn text(&self, game: usize, column: usize) -> String {
        let Some(listed) = &self.listed else { return String::new() };
        match TAGS.get(column) {
            Some(tag) => listed.headers[game].text(tag),
            None => listed.moves[game].to_string(),
        }
    }

    /// Shows what the filter keeps, in the order that was asked for.
    fn arrange(&mut self) {
        let Some(listed) = &self.listed else { return };
        let mut shown = self.filter.keeps(&listed.headers);
        if let Some((column, is_reversed)) = self.order {
            if column < TAGS.len() {
                shown.sort_by_cached_key(|&game| self.text(game, column).to_lowercase());
            } else {
                shown.sort_by_key(|&game| listed.moves[game]);
            }
            if is_reversed {
                shown.reverse();
            }
        }
        self.shown = shown;
    }

    fn filters(&mut self, ui: &mut Ui, words: &Words) {
        let before = self.filter.clone();
        ui.strong(words.get("Show only"));
        ui.columns(2, |columns| {
            let [left, right] = columns else { return };
            let filter = &mut self.filter;
            Grid::new("filter text").num_columns(2).show(left, |ui| {
                let player = words.get("any part of either name");
                for (name, text, hint) in [
                    ("Player:", &mut filter.player, player),
                    ("Event:", &mut filter.event, ""),
                    ("ECO:", &mut filter.eco, words.get("B90, or just B")),
                ] {
                    row(ui, words, name, |ui| ui.add(TextEdit::singleline(text).hint_text(hint)));
                }
            });
            Grid::new("filter numbers").num_columns(2).show(right, |ui| {
                let any = words.get("any");
                for (name, number, most, speed) in [
                    ("Minimum rating:", &mut filter.rating, 3500, 10.0),
                    ("From year:", &mut filter.from, 2999, 1.0),
                    ("To year:", &mut filter.to, 2999, 1.0),
                ] {
                    row(ui, words, name, |ui| {
                        let field = DragValue::new(number).range(0..=most).speed(speed);
                        ui.add(or_words(field, any, "", 0))
                    });
                }
                if ui.button(words.get("Clear")).clicked() {
                    *filter = Filter::default();
                }
            });
        });
        if self.filter != before {
            self.arrange();
        }
    }

    fn games(&mut self, ui: &mut Ui, words: &Words) {
        self.filters(ui, words);
        if let Some(column) = table::head(ui, words, &COLUMNS) {
            let was_in_order = self.order == Some((column, false));
            self.order = Some((column, was_in_order));
            self.arrange();
        }
        let height = (ui.ctx().content_rect().height() - 420.0).max(100.0);
        let mut turned = None;
        table::rows(ui, "games", height, self.shown.len(), |ui, place| {
            let game = self.shown[place];
            let texts: Vec<String> =
                (0..COLUMNS.len()).map(|column| self.text(game, column)).collect();
            let texts: Vec<&str> = texts.iter().map(String::as_str).collect();
            let mut is_ticked = self.ticked[game];
            let response = table::row(ui, &COLUMNS, &texts, false, Some(&mut is_ticked));
            if response.clicked() {
                is_ticked = !is_ticked;
            }
            if is_ticked != self.ticked[game] {
                turned = Some(game);
            }
        });
        if let Some(game) = turned {
            self.ticked[game] ^= true;
        }
        ui.horizontal_wrapped(|ui| {
            for (name, value) in
                [("Tick everything shown", true), ("Untick everything shown", false)]
            {
                if ui.button(words.get(name)).clicked() {
                    self.shown.iter().for_each(|&game| self.ticked[game] = value);
                }
            }
            let count =
                words.with("%1 of %2 shown · %3 will be imported", &self.shown.len().to_string());
            let count = count.replace("%2", &self.ticked.len().to_string());
            ui.label(count.replace("%3", &self.chosen().len().to_string()));
        });
        let problems = self.listed.as_ref().map_or(0, |listed| listed.problems);
        if problems > 0 {
            let said = "%1 problem(s) were found while reading the file.";
            ui.weak(words.with(said, &problems.to_string()));
        }
    }

    /// The games of the book, in the order of the file whatever that of the
    /// list.
    fn chosen(&self) -> Vec<usize> {
        let games = self.ticked.iter().enumerate();
        games.filter(|(_, is_ticked)| **is_ticked).map(|(game, _)| game).collect()
    }
}

impl Dialog for Import {
    fn title(&self) -> &'static str {
        "Import PGN"
    }

    fn accept_label(&self) -> Option<&'static str> {
        Some("Import")
    }

    fn can_accept(&self) -> bool {
        self.listed.is_some()
    }

    fn width(&self) -> f32 {
        900.0
    }

    fn goes_on(&self) -> bool {
        self.listed.is_some() && self.job.is_some()
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        if self.job.is_some() || self.listed.is_none() {
            ui.horizontal(|ui| {
                ui.spinner();
                ui.label(if self.listed.is_some() {
                    words.get("Building the book...").to_string()
                } else {
                    words.with("Reading %1...", &self.name)
                });
            });
            return;
        }
        ui.horizontal(|ui| {
            ui.selectable_value(&mut self.is_about_book, false, words.get("Games"));
            ui.selectable_value(&mut self.is_about_book, true, words.get("Book"));
            ui.weak(&self.name);
        });
        ui.separator();
        if self.is_about_book {
            let height = (ui.ctx().content_rect().height() - 200.0).max(160.0);
            ScrollArea::vertical()
                .max_height(height)
                .min_scrolled_height(height)
                .show(ui, |ui| self.settings.show(ui, words));
        } else {
            self.games(ui, words);
        }
    }

    fn follow_up(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        if !std::mem::replace(&mut self.has_asked, true) {
            let (data, name) = (self.data.clone(), self.name.clone());
            self.job =
                Some(Job::start(ctx, move |teller| teller.tell(Told::Listed(list(&data, &name)))));
        }
        let Some(job) = &self.job else { return Ok(()) };
        let news = match job.news() {
            News::Waiting => return Ok(()),
            News::Some(news) => news,
            News::Done if self.listed.is_some() => Told::Built(Err(String::new())),
            News::Done => {
                Told::Listed(Listed { headers: Vec::new(), moves: Vec::new(), problems: 0 })
            }
        };
        self.job = None;
        match news {
            Told::Listed(listed) => {
                let count = listed.headers.len();
                if count == 0 {
                    return Err(studio.words.with("No games were found in %1.", &self.name));
                }
                self.ticked = vec![count <= FEW; count];
                self.listed = Some(listed);
                self.arrange();
                Ok(())
            }
            Told::Built(Err(reason)) => {
                let reason = studio.words.get(&reason).to_string();
                Err(studio.words.with("Could not build a book from the PGN: %1", &reason))
            }
            Told::Built(Ok(made)) => {
                let said = said(&studio.words, &made.book);
                let book = Book::of(super::build::files(made.book));
                let first = book.package().spine.first().cloned();
                studio.put(book, None);
                if let (Some(open), Some(first)) = (&mut studio.open, first) {
                    open.show_file(ctx, &first);
                }
                studio.status = said;
                if !made.notes.is_empty() {
                    let notes = first_of(&studio.words, &made.notes);
                    let text = format!("{}\n\n{notes}", studio.status);
                    studio.question = Some(Question::Notice(text));
                }
                Ok(())
            }
        }
    }

    fn accept(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        let chosen = self.chosen();
        if chosen.is_empty() {
            return Err(studio.words.get("No games were selected.").to_string());
        }
        let (data, name) = (self.data.clone(), self.name.clone());
        let spec = self.settings.spec.clone();
        self.job = Some(Job::start(ctx, move |teller| {
            teller.tell(Told::Built(from_pgn(&data, &name, &chosen, spec)));
        }));
        Ok(())
    }
}

/// What the list has to say of each game. The games themselves are read again,
/// for a collection of thousands is too much to keep.
fn list(data: &[u8], name: &str) -> Listed {
    let report = read_pgn_bytes(data, name);
    let headers = |game: &sigil_chess::core::game::Game| {
        let tags = TAGS.iter().chain(&["WhiteElo", "BlackElo"]);
        Value::Object(tags.map(|tag| (tag.to_string(), game.header(tag).into())).collect())
    };
    Listed {
        headers: report.games.iter().map(headers).collect(),
        moves: report.games.iter().map(|game| game.moves.len().div_ceil(2)).collect(),
        problems: report.issues.len(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PGN: &str = "[White \"Zeca\"]\n[ECO \"B90\"]\n[Date \"1999.01.01\"]\n\n1. e4 e5 2. Nf3 *\n\n\
                       [White \"Ana\"]\n[ECO \"C00\"]\n[Date \"2005.??.??\"]\n\n1. d4 *\n";

    fn import() -> Import {
        let mut import = Import::new("jogos.pgn".into(), PGN.into());
        import.listed = Some(list(PGN.as_bytes(), "jogos.pgn"));
        import.ticked = vec![true; 2];
        import.arrange();
        import
    }

    #[test]
    fn the_order_of_the_list_is_not_that_of_the_book() {
        let mut import = import();
        import.order = Some((0, false));
        import.arrange();
        assert_eq!((import.shown.as_slice(), import.chosen()), (&[1, 0][..], vec![0, 1]));
        import.order = Some((6, false));
        import.arrange();
        assert_eq!(import.shown, [1, 0], "one move is less than two");
    }

    #[test]
    fn what_is_not_shown_stays_ticked() {
        let mut import = import();
        import.filter = Filter { eco: "b".into(), ..Filter::default() };
        import.arrange();
        assert_eq!((import.shown.as_slice(), import.chosen().len()), (&[0][..], 2));
        import.filter = Filter { from: 2000, ..Filter::default() };
        import.arrange();
        assert_eq!(import.shown, [1]);
    }
}
