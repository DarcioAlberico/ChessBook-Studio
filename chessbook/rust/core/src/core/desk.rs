//! What the windows show of a game, and what they do with a list of them.

use super::edit;
use super::game::{Game, Move};
use super::pgn::game_to_pgn;
use crate::json::{Get, Value, json};
use crate::pystr;

/// A move with its number, as in `12. Nf3` or `12... Nf6`.
pub fn numbered(ply: i64, san: &str) -> String {
    let mv = Move { ply, ..Move::default() };
    format!("{} {san}", mv.number_prefix(true))
}

/// The rows of the move list, each after the row it belongs under.
///
/// `parent` is that row's index, and null on the main line. `path` addresses
/// the move the way every edit does.
pub fn move_rows(game: &Game) -> Value {
    fn line(moves: &[Move], parent: Option<usize>, prefix: &[usize], rows: &mut Vec<Value>) {
        for (index, mv) in moves.iter().enumerate() {
            let path = [prefix, &[index]].concat();
            let row = rows.len();
            rows.push(json!({
                "path": path,
                "parent": parent,
                "depth": prefix.len() / 2,
                "label": label(mv, index == 0),
                "fen": mv.fen_after,
                "comment": mv.comment_after,
            }));
            for (number, variation) in mv.variations.iter().enumerate() {
                line(variation, Some(row), &[path.as_slice(), &[number]].concat(), rows);
            }
        }
    }
    let mut rows = Vec::new();
    line(&game.moves, None, &[], &mut rows);
    rows.into()
}

/// A move as a book sets it: `12. Nf3!?`, or `12… Nf6` where a line starts or a
/// comment came between.
fn label(mv: &Move, starts_line: bool) -> String {
    let number = match mv.is_white() {
        true => format!("{}. ", mv.move_number()),
        false if starts_line || !mv.comment_before.is_empty() => {
            format!("{}… ", mv.move_number())
        }
        false => String::new(),
    };
    let marks: String = mv
        .nags
        .iter()
        .map(|nag| match nag {
            1 => "!",
            2 => "?",
            3 => "!!",
            4 => "??",
            5 => "!?",
            6 => "?!",
            _ => "",
        })
        .collect();
    let comment = if mv.comment_after.is_empty() { "" } else { "  ▸" };
    format!("{number}{}{marks}{comment}", mv.san)
}

/// Sets the annotation symbols of several moves: `changes` holds a `path` and
/// `nags` for each. One that names no move is passed over.
pub fn annotate(request: &Value) -> Value {
    let mut game = Game::from_value(request.field("game"));
    let applied = request
        .list("changes")
        .iter()
        .filter(|change| {
            edit::set_nags(&mut game, &change.integers("path"), &change.integers("nags")).is_ok()
        })
        .count();
    json!({"game": game.to_value(), "applied": applied, "pgn": game_to_pgn(&game, 80)})
}

/// Which games a filter keeps, in order. `games` holds their headers.
pub fn filter_games(request: &Value) -> Value {
    let filter = Filter::from_value(request.field("filter"));
    let shown: Vec<bool> =
        request.list("games").iter().map(|headers| filter.keeps(headers)).collect();
    json!({"shown": shown})
}

struct Filter {
    player: String,
    event: String,
    eco: String,
    min_elo: i64,
    from_year: i64,
    to_year: i64,
}

impl Filter {
    /// Empty text and zero ask for nothing.
    fn from_value(data: &Value) -> Filter {
        let text = |key: &str| pystr::strip(&data.text(key)).to_lowercase();
        Filter {
            player: text("player"),
            event: text("event"),
            eco: text("eco"),
            min_elo: data.integer("min_elo", 0),
            from_year: data.integer("from_year", 0),
            to_year: data.integer("to_year", 0),
        }
    }

    fn keeps(&self, headers: &Value) -> bool {
        let text = |key: &str| headers.text(key).to_lowercase();
        let elo = |key: &str| headers.integer(key, 0);
        let year = year_of(&headers.text("Date"));
        (text("White").contains(&self.player) || text("Black").contains(&self.player))
            && text("Event").contains(&self.event)
            // A prefix, so that "B" is a whole volume and "B90" one opening.
            && text("ECO").starts_with(&self.eco)
            // Both players: either one would keep every simultaneous display
            // a grandmaster ever gave.
            && (self.min_elo <= 0 || elo("WhiteElo").min(elo("BlackElo")) >= self.min_elo)
            && (self.from_year <= 0 || year.is_some_and(|year| year >= self.from_year))
            && (self.to_year <= 0 || year.is_some_and(|year| year <= self.to_year))
    }
}

/// The year of a `YYYY.MM.DD` tag, where `?` stands for what is not known.
fn year_of(date: &str) -> Option<i64> {
    date.get(..4)?.parse().ok().filter(|year| *year > 0)
}

/// A title for a book nobody named: the tournament, when every game is from the
/// same one, and otherwise the name of the file.
pub fn collection_title(games: &[Game], file_name: &str) -> String {
    let events: Vec<&str> = games.iter().map(|game| pystr::strip(game.header("Event"))).collect();
    match events.as_slice() {
        [first, rest @ ..]
            if !first.is_empty() && *first != "?" && rest.iter().all(|event| event == first) =>
        {
            first.to_string()
        }
        _ => file_name.to_string(),
    }
}

/// Several PGN texts as one file. The blank line is what keeps the last game of
/// one apart from the first of the next.
pub fn join_pgn(texts: &[String]) -> String {
    texts.iter().map(|text| format!("{}\n\n", pystr::strip(text))).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::pgn::parse_pgn_text;

    fn game(text: &str) -> Game {
        parse_pgn_text(text, "").games.remove(0)
    }

    #[test]
    fn rows_follow_reading_order() {
        let game = game("1. e4 $1 {best} e5 (1... c5 2. Nf3 (2. c3 d5)) 2. Nf3 {x} Nc6 *");
        let rows = move_rows(&game);
        let shown: Vec<(String, i64, Option<i64>)> = rows
            .as_array()
            .unwrap()
            .iter()
            .map(|row| (row.text("label"), row.integer("depth", -1), row["parent"].as_i64()))
            .collect();
        let expected = [
            ("1. e4!  ▸", 0, None),
            ("e5", 0, None),
            ("1… c5", 1, Some(1)),
            ("2. Nf3", 1, Some(1)),
            ("2. c3", 2, Some(3)),
            ("d5", 2, Some(3)),
            ("2. Nf3  ▸", 0, None),
            ("Nc6", 0, None),
        ];
        assert_eq!(shown, expected.map(|(label, depth, parent)| (label.into(), depth, parent)));
        assert_eq!(rows[5]["path"], json!([1, 0, 1, 0, 1]));
        assert_eq!(rows[0]["comment"], "best");
        assert!(rows[7].text("fen").starts_with("r1bqkbnr/"));
    }

    #[test]
    fn every_path_names_its_row() {
        let mut game = game("1. e4 e5 (1... c5 2. Nf3 (2. c3 d5) d6) 2. Nf3 (2. f4 exf4) *");
        for row in move_rows(&game).as_array().unwrap() {
            let mv = edit::move_at(&mut game, &row.integers("path")).unwrap();
            assert_eq!(mv.fen_after, row.text("fen"));
        }
    }

    #[test]
    fn annotations_are_applied_and_written() {
        let request = json!({
            "game": game("1. e4 e5 (1... c5) 2. Nf3 *").to_value(),
            "changes": [
                {"path": [1, 0, 0], "nags": [5]},
                {"path": [9], "nags": [1]},
                {"path": [2], "nags": [1, 14]},
            ],
        });
        let reply = annotate(&request);
        assert_eq!(reply["applied"], 2);
        assert_eq!(reply["game"]["moves"][2]["nags"], json!([1, 14]));
        let pgn = reply.text("pgn");
        assert!(pgn.contains("c5 $5") && pgn.contains("Nf3 $1 $14"), "{pgn}");
    }

    #[test]
    fn filters_narrow_a_list() {
        let games = json!([
            {"White": "Kasparov, Garry", "Black": "Karpov, Anatoly", "Event": "WCh",
             "ECO": "B90", "WhiteElo": "2700", "BlackElo": "2720", "Date": "1985.11.09"},
            {"White": "Müller", "Black": "KARPOV", "Event": "Simul", "ECO": "C42",
             "WhiteElo": "?", "BlackElo": "2700", "Date": "????.??.??"},
        ]);
        let shown = |filter: Value| {
            filter_games(&json!({"games": games, "filter": filter}))["shown"].clone()
        };
        assert_eq!(shown(json!({})), json!([true, true]));
        assert_eq!(shown(json!({"player": " karpov "})), json!([true, true]));
        assert_eq!(shown(json!({"player": "MÜLLER"})), json!([false, true]));
        assert_eq!(shown(json!({"event": "wc"})), json!([true, false]));
        assert_eq!(shown(json!({"eco": "b"})), json!([true, false]));
        assert_eq!(shown(json!({"eco": "90"})), json!([false, false]));
        assert_eq!(shown(json!({"min_elo": 2700})), json!([true, false]));
        assert_eq!(shown(json!({"from_year": 1985, "to_year": 1985})), json!([true, false]));
        assert_eq!(shown(json!({"to_year": 1984})), json!([false, false]));
    }

    #[test]
    fn a_title_comes_from_the_tournament_or_the_file() {
        let of = |events: &[&str]| {
            let games: Vec<Game> = events
                .iter()
                .map(|event| game(&format!("[Event \"{event}\"]\n\n1. e4 *")))
                .collect();
            collection_title(&games, "file")
        };
        assert_eq!(of(&["Linares", "Linares "]), "Linares");
        assert_eq!(of(&["Linares", "Dortmund"]), "file");
        assert_eq!(of(&["?"]), "file");
        assert_eq!(of(&["Linares", "?"]), "file");
        assert_eq!(of(&[]), "file");
    }

    #[test]
    fn joined_files_stay_apart() {
        let joined = join_pgn(&["1. e4 *\n".into(), "\n1. d4 *".into()]);
        assert_eq!(joined, "1. e4 *\n\n1. d4 *\n\n");
    }

    #[test]
    fn moves_are_numbered_by_side() {
        assert_eq!(numbered(1, "e4"), "1. e4");
        assert_eq!(numbered(48, "Rxe6"), "24... Rxe6");
    }
}
