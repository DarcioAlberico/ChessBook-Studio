//! Setting a game the way a chess book does.
//!
//! **Move numbers appear where they are needed and nowhere else.** White's move
//! takes `12.`; Black's takes nothing, unless something interrupted the line, in
//! which case it takes `12…` so the reader is not lost.
//!
//! **Variations nest with alternating delimiters.** Three levels of parentheses
//! is unreadable.
//!
//! **Assessment symbols belong to the move before them.** `⩲` must never begin a
//! line, so it is joined to the move with a word joiner.
//!
//! See chessbook/MARKUP.md for the class names, which are frozen.

use super::prose::Prose;
use super::{attr, present, result_glyph};
use crate::core::game::{Game, Move};
use crate::core::nag::{Style, format_nags};
use crate::core::pgn::comment_paragraphs;
use crate::core::san::{self, SanToken, Target, parse_san, translate_san};
use crate::error::Result;
use crate::json::{Get, Value};
use crate::pystr;
use crate::render::xmltext::xml_escape;

/// Stops a line breaking before a symbol.
const WORD_JOINER: char = '\u{2060}';
/// Between a move number and its move.
const THIN_NBSP: char = '\u{202f}';

/// Variation delimiters by depth, cycling.
const DELIMITERS: [(&str, &str); 3] = [("(", ")"), ("[", "]"), ("{", "}")];

/// Typographic choices for one book.
#[derive(Clone, Debug, PartialEq)]
pub struct TypesetOptions {
    pub notation_language: String,
    pub figurine: bool,
    /// Draw the figurine with a chess font instead of the Unicode symbol. The
    /// move still reads `Nf3` in the text layer, and a font whose `N` is a
    /// knight draws it; see `render::fontembed::figurine_font`.
    pub figurine_font_family: String,
    pub castling: String,
    /// Depth beyond which variations are folded away. 0 keeps all.
    pub max_variation_depth: i64,
    pub show_game_number: bool,
    pub nag_style: Style,
    /// Run comments and variations into the paragraph they belong to, the way
    /// the PGN reads, instead of giving each its own block.
    pub run_in_prose: bool,
    /// Draw the position of a game that begins from a set-up one. An exercise
    /// is that position, and it belongs to no move.
    pub diagram_start_position: bool,
}

impl Default for TypesetOptions {
    fn default() -> Self {
        TypesetOptions {
            notation_language: "en".into(),
            figurine: true,
            figurine_font_family: String::new(),
            castling: "O-O".into(),
            max_variation_depth: 0,
            show_game_number: true,
            nag_style: Style::from_name("unicode"),
            run_in_prose: false,
            diagram_start_position: false,
        }
    }
}

impl TypesetOptions {
    pub fn from_value(data: &Value) -> TypesetOptions {
        TypesetOptions {
            notation_language: data.text_or("notation_language", "en"),
            figurine: data.flag_or("figurine", true),
            figurine_font_family: data.text("figurine_font_family"),
            castling: data.text_or("castling", "O-O"),
            max_variation_depth: data.integer("max_variation_depth", 0),
            show_game_number: data.flag_or("show_game_number", true),
            nag_style: Style::from_name(&data.text_or("nag_style", "unicode")),
            run_in_prose: data.flag("run_in_prose"),
            diagram_start_position: data.flag("diagram_start_position"),
        }
    }

    fn folds(&self, depth: usize) -> bool {
        self.max_variation_depth != 0 && depth as i64 > self.max_variation_depth
    }

    /// One English move as this book prints it.
    fn show(&self, english: &str) -> String {
        let target =
            Target { language: &self.notation_language, figurine: false, castling: &self.castling };
        let san = translate_san(english, "en", target);
        if self.figurine { self.figurine_markup(&san, english) } else { xml_escape(&san) }
    }

    /// Wraps a move's piece letter in a figurine span. The glyph is marked up
    /// rather than substituted, so that a stylesheet can swap the figurine font
    /// and a search for "Nf3" still finds the move.
    fn figurine_markup(&self, san: &str, english: &str) -> String {
        let token = parse_san(english, "en");
        let leads_with_letter = san.chars().next().is_some_and(|c| !pystr::is_digit(c));
        let Some(piece) = token.piece.filter(|_| leads_with_letter) else {
            return self.promotion_markup(san, &token);
        };
        // The Russian king is spelled with two letters.
        let width = san::letter(piece, &self.notation_language, false).chars().count();
        let end = san.char_indices().nth(width).map_or(san.len(), |(at, _)| at);
        self.piece_span(piece, &san[..end]) + &self.promotion_markup(&san[end..], &token)
    }

    /// Marks the piece in `=Q` the way the moved piece is marked.
    fn promotion_markup(&self, text: &str, token: &SanToken) -> String {
        if let (Some(piece), Some((before, after))) = (token.promotion, text.split_once('='))
            && let Some(letter) = after.chars().next()
        {
            let (letter, rest) = after.split_at(letter.len_utf8());
            let span = self.piece_span(piece, letter);
            return format!("{}={span}{}", xml_escape(before), xml_escape(rest));
        }
        xml_escape(text)
    }

    fn piece_span(&self, piece: char, letter: &str) -> String {
        let shown = if self.figurine_font_family.is_empty() {
            san::letter(piece, "en", true)
        } else {
            letter
        };
        format!(r#"<span class="cb-piece" data-piece="{piece}">{}</span>"#, xml_escape(shown))
    }

    fn prose(&self, comment: &str) -> Prose {
        Prose::new(comment, &self.notation_language, self.figurine)
    }

    fn comment_blocks(&self, comment: &str) -> String {
        self.prose(comment).blocks(comment, |san| self.show(san))
    }

    fn header(&self, game: &Game, number: usize) -> String {
        let mut rows = vec![r#"<header class="cb-game-header">"#.to_string()];
        if self.show_game_number {
            rows.push(format!(r#"<p class="cb-game-number">{number}</p>"#));
        }
        for (is_white, css) in [(true, "cb-white"), (false, "cb-black")] {
            let name = present(game.header(if is_white { "White" } else { "Black" }));
            if name.is_empty() {
                continue;
            }
            // The rating is floated right, so it must precede the name in source
            // order, or readers without float support drop it to the next line.
            let rating = match game.elo(is_white) {
                "" => String::new(),
                elo => format!(r#"<span class="cb-elo">{}</span>"#, xml_escape(elo)),
            };
            rows.push(format!(
                r#"<p class="cb-player {css}">{rating}<span class="cb-name">{}</span></p>"#,
                xml_escape(name)
            ));
        }
        let event = event_line(game);
        if !event.is_empty() {
            rows.push(format!(r#"<p class="cb-event">{event}</p>"#));
        }
        let opening = opening_line(game);
        if !opening.is_empty() {
            rows.push(format!(r#"<p class="cb-opening">{opening}</p>"#));
        }
        let annotator = present(game.header("Annotator"));
        if !annotator.is_empty() {
            let annotator = xml_escape(annotator);
            rows.push(format!(r#"<p class="cb-annotator">Notes by {annotator}</p>"#));
        }
        rows.push("</header>".into());
        rows.join("\n")
    }
}

/// Draws the figure for a position, given as a FEN.
pub type Renderer<'r> = &'r mut dyn FnMut(&str) -> Result<String>;

/// A game rendered to XHTML, and what it contains.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Typeset {
    pub html: String,
    pub diagram_fens: Vec<String>,
    pub move_count: usize,
    pub variation_count: usize,
    pub deepest_variation: usize,
}

/// Renders one game as a `cb-game` section; without a renderer, without its
/// diagrams.
pub fn typeset_game(
    game: &Game,
    number: usize,
    options: &TypesetOptions,
    renderer: Option<Renderer>,
) -> Result<Typeset> {
    let mut setter = Setter { options, renderer, done: Typeset::default() };
    let eco = attr("data-eco", game.eco.as_deref().unwrap_or(""));
    let result = attr("data-result", &game.result);
    let mut body = vec![
        format!(r#"<section class="cb-game" id="game-{number:03}"{eco}{result}>"#),
        options.header(game, number),
    ];

    // The set-up position, before anything is said about it: in an exercise book
    // the diagram is the question and the prose is the hint. An author who asked
    // for it with `{[#]}` gets it whatever design the book is set in.
    if let Some(fen) = game.start_fen.as_deref().filter(|fen| !fen.is_empty())
        && (options.diagram_start_position || game.start_diagram)
        && let Some(figure) = setter.diagram(fen)?
    {
        body.push(figure);
    }
    if !game.comment_before.is_empty() {
        body.push(options.comment_blocks(&game.comment_before));
    }
    body.push(r#"<div class="cb-moves">"#.into());
    body.extend(if options.run_in_prose {
        setter.main_line_run_in(&game.moves)?
    } else {
        setter.line(&game.moves, 0)?
    });
    body.push("</div>".into());
    let result = xml_escape(result_glyph(&game.result));
    body.push(format!(r#"<p class="cb-result">{result}</p>"#));
    body.push("</section>".into());

    Ok(Typeset { html: body.join("\n"), ..setter.done })
}

fn event_line(game: &Game) -> String {
    let mut parts = Vec::new();
    for (tag, css) in [("Event", "cb-event-name"), ("Site", "cb-site"), ("Round", "cb-round")] {
        let value = game.header(tag);
        if !present(value).is_empty() {
            let value = xml_escape(value);
            let value = if tag == "Round" { format!("({value})") } else { value };
            parts.push(format!(r#"<span class="{css}">{value}</span>"#));
        }
    }
    let date = game.header("Date");
    if !["", "????.??.??"].contains(&present(date)) {
        let stamp = iso_date(date).map(|iso| format!(r#" datetime="{iso}""#)).unwrap_or_default();
        parts.push(format!(r#"<time class="cb-date"{stamp}>{}</time>"#, xml_escape(date)));
    }
    parts.join(" ")
}

fn opening_line(game: &Game) -> String {
    [("cb-opening-name", &game.opening_name), ("cb-eco", &game.eco)]
        .into_iter()
        .filter_map(|(css, value)| Some((css, value.as_deref().filter(|v| !v.is_empty())?)))
        .map(|(css, value)| format!(r#"<span class="{css}">{}</span>"#, xml_escape(value)))
        .collect::<Vec<_>>()
        .join(" ")
}

/// `2024.08.24` as `2024-08-24`. Half a date is not one, and gives nothing.
fn iso_date(date: &str) -> Option<String> {
    let parts: Vec<&str> = date.split('.').collect();
    (parts.len() == 3 && !date.contains('?')).then(|| parts.join("-"))
}

/// One paragraph being assembled, and the blocks already finished.
///
/// Run-in prose needs a buffer that survives recursion: a variation nested
/// inside a sentence writes into the same paragraph as the move it hangs off.
struct Flow {
    css: String,
    out: Vec<String>,
    buffer: Vec<String>,
    pending: String,
}

impl Flow {
    fn new(css: impl Into<String>) -> Flow {
        Flow { css: css.into(), out: Vec::new(), buffer: Vec::new(), pending: String::new() }
    }

    /// Attaches to the front of the next token, with no space: an opening
    /// bracket belongs to the move after it.
    fn prefix(&mut self, html: &str) {
        self.pending += html;
    }

    fn add(&mut self, html: String) {
        let pending = std::mem::take(&mut self.pending);
        self.buffer.push(pending + &html);
    }

    /// Attaches to the previous token with no space.
    fn join(&mut self, html: &str) {
        match self.buffer.last_mut() {
            Some(last) => *last += html,
            None => self.buffer.push(html.into()),
        }
    }

    fn flush(&mut self) {
        if !self.buffer.is_empty() {
            let text = std::mem::take(&mut self.buffer).join(" ");
            self.out.push(format!(r#"<p class="cb-line {} cb-run-in">{text}</p>"#, self.css));
        }
    }

    /// A figure or a paragraph that cannot live inside the current one.
    fn block(&mut self, html: String) {
        self.flush();
        self.out.push(html);
    }
}

struct Setter<'a, 'r> {
    options: &'a TypesetOptions,
    renderer: Option<Renderer<'r>>,
    done: Typeset,
}

impl Setter<'_, '_> {
    fn diagram(&mut self, fen: &str) -> Result<Option<String>> {
        let Some(renderer) = self.renderer.as_mut() else { return Ok(None) };
        let figure = renderer(fen)?;
        self.done.diagram_fens.push(fen.into());
        Ok(Some(figure))
    }

    fn reached(&mut self, depth: usize) {
        self.done.deepest_variation = self.done.deepest_variation.max(depth);
    }

    /// A move with the symbols that belong to it.
    fn move_html(&mut self, mv: &Move, restate: bool) -> (String, String) {
        self.done.move_count += 1;
        let prefix = mv.number_prefix(restate);
        // PGN writes "12..."; a book sets "12…".
        let number = if prefix.is_empty() {
            String::new()
        } else {
            let prefix = prefix.replace("...", "…");
            format!(r#"<span class="cb-movenum">{prefix}</span>{THIN_NBSP}"#)
        };
        let uci = attr("data-uci", &mv.uci);
        let fen = attr("data-fen", &mv.fen_after);
        let body = self.options.show(&mv.san);
        let html = format!(r#"{number}<span class="cb-move"{uci}{fen}>{body}</span>"#);

        let symbol = format_nags(&mv.nags, self.options.nag_style);
        if symbol.is_empty() {
            return (html, String::new());
        }
        let codes = mv.nags.iter().map(i64::to_string).collect::<Vec<_>>().join(" ");
        let symbol = xml_escape(&symbol);
        (html, format!(r#"{WORD_JOINER}<span class="cb-nag" data-nag="{codes}">{symbol}</span>"#))
    }

    /// Renders a run of moves, splitting wherever prose interrupts.
    fn line(&mut self, moves: &[Move], depth: usize) -> Result<Vec<String>> {
        if self.options.folds(depth) {
            return Ok(Vec::new());
        }
        self.reached(depth);
        let css = match depth {
            0 => "cb-mainline".to_string(),
            depth => format!("cb-variation cb-depth-{depth}"),
        };
        let mut out: Vec<String> = Vec::new();
        let mut buffer: Vec<String> = Vec::new();
        let flush = |out: &mut Vec<String>, buffer: &mut Vec<String>| {
            if !buffer.is_empty() {
                let text = std::mem::take(buffer).join(" ");
                out.push(format!(r#"<p class="cb-line {css}">{text}</p>"#));
            }
        };
        // The first move of any line states its number: a variation that began
        // "…Nf6" with no number would leave the reader guessing.
        let mut restate = true;
        for mv in moves {
            if !mv.comment_before.is_empty() {
                flush(&mut out, &mut buffer);
                out.push(self.options.comment_blocks(&mv.comment_before));
                restate = true;
            }
            let (html, symbols) = self.move_html(mv, restate);
            buffer.push(html + &symbols);
            restate = false;

            if mv.diagram.is_some()
                && let Some(figure) = self.diagram(&mv.fen_after)?
            {
                flush(&mut out, &mut buffer);
                out.push(figure);
                restate = true;
            }
            if !mv.comment_after.is_empty() {
                flush(&mut out, &mut buffer);
                out.push(self.options.comment_blocks(&mv.comment_after));
                restate = true;
            }
            for variation in &mv.variations {
                flush(&mut out, &mut buffer);
                self.done.variation_count += 1;
                let rendered = self.line(variation, depth + 1)?;
                out.extend(wrap_variation(rendered, depth));
                restate = true;
            }
        }
        flush(&mut out, &mut buffer);
        Ok(out)
    }

    /// Renders the main line in paragraphs of its own, with the notes run in,
    /// the shape a printed book has:
    ///
    /// * a stretch of main line is a paragraph, and nothing else is in it;
    /// * everything hanging off the move where it stopped, the note and the
    ///   variation with its own, is the next paragraph, run together;
    /// * a second alternative to the same move is a paragraph again, because two
    ///   lines answering one question cannot be told apart run together;
    /// * then the main line resumes, in a new paragraph.
    fn main_line_run_in(&mut self, moves: &[Move]) -> Result<Vec<String>> {
        let mut main = Flow::new("cb-mainline");
        let mut restate = true;
        for mv in moves {
            // A note before a move belongs to what follows it.
            if !mv.comment_before.is_empty() {
                main.block(self.options.comment_blocks(&mv.comment_before));
                restate = true;
            }
            let (html, symbols) = self.move_html(mv, restate);
            main.add(html);
            main.join(&symbols);
            restate = false;

            if mv.diagram.is_some()
                && let Some(figure) = self.diagram(&mv.fen_after)?
            {
                main.block(figure);
                restate = true;
            }
            if mv.comment_after.is_empty() && mv.variations.is_empty() {
                continue;
            }
            main.flush();
            restate = true;
            if mv.variations.is_empty() {
                main.out.push(self.options.comment_blocks(&mv.comment_after));
            }
            for (index, variation) in mv.variations.iter().enumerate() {
                self.done.variation_count += 1;
                self.reached(1);
                let mut block = Flow::new("cb-variation cb-depth-1");
                if index == 0 && !mv.comment_after.is_empty() {
                    // The note and the line it introduces, in one breath.
                    self.run_in_comment(&mut block, &mv.comment_after, true);
                }
                self.bracketed(variation, 1, &mut block)?;
                block.flush();
                main.out.append(&mut block.out);
            }
        }
        main.flush();
        Ok(main.out)
    }

    fn bracketed(&mut self, variation: &[Move], depth: usize, flow: &mut Flow) -> Result<()> {
        let (opener, closer) = DELIMITERS[(depth - 1) % DELIMITERS.len()];
        flow.prefix(opener);
        self.run_in(variation, depth, flow)?;
        flow.join(closer);
        Ok(())
    }

    /// Runs a note into the sentence, unless it has paragraphs of its own: a
    /// blank line the annotator left is not something to fold back. A note after
    /// a move keeps its first paragraph beside that move; one that introduces
    /// what follows keeps its last.
    fn run_in_comment(&self, flow: &mut Flow, comment: &str, introduces: bool) {
        let prose = self.options.prose(comment);
        let mut parts = comment_paragraphs(comment);
        if parts.is_empty() {
            parts.push("");
        }
        let inline = if introduces { parts.len() - 1 } else { 0 };
        for (index, part) in parts.into_iter().enumerate() {
            let text = prose.render(part, |san| self.options.show(san));
            if index == inline {
                flow.add(format!(r#"<span class="cb-comment">{text}</span>"#));
            } else {
                flow.block(format!(r#"<p class="cb-comment">{text}</p>"#));
            }
        }
    }

    /// Writes a variation into `flow`, in the order the PGN has it.
    fn run_in(&mut self, moves: &[Move], depth: usize, flow: &mut Flow) -> Result<()> {
        let mut restate = true;
        for mv in moves {
            if !mv.comment_before.is_empty() {
                self.run_in_comment(flow, &mv.comment_before, true);
                restate = true;
            }
            let (html, symbols) = self.move_html(mv, restate);
            flow.add(html);
            flow.join(&symbols);
            restate = false;

            if mv.diagram.is_some()
                && let Some(figure) = self.diagram(&mv.fen_after)?
            {
                flow.block(figure);
                restate = true;
            }
            if !mv.comment_after.is_empty() {
                self.run_in_comment(flow, &mv.comment_after, false);
                restate = true;
            }
            if mv.variations.is_empty() || self.options.folds(depth + 1) {
                continue;
            }
            self.reached(depth + 1);
            for (index, variation) in mv.variations.iter().enumerate() {
                self.done.variation_count += 1;
                if index == 0 {
                    self.bracketed(variation, depth + 1, flow)?;
                    continue;
                }
                flow.flush();
                let mut inner = Flow::new(format!("cb-variation cb-depth-{}", depth + 1));
                self.bracketed(variation, depth + 1, &mut inner)?;
                inner.flush();
                flow.out.append(&mut inner.out);
            }
            restate = true;
        }
        Ok(())
    }
}

/// Puts the delimiters inside the first and last paragraphs, so that they hug
/// the text rather than floating on lines of their own.
fn wrap_variation(mut rendered: Vec<String>, parent_depth: usize) -> Vec<String> {
    let (opener, closer) = DELIMITERS[parent_depth % DELIMITERS.len()];
    if let Some(first) = rendered.first_mut() {
        *first = first.replacen('>', &format!(">{opener}"), 1);
    }
    if let Some(last) = rendered.last_mut() {
        last.insert_str(last.rfind("</p>").unwrap_or(last.len()), closer);
    }
    rendered
}
