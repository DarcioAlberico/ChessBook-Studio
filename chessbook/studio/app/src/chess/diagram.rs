//! Diagrams in the chapters: the dialog that sets one up, and how a drawing and
//! its figure get into the book.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use eframe::egui::{Context, DragValue, Grid, TextEdit, Ui, vec2};
use fancy_regex::Regex;
use sigil_chess::board::STARTING_FEN;
use sigil_chess::core::fen::{EMPTY_BOARD_FEN, validate_fen};
use sigil_chess::json::float_number;
use sigil_chess::layout::figure::{Drawing, append_to_body};
use sigil_chess::render::svg::{RenderOptions, RenderResult, render_svg};
use studio_book::{Book, Kind, path};

use super::board::{BoardView, Mode};
use super::drawing::Shown;
use super::pane::fen_field;
use super::read::drawing_path;
use super::settings::{ORIENTATIONS, check, choose, row};
use crate::dialogs::Dialog;
use crate::editor::Cursor;
use crate::lang::Words;
use crate::{Question, Studio};

const BORDERS: [(&str, &str); 3] = [("thin", "Thin"), ("double", "Double"), ("none", "None")];

const MARKERS: [&str; 2] = ["none", "marker"];

/// A diagram being made.
pub struct InsertDiagram {
    board: BoardView,
    draft: Option<String>,
    options: RenderOptions,
    /// What `drawn` was drawn from.
    asked: Option<(String, RenderOptions)>,
    drawn: Result<RenderResult, String>,
    shown: Shown,
    problem: Option<&'static str>,
}

impl InsertDiagram {
    pub fn new(fen: &str, options: RenderOptions) -> InsertDiagram {
        let mut board = BoardView::new(Mode::Setup);
        board.load(fen);
        InsertDiagram {
            board,
            draft: None,
            options,
            asked: None,
            drawn: Err(String::new()),
            shown: Shown::default(),
            problem: None,
        }
    }

    fn load(&mut self, fen: &str) {
        self.problem = if self.board.load(fen) {
            self.draft = None;
            None
        } else {
            Some("That position could not be read.")
        };
    }

    /// Draws the diagram again if it is another.
    fn draw(&mut self) {
        let asked = (self.board.fen(), self.options.clone());
        if self.asked.as_ref() != Some(&asked) {
            self.drawn = render_svg(&asked.0, &asked.1).map_err(|error| error.message);
            self.asked = Some(asked);
        }
    }

    fn position(&mut self, ui: &mut Ui, words: &Words, side: f32) {
        self.board.is_flipped = self.options.orientation == "black";
        if self.board.show(ui, words, side) {
            (self.draft, self.problem) = (None, None);
        }
        let mut fen = self.draft.clone().unwrap_or_else(|| self.board.fen());
        if fen_field(ui, words, &mut fen, &mut self.draft) {
            self.load(&fen);
        }
        ui.horizontal(|ui| {
            for (name, fen) in [("Start position", STARTING_FEN), ("Clear", EMPTY_BOARD_FEN)] {
                if ui.button(words.get(name)).clicked() {
                    self.load(fen);
                }
            }
        });
        turn(ui, words, &mut self.board);
        if let Some(problem) = self.problem {
            ui.colored_label(ui.visuals().error_fg_color, words.get(problem));
        }
    }

    fn look(&mut self, ui: &mut Ui, words: &Words, side: f32) {
        let options = &mut self.options;
        Grid::new("diagram options").num_columns(2).show(ui, |ui| {
            row(ui, words, "Size:", |ui| {
                let mut size = options.size();
                let field = DragValue::new(&mut size).range(20.0..=160.0).speed(0.5);
                let field = field.suffix(" mm").fixed_decimals(1);
                let hint = words.get("How wide the diagram is on the page");
                let field = ui.add(field).on_hover_text(hint);
                if field.changed() {
                    options.size_mm = float_number((size * 10.0).round() / 10.0);
                }
                field
            });
            row(ui, words, "Orientation:", |ui| {
                choose(ui, words, "side", &mut options.orientation, ORIENTATIONS)
            });
            row(ui, words, "Border:", |ui| {
                choose(ui, words, "border", &mut options.border, BORDERS)
            });
            row(ui, words, "Caption:", |ui| {
                let hint = words.get("optional");
                ui.add(TextEdit::singleline(&mut options.caption).hint_text(hint))
            });
        });
        check(ui, words, true, &mut options.coordinates, "Show coordinates");
        let mut has_marker = options.side_to_move == MARKERS[1];
        let marker = check(ui, words, true, &mut has_marker, "Side-to-move marker");
        let hint = "The small square beside the board saying whose turn it is";
        if marker.on_hover_text(words.get(hint)).changed() {
            options.side_to_move = MARKERS[usize::from(has_marker)].into();
        }
        self.draw();
        let drawn = match &self.drawn {
            Ok(drawn) => drawn,
            Err(problem) => {
                ui.label(words.get("The diagram could not be drawn."));
                ui.weak(words.told(problem));
                return;
            }
        };
        let width = drawn.width_mm.as_f64().unwrap_or(1.0);
        let proportion = (drawn.height_mm / width) as f32;
        let space = vec2(ui.available_width(), side * 0.6);
        if let Some((texture, size)) = self.shown.update(ui.ctx(), &drawn.svg, proportion, space) {
            let image = eframe::egui::Image::new((texture.id(), size)).alt_text(&drawn.alt_text);
            ui.add(image);
        }
        let size = words.with("%1 × %2 mm — %3 KB", &width.to_string());
        let size = size.replace("%2", &drawn.height_mm.to_string());
        ui.weak(size.replace("%3", &format!("{:.1}", drawn.svg.len() as f64 / 1024.0)));
    }
}

/// The side to move of a board being set up.
pub fn turn(ui: &mut Ui, words: &Words, board: &mut BoardView) {
    use sigil_chess::board::Color;
    ui.horizontal(|ui| {
        for (color, name) in [(Color::White, "White to move"), (Color::Black, "Black to move")] {
            if ui.radio(board.board().turn == color, words.get(name)).clicked() {
                board.set_turn(color);
            }
        }
    });
}

impl Dialog for InsertDiagram {
    fn title(&self) -> &'static str {
        "Insert Diagram"
    }

    fn accept_label(&self) -> Option<&'static str> {
        Some("Insert")
    }

    fn can_accept(&self) -> bool {
        self.drawn.is_ok()
    }

    fn show(&mut self, ui: &mut Ui, words: &Words, _: Option<&Book>) {
        let side = (ui.available_width() / 2.0 - 12.0)
            .min(ui.ctx().content_rect().height() - 280.0)
            .max(160.0);
        ui.columns(2, |columns| {
            let [left, right] = columns else { return };
            self.position(left, words, side);
            self.look(right, words, side);
        });
    }

    fn accept(&mut self, studio: &mut Studio, ctx: &Context) -> Result<(), String> {
        let drawn = self.drawn.clone()?;
        studio.insert_diagram(ctx, &drawn)?;
        // The next one looks alike but for what it says.
        studio.chess.diagram = RenderOptions { caption: String::new(), ..self.options.clone() };
        Ok(())
    }
}

/// The figure of `drawn`, whose file is at `drawing`, for a chapter.
pub fn drawing_for(drawn: &RenderResult, drawing: &str, chapter: &str) -> Drawing {
    let href = path::encode(&path::relative(path::folder(chapter), drawing));
    Drawing { fen: drawn.fen.clone(), alt_text: drawn.alt_text.clone(), href }
}

/// Where a figure can go when the cursor is at `at`: not inside a paragraph or a
/// heading, but after it.
fn place_for(text: &str, at: usize) -> Option<usize> {
    static BLOCK: LazyLock<Regex> =
        LazyLock::new(|| Regex::new(r"(?is)<(p|h[1-6])\b[^>]*(?<!/)>.*?</\1\s*>").unwrap());
    let lower = text.to_ascii_lowercase();
    let start = lower.find("<body")?;
    let start = start + text[start..].find('>')? + 1;
    let end = lower.rfind("</body")?;
    if at <= start || at > end {
        // The cursor was never put anywhere: the end is where nothing breaks.
        return Some(if at <= start { start } else { end });
    }
    let around = |block: &std::ops::Range<usize>| block.start < at && at < block.end;
    let blocks = BLOCK.find_iter(&text[start..end]).flatten();
    let blocks = blocks.map(|block| block.start() + start..block.end() + start);
    if let Some(block) = blocks.take_while(|block| block.start < at).find(around) {
        return Some(block.end);
    }
    // Nor in the middle of a tag.
    let is_in_tag = text[..at].rfind('<') > text[..at].rfind('>');
    Some(if is_in_tag { at + text[at..].find('>')? + 1 } else { at })
}

impl Studio {
    /// Has the book hold the drawing and says where.
    pub(crate) fn keep_drawing(
        &mut self,
        ctx: &Context,
        drawn: &RenderResult,
    ) -> Result<String, String> {
        let book = self.book().ok_or_else(String::new)?;
        let place = drawing_path(book, drawn);
        if book.contains(&place) {
            return Ok(place);
        }
        let files = vec![(place.clone(), drawn.svg.clone().into_bytes())];
        self.alter(ctx, &BTreeMap::new(), |book| book.add_built(files))?;
        Ok(place)
    }

    /// Puts a diagram in the chapter being edited, where the cursor is.
    pub(crate) fn insert_diagram(
        &mut self,
        ctx: &Context,
        drawn: &RenderResult,
    ) -> Result<(), String> {
        let chapter = self.active_chapter();
        let chapter = chapter.ok_or_else(|| {
            self.words.get("Open an XHTML file to insert a diagram into.").to_string()
        })?;
        let drawing = self.keep_drawing(ctx, drawn)?;
        let figure = format!("\n{}\n", drawing_for(drawn, &drawing, &chapter).figure());
        let Some(editor) = self.open.as_mut().and_then(crate::open::Open::editor) else {
            return Ok(());
        };
        let at = place_for(editor.text(), editor.cursor().head);
        let at = at.unwrap_or(editor.cursor().head);
        editor.replace_found(at..at, &figure, Cursor::at(at + figure.len()));
        ctx.memory_mut(|memory| memory.request_focus(editor.id()));
        self.settle(ctx);
        self.say("Diagram inserted.");
        Ok(())
    }

    /// Adds diagrams at the end of a chapter.
    pub(crate) fn append_diagrams(
        &mut self,
        ctx: &Context,
        chapter: &str,
        drawn: &[RenderResult],
    ) -> Result<(), String> {
        let mut figures = String::new();
        for drawn in drawn {
            let drawing = self.keep_drawing(ctx, drawn)?;
            figures += &format!("{}\n", drawing_for(drawn, &drawing, chapter).figure());
        }
        let text = self.book().and_then(|book| book.text(chapter)).unwrap_or_default();
        let text = append_to_body(&text, &figures)
            .ok_or_else(|| self.words.get("There was no diagram to insert.").to_string())?;
        self.alter(ctx, &BTreeMap::new(), |book| {
            book.set_text(chapter, &text);
            Ok(())
        })
    }

    pub(crate) fn active_chapter(&self) -> Option<String> {
        let open = self.open.as_ref()?;
        let path = open.active_path()?;
        (open.book.kind(path) == Kind::Chapter).then(|| path.to_string())
    }

    /// Takes the selected text as a position and sets up its diagram.
    pub(crate) fn selection_to_diagram(&mut self) {
        let editor = self.open.as_mut().and_then(crate::open::Open::editor);
        let selected = editor.map(|editor| editor.selected().trim().to_string());
        let selected = selected.unwrap_or_default();
        if selected.is_empty() {
            return self.say("Select a FEN and try again.");
        }
        let report = validate_fen(&selected, None);
        if let Some(fen) = report.normalized.as_ref().filter(|_| report.ok()) {
            self.chess.pane.show_position(fen);
            self.open_diagram();
            return;
        }
        let mut reasons: Vec<String> =
            report.errors().map(|it| self.words.told(&it.message)).collect();
        if reasons.is_empty() {
            let hint = "Select a FEN, or set the position up on the board and use Insert Diagram.";
            reasons.push(self.words.get(hint).into());
        }
        let said = "That selection is not a position this can read.\n\n%1";
        self.question = Some(Question::Notice(self.words.with(said, &reasons.join("\n"))));
    }

    pub(crate) fn open_diagram(&mut self) {
        if self.active_chapter().is_none() {
            return self.say("Open an XHTML file to insert a diagram into.");
        }
        let fen = self.chess.pane.board.fen();
        let dialog = InsertDiagram::new(&fen, self.chess.diagram.clone());
        self.dialog = Some(crate::dialogs::Opened::new(dialog));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_figure_goes_after_the_paragraph_and_never_inside_it() {
        let text =
            "<html><body class='x'><p>um <b>dois</b></p><div>tres</div><h1>q</h1></body></html>";
        let after = |upto: &str| {
            let at = text.find(upto).unwrap() + upto.len();
            &text[place_for(text, at).unwrap()..]
        };
        assert_eq!(after("<b>do"), "<div>tres</div><h1>q</h1></body></html>");
        assert_eq!(after("<p"), "<div>tres</div><h1>q</h1></body></html>");
        assert_eq!(after("<div>tr"), "es</div><h1>q</h1></body></html>");
        assert_eq!(after("<di"), "tres</div><h1>q</h1></body></html>");
        assert_eq!(after("<h1>"), "</body></html>");
        assert_eq!(after("<ht"), "<p>um <b>dois</b></p><div>tres</div><h1>q</h1></body></html>");
        assert_eq!(after("</body>"), "</body></html>");
        assert_eq!(place_for("<p>solto</p>", 4), None);
    }

    #[test]
    fn a_drawing_is_reached_from_the_folder_of_the_chapter() {
        let drawn = render_svg(STARTING_FEN, &RenderOptions::default()).unwrap();
        let drawing = drawing_for(&drawn, "O/Images do livro/dg_1.svg", "O/Text/a.xhtml");
        assert_eq!(drawing.href, "../Images%20do%20livro/dg_1.svg");
        assert!(drawing.figure().contains("data-fen=\"rnbqkbnr/"));
    }
}
