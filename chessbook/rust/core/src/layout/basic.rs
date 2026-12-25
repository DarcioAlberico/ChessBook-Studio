//! One document per game: the plain typesetter, and the font files both
//! builders embed.

use std::path::Path;

use super::epub::{BookFile, EpubBuilder, Files};
use super::prose::Prose;
use super::{document, language_attributes, present, result_glyph};
use crate::core::game::{Game, Move, Texts};
use crate::core::nag::{Style, format_nags};
use crate::core::san::{Target, figurine_letters, translate_san};
use crate::error::{Error, Result};
use crate::json::{Get, Value};
use crate::pystr;
use crate::render::fontdiag::{self, Css, FontDiagramOptions, render_font_diagram};
use crate::render::fontembed::{
    EmbeddedFont, figurine_font, find_font_file, profile_character_set, subset_font,
};
use crate::render::fontprofile::{FontProfile, load_profile};
use crate::render::svg::{RenderOptions, render_svg};
use crate::render::xmltext::xml_escape;

pub const STYLESHEET: &str = include_str!("styles/one-game.css");

/// Shows the SVG and hides the font board. Always written in the hybrid mode,
/// or both diagrams would stack.
const FALLBACK_CSS: &str = include_str!("styles/fallback.css");

/// Hands the page to the font board, in a reasonably modern reader. CSS cannot
/// ask whether a font loaded, so this is written only when one was embedded:
/// without it the diagrams would read `4t+vWlVmT5` beside an unused SVG.
const FALLBACK_SUPPORTS_CSS: &str = include_str!("styles/fallback-supports.css");

/// How diagrams are produced.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DiagramMode {
    /// Pictures, which render everywhere.
    #[default]
    Svg,
    /// Text in a chess font: small and reflowable, but gibberish in a reader
    /// that ignores `@font-face`.
    Font,
    /// Both, with the stylesheet choosing between them.
    Hybrid,
}

impl DiagramMode {
    pub const ALL: [DiagramMode; 3] = [DiagramMode::Svg, DiagramMode::Font, DiagramMode::Hybrid];

    pub fn name(self) -> &'static str {
        match self {
            DiagramMode::Svg => "svg",
            DiagramMode::Font => "font",
            DiagramMode::Hybrid => "font-with-svg-fallback",
        }
    }

    pub fn from_name(name: &str) -> Result<DiagramMode> {
        DiagramMode::ALL.into_iter().find(|mode| mode.name() == name).ok_or_else(|| {
            let known = DiagramMode::ALL.map(DiagramMode::name).join(", ");
            let name = pystr::repr(name);
            Error::value(format!("unknown diagram mode {name}; expected one of {known}"))
        })
    }

    pub fn uses_font(self) -> bool {
        self != DiagramMode::Svg
    }

    pub fn uses_svg(self) -> bool {
        self != DiagramMode::Font
    }
}

/// The chess font of a book.
#[derive(Clone, Debug, PartialEq)]
pub struct FontChoice {
    pub profile: String,
    pub border: String,
    pub square_em: f64,
    /// Board width, so that a font diagram has the size the template asks for;
    /// 0 lets it scale with the reader's type.
    pub board_mm: f64,
    /// Without its font in the book, the font mode depends on the reader having
    /// it installed, which no reader will.
    pub embed: bool,
}

/// How a book of one document per game is put together.
#[derive(Clone, Debug, PartialEq)]
pub struct BookOptions {
    pub title: String,
    pub author: String,
    pub language: String,
    pub notation_language: String,
    pub figurine: bool,
    pub diagram: RenderOptions,
    /// Place a diagram every so many plies even where none was asked for.
    pub auto_diagram_every: i64,
    pub diagram_mode: DiagramMode,
    pub font: FontChoice,
}

impl BookOptions {
    pub fn from_value(data: &Value) -> Result<BookOptions> {
        Ok(BookOptions {
            title: data.text_or("title", "Chess Games"),
            author: data.text("author"),
            language: data.text_or("language", "en"),
            notation_language: data.text_or("notation_language", "en"),
            figurine: data.flag("figurine"),
            diagram: RenderOptions::from_value(data.field("diagram")),
            auto_diagram_every: data.integer("auto_diagram_every", 0),
            diagram_mode: DiagramMode::from_name(&data.text_or("diagram_mode", "svg"))?,
            font: FontChoice {
                profile: data.text_or("font_profile", "chessmerida"),
                border: data.text_or("font_border", "thin"),
                square_em: data.number("font_square_em", 1.0),
                board_mm: data.number("font_board_mm", 0.0),
                embed: data.flag_or("embed_font", true),
            },
        })
    }

    fn show(&self, san: &str) -> String {
        let target =
            Target { language: &self.notation_language, figurine: self.figurine, castling: "O-O" };
        xml_escape(&translate_san(san, "en", target))
    }

    fn comment_blocks(&self, comment: &str) -> String {
        Prose::new(comment, &self.notation_language, self.figurine)
            .blocks(comment, |san| self.show(san))
    }
}

/// A finished book, and what it cost.
#[derive(Clone, Debug, PartialEq)]
pub struct BuildResult {
    pub files: Files,
    pub game_count: usize,
    pub diagram_count: usize,
    pub unique_diagrams: usize,
    pub embedded_fonts: Vec<String>,
    pub warnings: Vec<String>,
}

/// Turns games into a complete EPUB, one document per game.
pub fn build_book(games: &[Game], options: &BookOptions) -> Result<BuildResult> {
    let mut builder = EpubBuilder::new(&options.title, &options.author, &options.language);
    // By position and options: a book that shows the same endgame in three
    // chapters ships one file.
    let mut diagrams = Texts::new();
    let mut diagram_count = 0;
    for (index, game) in games.iter().enumerate() {
        let (xhtml, placed) = game_to_xhtml(game, index + 1, options, &mut diagrams)?;
        diagram_count += placed;
        builder.add(BookFile::page(format!("Text/game_{:04}.xhtml", index + 1), xhtml));
    }
    let unique_diagrams = diagrams.len();
    for (href, svg) in diagrams {
        builder.add(BookFile::new(href, svg));
    }
    let mut stylesheet = STYLESHEET.to_string();
    let mut assets = FontAssets::default();
    if options.diagram_mode.uses_font() {
        assets = diagram_font(&options.font, options.diagram_mode, &mut builder)?;
        stylesheet = stylesheet + "\n" + &assets.css;
    }
    builder.add(BookFile::new("Styles/chessbook.css", stylesheet));
    Ok(BuildResult {
        files: builder.build().0,
        game_count: games.len(),
        diagram_count,
        unique_diagrams,
        embedded_fonts: assets.embedded.into_iter().collect(),
        warnings: assets.warnings,
    })
}

/// The stylesheet a font needs, what was embedded, and what went wrong.
#[derive(Clone, Debug, Default)]
pub struct FontAssets {
    pub css: String,
    /// The profile, or the family, that went into the book.
    pub embedded: Option<String>,
    pub warnings: Vec<String>,
}

fn add_font(builder: &mut EpubBuilder, href: &str, font: EmbeddedFont) {
    let media_type = font.media_type().to_string();
    builder.add(BookFile { media_type, ..BookFile::new(href, font.data) });
}

/// Embeds the chess font for the diagrams.
///
/// Whatever is wrong with the font file, the book is still built, without it,
/// and the reason is reported.
pub fn diagram_font(
    choice: &FontChoice,
    mode: DiagramMode,
    builder: &mut EpubBuilder,
) -> Result<FontAssets> {
    let profile = load_profile(&choice.profile)?;
    let mut assets = FontAssets::default();
    let mut href = String::new();
    if choice.embed {
        match embedded(&profile, &choice.border) {
            Ok(font) => {
                href = format!("Fonts/{}.ttf", profile.identifier);
                add_font(builder, &href, font);
                assets.embedded = Some(profile.identifier.clone());
            }
            Err(warning) => assets.warnings.push(warning),
        }
    }
    let font_href = if href.is_empty() { String::new() } else { format!("../{href}") };
    let css = Css {
        font_href: &font_href,
        square_em: choice.square_em,
        square_mm: choice.board_mm,
        border: &choice.border,
        ..Css::default()
    };
    assets.css = fontdiag::css_for_profile(&profile, css);
    if mode == DiagramMode::Hybrid {
        assets.css += FALLBACK_CSS;
        if !href.is_empty() {
            assets.css += FALLBACK_SUPPORTS_CSS;
        } else if assets.warnings.is_empty() {
            assets.warnings.push(
                "The chess font was not embedded, so the hybrid diagrams fall back to SVG \
                 everywhere."
                    .into(),
            );
        }
    }
    Ok(assets)
}

fn embedded(profile: &FontProfile, border: &str) -> Result<EmbeddedFont, String> {
    let name = &profile.display_name;
    let path = find_font_file(profile, &[]).ok_or_else(|| {
        format!("{name} is not installed on this machine, so it could not be embedded.")
    })?;
    let characters = profile_character_set(profile, border);
    subset_font(&path, &characters, profile.symbol_encoded, &profile.family).map_err(|error| {
        match error.kind {
            "ValueError" => error.message,
            kind => {
                let message = error.message;
                format!("{name} could not be subset ({kind}: {message}), so it was not embedded.")
            }
        }
    })
}

/// Ends the family a chess font's figurines are embedded under. The licence
/// check takes it off again.
pub const FIGURINE_SUFFIX: &str = " Figurine";

/// Embeds a font whose notation letters draw pieces, and names its family.
///
/// The family is its own, not the diagram font's, even when both come from one
/// file: `N` is a knight in one and nothing at all in the other. If the font
/// cannot be made there is no family, and the Unicode figurines are used.
pub fn figurine_assets(
    choice: &FontChoice,
    notation_language: &str,
    builder: &mut EpubBuilder,
) -> Result<FontAssets> {
    let profile = load_profile(&choice.profile)?;
    let name = &profile.display_name;
    let without = |warning: String| FontAssets { warnings: vec![warning], ..FontAssets::default() };
    let Some(path) = find_font_file(&profile, &[]) else {
        return Ok(without(format!(
            "{name} is not installed on this machine, so figurines were set with the Unicode \
             symbols instead."
        )));
    };
    let family = if profile.family.is_empty() { name } else { &profile.family };
    let family = format!("{family}{FIGURINE_SUFFIX}");
    let font = match figurines(&profile, &path, notation_language, &family) {
        Ok(font) => font,
        Err(Error { kind, message }) => {
            return Ok(without(format!(
                "{name} could not be re-addressed for figurines ({kind}: {message}); the Unicode \
                 symbols were used."
            )));
        }
    };
    let href = format!("Fonts/{}-figurine.ttf", profile.identifier);
    add_font(builder, &href, font);
    // 1em, not more: these glyphs fill the em square they would occupy on a
    // board, so they already stand taller than the letters beside them.
    let css = format!(
        r#"@font-face {{
  font-family: "{family}";
  src: url("../{href}");
  font-weight: normal;
  font-style: normal;
}}

.cb-piece {{
  font-family: "{family}";
  font-size: 1em;
  line-height: 1;
  font-variant-ligatures: none;
}}
"#
    );
    Ok(FontAssets { css, embedded: Some(family), warnings: Vec::new() })
}

fn figurines(
    profile: &FontProfile,
    path: &Path,
    language: &str,
    family: &str,
) -> Result<EmbeddedFont> {
    let letters = figurine_letters(language);
    let letters = letters.into_iter().map(|(letter, piece)| (letter.into(), piece.into()));
    figurine_font(profile, path, &letters.collect(), family)
}

/// Draws the diagram of a position in the modes a book uses, and keeps the SVG
/// for the package. Gives the markup and the FEN it shows.
pub fn figure_parts(
    fen: &str,
    mode: DiagramMode,
    font: &FontDiagramOptions,
    svg: &RenderOptions,
    diagrams: &mut Texts,
) -> Result<(String, String)> {
    let mut html = String::new();
    let mut fen = fen.to_string();
    if mode.uses_font() {
        let board = render_font_diagram(&fen, font)?;
        html += &board.to_xhtml(fontdiag::DEFAULT_CSS_CLASS);
        fen = board.fen;
    }
    if mode.uses_svg() {
        let picture = render_svg(&fen, svg)?;
        let href = format!("Images/dg_{}.svg", picture.cache_key);
        let css = if mode.uses_font() { "cb-svg-fallback" } else { "cb-svg" };
        let alt = xml_escape(&picture.alt_text);
        html += &format!(r#"<img class="{css}" src="../{href}" alt="{alt}"/>"#);
        diagrams.entry(href).or_insert(picture.svg);
        fen = picture.fen;
    }
    Ok((html, fen))
}

/// `b` when Black is to move in a FEN.
pub fn side_to_move(fen: &str) -> char {
    if fen.contains(" b ") { 'b' } else { 'w' }
}

/// One game as a document, and how many diagrams it placed. The SVGs go into
/// `diagrams`, by href.
pub fn game_to_xhtml(
    game: &Game,
    number: usize,
    options: &BookOptions,
    diagrams: &mut Texts,
) -> Result<(String, usize)> {
    let mut page = Page { options, diagrams, placed: 0, plies_since: 0 };
    let mut body = vec![header(game, number)];
    if !game.comment_before.is_empty() {
        body.push(options.comment_blocks(&game.comment_before));
    }
    body.push(r#"<div class="cb-moves">"#.into());
    page.line(&game.moves, 0, &mut body)?;
    body.push("</div>".into());
    let result = xml_escape(result_glyph(&game.result));
    body.push(format!(r#"<p class="cb-result">{result}</p>"#));
    let body = format!("<section class=\"cb-game\">\n{}\n</section>", body.join("\n"));
    let placed = page.placed;
    let attributes = language_attributes(&options.language);
    Ok((document(&attributes, &title(game, number), &body), placed))
}

/// The label in the table of contents. PGN writes "?" for what is missing, and
/// nobody wants to read "? - ?" there.
fn title(game: &Game, number: usize) -> String {
    let (white, black) = (present(game.header("White")), present(game.header("Black")));
    let event = game.header("Event");
    if !white.is_empty() && !black.is_empty() {
        format!("{white} - {black}")
    } else if !["", "?"].contains(&event) {
        event.into()
    } else {
        format!("Game {number}")
    }
}

fn header(game: &Game, number: usize) -> String {
    let mut rows = vec![
        r#"<header class="cb-game-header">"#.to_string(),
        format!(r#"<p class="cb-game-number">{number}</p>"#),
    ];
    for (is_white, tag, css) in [(true, "White", "cb-white"), (false, "Black", "cb-black")] {
        let name = xml_escape(present(game.header(tag)));
        if name.is_empty() {
            continue;
        }
        let elo = match game.elo(is_white) {
            "" => String::new(),
            elo => format!(r#"<span class="cb-elo">{}</span>"#, xml_escape(elo)),
        };
        rows.push(format!(
            r#"<p class="cb-player {css}">{elo}<span class="cb-name">{name}</span></p>"#
        ));
    }
    let event: Vec<String> = [
        ("Event", &["?"][..], r#"<span class="cb-event-name">"#, "</span>"),
        ("Site", &["?"], r#"<span class="cb-site">"#, "</span>"),
        ("Round", &["?", "-"], r#"<span class="cb-round">("#, ")</span>"),
        ("Date", &["????.??.??"], r#"<time class="cb-date">"#, "</time>"),
    ]
    .into_iter()
    .map(|(tag, unknown, open, close)| (game.header(tag), unknown, open, close))
    .filter(|(value, unknown, ..)| !value.is_empty() && !unknown.contains(value))
    .map(|(value, _, open, close)| [open, &xml_escape(value), close].concat())
    .collect();
    if !event.is_empty() {
        rows.push(format!(r#"<p class="cb-event">{}</p>"#, event.join(" ")));
    }
    let opening: Vec<String> = [("cb-opening-name", &game.opening_name), ("cb-eco", &game.eco)]
        .into_iter()
        .filter_map(|(css, value)| Some((css, value.as_deref().filter(|v| !v.is_empty())?)))
        .map(|(css, value)| format!(r#"<span class="{css}">{}</span>"#, xml_escape(value)))
        .collect();
    if !opening.is_empty() {
        rows.push(format!(r#"<p class="cb-opening">{}</p>"#, opening.join(" ")));
    }
    let annotator = game.header("Annotator");
    if !["", "?"].contains(&annotator) {
        let annotator = xml_escape(annotator);
        rows.push(format!(r#"<p class="cb-annotator">Notes by {annotator}</p>"#));
    }
    rows.push("</header>".into());
    rows.join("\n")
}

struct Page<'a> {
    options: &'a BookOptions,
    diagrams: &'a mut Texts,
    placed: usize,
    /// Main-line plies since the last diagram. Counting a variation's moves
    /// would fire a diagram the moment the text returns to the game.
    plies_since: i64,
}

impl Page<'_> {
    /// Renders a run of moves, splitting the paragraph wherever prose intrudes.
    fn line(&mut self, moves: &[Move], depth: usize, out: &mut Vec<String>) -> Result<()> {
        let options = self.options;
        let css = match depth {
            0 => "cb-mainline".to_string(),
            depth => format!("cb-variation cb-depth-{depth}"),
        };
        let mut buffer: Vec<String> = Vec::new();
        let flush = |out: &mut Vec<String>, buffer: &mut Vec<String>| {
            if !buffer.is_empty() {
                let text = std::mem::take(buffer).join(" ");
                out.push(format!(r#"<p class="cb-line {css}">{text}</p>"#));
            }
        };
        let mut needs_number = true;
        for mv in moves {
            if !mv.comment_before.is_empty() {
                flush(out, &mut buffer);
                out.push(options.comment_blocks(&mv.comment_before));
                needs_number = true;
            }
            buffer.push(move_span(mv, options, needs_number));
            needs_number = false;
            if depth == 0 {
                self.plies_since += 1;
            }
            let symbols = format_nags(&mv.nags, Style::from_name("unicode"));
            if !symbols.is_empty() {
                buffer.push(format!(r#"<span class="cb-nag">{}</span>"#, xml_escape(&symbols)));
            }
            let every = options.auto_diagram_every;
            let is_due = every != 0 && self.plies_since >= every && depth == 0;
            if (mv.diagram.is_some() || is_due) && !mv.fen_after.is_empty() {
                flush(out, &mut buffer);
                out.push(self.diagram(&mv.fen_after)?);
                needs_number = true;
            }
            if !mv.comment_after.is_empty() {
                flush(out, &mut buffer);
                out.push(options.comment_blocks(&mv.comment_after));
                needs_number = true;
            }
            for variation in &mv.variations {
                flush(out, &mut buffer);
                self.line(variation, depth + 1, out)?;
                needs_number = true;
            }
        }
        flush(out, &mut buffer);
        Ok(())
    }

    fn diagram(&mut self, fen: &str) -> Result<String> {
        self.placed += 1;
        self.plies_since = 0;
        let options = self.options;
        let font = FontDiagramOptions {
            profile: options.font.profile.clone(),
            orientation: options.diagram.orientation.clone(),
            border: options.font.border.clone(),
            square_em: options.font.square_em,
            caption: String::new(),
        };
        let mode = options.diagram_mode;
        let (parts, shown) = figure_parts(fen, mode, &font, &options.diagram, self.diagrams)?;
        let (mode, turn, shown) = (mode.name(), side_to_move(fen), xml_escape(&shown));
        Ok(format!(
            r#"<figure class="cb-diagram" data-fen="{shown}" data-stm="{turn}" data-mode="{mode}">{parts}</figure>"#
        ))
    }
}

fn move_span(mv: &Move, options: &BookOptions, force_number: bool) -> String {
    let number = match mv.number_prefix(force_number).as_str() {
        "" => String::new(),
        prefix => format!(r#"<span class="cb-movenum">{prefix}</span>"#),
    };
    let (uci, fen) = (xml_escape(&mv.uci), xml_escape(&mv.fen_after));
    let san = options.show(&mv.san);
    format!(r#"{number}<span class="cb-move" data-uci="{uci}" data-fen="{fen}">{san}</span>"#)
}
