//! Repairing a translated book that lost its PGN.
//!
//! A book prepared for translation shows its headers as tokens, and hides a
//! snapshot of them in every game ([`crate::translate::protect`]). When the
//! source folder is gone the book cannot be built again, but the chapters
//! themselves still say what the headers were, and where a game starts.

use std::ops::Range;
use std::sync::LazyLock;

use regex::Regex;

use super::placeholder::side_to_move;
use crate::json::{Get, Value, text_of};
use crate::regexes::{Lookaround, compile, replace};
use crate::render::fontdiag::{
    Css, FontDiagram, FontDiagramOptions, css_for_profile, render_font_diagram,
};
use crate::render::xmltext::xml_escape;
use crate::translate::entities;
use crate::translate::protect::{decode_header, extract_snapshots};

/// The font the recovered boards are set in, as the book will hold it.
pub const FONT_NAME: &str = "chessmerida.ttf";

const PROFILE: &str = "chessmerida";
const BORDER: &str = "thin";

/// A protected header. It stops before a second marker, because some services
/// join two tokens that stood side by side.
static TOKEN: LazyLock<Lookaround> = LazyLock::new(|| {
    Lookaround::compile(r"(?:CBH1_|CBH2_)[A-Za-z0-9_-]+?(?=(?:CBH1_|CBH2_)|[^A-Za-z0-9_-]|$)")
});

static GAME: LazyLock<Regex> =
    LazyLock::new(|| compile(r#"(?s)<section class="cb-game"[^>]*>.*?</section>"#));

/// Whether a chapter still has something a translation protected.
pub fn is_protected(text: &str) -> bool {
    TOKEN.find_iter(text).next().is_some() || !extract_snapshots(text).is_empty()
}

/// The games of a chapter; the whole chapter when none is marked as one.
fn games(text: &str) -> Vec<Range<usize>> {
    let mut games: Vec<_> = GAME.find_iter(text).map(|game| game.range()).collect();
    if games.is_empty() {
        games.push(0..text.len());
    }
    games
}

/// Shows the headers again, and says how many were restored.
///
/// They come from the tokens, and where one was damaged, from the snapshot of
/// the same game. A damaged token no snapshot makes up for stays as it is.
pub fn restore_headers(text: &str) -> (String, usize) {
    let mut restored = 0;
    let text =
        replace(text, games(text).into_iter(), |game| match extract_snapshots(game).first() {
            Some(snapshot) => from_snapshot(game, snapshot.field("headers"), &mut restored),
            None => game.to_string(),
        });
    let text = replace(&text, TOKEN.find_iter(&text), |token| {
        let value = decode_header(token);
        restored += usize::from(value != token);
        entities::escape(&value)
    });
    (text, restored)
}

fn from_snapshot(game: &str, headers: &Value, restored: &mut usize) -> String {
    /// The paragraph a header stands in, the element that shows it, and its tag.
    const PLACES: [(&str, &str, &str); 8] = [
        ("cb-white", "cb-name", "White"),
        ("cb-black", "cb-name", "Black"),
        ("cb-white", "cb-elo", "WhiteElo"),
        ("cb-black", "cb-elo", "BlackElo"),
        ("cb-event", "cb-event-name", "Event"),
        ("cb-event", "cb-site", "Site"),
        ("cb-event", "cb-round", "Round"),
        ("cb-event", "cb-date", "Date"),
    ];
    static PATTERNS: LazyLock<Vec<(Regex, Regex, &str)>> = LazyLock::new(|| {
        let has = |class: &str| format!(r#"\b[^>]*class="(?:[^"]*\s)?{class}(?:\s[^"]*)?"[^>]*>"#);
        PLACES
            .iter()
            .map(|(paragraph, shown, tag)| {
                (
                    compile(&format!("(?s)<p{}(.*?)</p>", has(paragraph))),
                    compile(&format!("(?s)<(?:span|time){}(.*?)</(?:span|time)>", has(shown))),
                    *tag,
                )
            })
            .collect()
    });

    let mut game = game.to_string();
    for (paragraph, shown, tag) in PATTERNS.iter() {
        let header = match headers.field(tag) {
            Value::Null => continue,
            header => text_of(header),
        };
        let value = entities::escape(&header);
        let value = if *tag == "Round" { format!("({value})") } else { value };
        let place = paragraph.captures(&game).and_then(|found| found.get(1)).and_then(|inner| {
            let old = shown.captures(inner.as_str())?.get(1)?.range();
            Some(inner.start() + old.start..inner.start() + old.end)
        });
        // A service may have joined the next header to this one, so what can
        // still be read is left to its token.
        let is_shown = |old: &str| {
            old == value || TOKEN.find_iter(old).any(|token| decode_header(&old[token]) == header)
        };
        if let Some(place) = place.filter(|place| !is_shown(&game[place.clone()])) {
            game.replace_range(place, &value);
            *restored += 1;
        }
    }
    game
}

/// A chapter with diagrams put back.
pub struct Redrawn {
    pub text: String,
    pub placed: usize,
    /// What the book's stylesheet needs for them.
    pub css: String,
}

/// Puts a diagram under the header of every game that shows none, from the
/// position its first move or its snapshot records.
pub fn restore_diagrams(text: &str) -> Redrawn {
    let options =
        FontDiagramOptions { profile: PROFILE.into(), border: BORDER.into(), ..Default::default() };
    let mut css = String::new();
    let (text, placed) = redraw(text, |fen| {
        let diagram = render_font_diagram(fen, &options).ok()?;
        if css.is_empty() {
            let href = format!("../Fonts/{FONT_NAME}");
            let settings = Css { font_href: &href, border: BORDER, ..Css::default() };
            css = css_for_profile(&diagram.profile, settings);
        }
        Some(figure(&diagram))
    });
    Redrawn { text, placed, css }
}

/// Puts what `draw` makes of the position under the header of every game that
/// shows no diagram, and says how many there were.
pub fn redraw(text: &str, mut draw: impl FnMut(&str) -> Option<String>) -> (String, usize) {
    let mut placed = 0;
    let text = replace(text, GAME.find_iter(text).map(|game| game.range()), |game| {
        let figure = missing_diagram(game).and_then(|(at, fen)| Some((at, draw(&fen)?)));
        let Some((at, figure)) = figure else { return game.to_string() };
        placed += 1;
        format!("{}\n{figure}{}", &game[..at], &game[at..])
    });
    (text, placed)
}

/// Where a game's diagram is missing, and the position it is to show.
fn missing_diagram(game: &str) -> Option<(usize, String)> {
    static FEN: LazyLock<Regex> = LazyLock::new(|| compile(r#"data-fen="([^"]+)""#));
    const HEADER_END: &str = "</header>";
    let at = game.find(HEADER_END)? + HEADER_END.len();
    if game.contains("cb-diagram") {
        return None;
    }
    let fen = match FEN.captures_at(game, at) {
        Some(found) => found[1].to_string(),
        None => extract_snapshots(game).first()?.some_text("start_fen")?,
    };
    Some((at, fen))
}

fn figure(diagram: &FontDiagram) -> String {
    let fen = &diagram.fen;
    format!(
        "<figure class=\"cb-diagram\" data-fen=\"{}\" data-stm=\"{}\" data-mode=\"font\">{}\
         <figcaption class=\"cb-diagram-caption\"><span class=\"cb-stm-marker\" \
         aria-label=\"Side to move\"></span></figcaption></figure>\n{}",
        xml_escape(fen),
        side_to_move(fen),
        diagram.to_xhtml(Css::default().css_class),
        lichess_link(fen)
    )
}

/// What the author's own books have under such a diagram.
pub fn lichess_link(fen: &str) -> String {
    format!(
        "<p class=\"cb-lichess-link\"><a href=\"https://lichess.org/analysis/{}\" \
         rel=\"external\">Analisar esta posição no Lichess</a></p>\n",
        // Nothing in a FEN needs percent-encoding but its spaces.
        fen.replace(' ', "_"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::pgn::parse_pgn_text;
    use crate::translate::protect::{encode_header, snapshot_svg};

    /// A game as a translated book shows it: `White` and `Event` in tokens.
    fn section(white: &str, event: &str) -> String {
        let pgn = format!("[White \"{white}\"]\n[Event \"{event}\"]\n[Round \"3\"]\n\n1. e4 *");
        let game = parse_pgn_text(&pgn, "").games.remove(0);
        format!(
            "<section class=\"cb-game\" id=\"g\"><header>\
             <p class=\"cb-player cb-white\"><span class=\"cb-name\">{}</span></p>\
             <p class=\"cb-event\"><span class=\"cb-event-name\">{}</span> \
             <span class=\"cb-round\">({})</span></p></header>{}</section>",
            encode_header(white),
            encode_header(event),
            encode_header("3"),
            snapshot_svg(&game)
        )
    }

    fn shown(text: &str) -> Vec<String> {
        compile("<span[^>]*>(.*?)</span>").captures_iter(text).map(|f| f[1].to_string()).collect()
    }

    #[test]
    fn headers_are_restored() {
        let chapter = section("A & B", "Lição") + &section("C", "D");
        assert!(is_protected(&chapter));
        let (text, restored) = restore_headers(&chapter);
        assert_eq!(shown(&text), ["A &amp; B", "Lição", "(3)", "C", "D", "(3)"]);
        assert_eq!(restored, 6);
        assert_eq!(restore_headers(&text), (text.clone(), 0));
    }

    #[test]
    fn a_snapshot_makes_up_for_damaged_tokens() {
        let damaged = section("A", "B").replace("CBH2_", "CBH2 ");
        assert_eq!(shown(&restore_headers(&damaged).0), ["A", "B", "(3)"]);
    }

    #[test]
    fn a_game_never_takes_the_names_of_another() {
        let chapter = section("A", "B").replace("CBS2_", "CBS2_9") + &section("C", "D");
        assert_eq!(shown(&restore_headers(&chapter).0), ["A", "B", "(3)", "C", "D", "(3)"]);
        // Two headers a service joined are both still there.
        let joined = section("A", "B").replace("</span> <span class=\"cb-round\">", "");
        assert_eq!(shown(&restore_headers(&joined).0), ["A", "B(3)"]);
        // A player whose rating the page does not show keeps the next one's away.
        let rated =
            "<p class=\"cb-white\"></p><p class=\"cb-black\"><span class=\"cb-elo\">1</span></p>";
        let mut restored = 0;
        let headers = crate::json::json!({"WhiteElo": "2700"});
        assert_eq!(from_snapshot(rated, &headers, &mut restored), rated);
    }

    #[test]
    fn joined_and_damaged_tokens() {
        let joined = format!("<p>{}{} x</p>", "CBH1_QSAmIEI", encode_header("é"));
        assert_eq!(restore_headers(&joined), ("<p>A &amp; Bé x</p>".into(), 2));
        let damaged = "<p>CBH2_9_9_9 CBH1_ CBH1_é</p>";
        assert_eq!(restore_headers(damaged), (damaged.into(), 0));
        assert!(!is_protected("CBH1_ and CBH3_x"));
    }
}
