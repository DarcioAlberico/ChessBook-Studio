//! What the chess core and the reader of XML say, in Portuguese. They have no
//! languages of their own, and put the values in the sentence themselves, so a
//! sentence is known by what is around them.

use std::sync::LazyLock;

/// The sentences, in pairs of lines.
const SENTENCES: &str = include_str!("../core_words.txt");

struct Sentence {
    /// What is between the values, in English.
    around: Vec<&'static str>,
    own: &'static str,
}

static KNOWN: LazyLock<Vec<Sentence>> = LazyLock::new(|| {
    let pairs = pairs().into_iter();
    pairs.map(|(english, own)| Sentence { around: between(english), own }).collect()
});

fn pairs() -> Vec<(&'static str, &'static str)> {
    let is_sentence = |line: &&str| !line.is_empty() && !line.starts_with("# ");
    let mut lines = SENTENCES.lines().filter(is_sentence);
    std::iter::from_fn(|| Some((lines.next()?, lines.next()?))).collect()
}

/// A sentence cut at `%1`, `%2` and so on, which come in this order.
fn between(mut english: &str) -> Vec<&str> {
    let mut around = Vec::new();
    while let Some((before, after)) = english.split_once(&format!("%{}", around.len() + 1)) {
        around.push(before);
        english = after;
    }
    around.push(english);
    around
}

/// The values of a sentence, if what is around them is this.
fn values<'a>(around: &[&str], said: &'a str) -> Option<Vec<&'a str>> {
    let [first, middle @ .., last] = around else {
        return (around == [said]).then(Vec::new);
    };
    let mut rest = said.strip_prefix(first)?.strip_suffix(last)?;
    let mut values = Vec::new();
    for part in middle {
        let (value, after) = rest.split_once(part)?;
        values.push(value);
        rest = after;
    }
    values.push(rest);
    values.iter().all(|value| !value.is_empty()).then_some(values)
}

/// A reason of the reader of XML without the place that it has in it, as in
/// `unescaped '<' found at 3:14`, and the place.
fn placed(said: &str) -> Option<(String, &str, &str)> {
    let (before, after) = said.split_once(" at ")?;
    let (place, rest) = after.split_at(after.find(' ').unwrap_or(after.len()));
    let (line, column) = place.split_once(':')?;
    let is_number = |text: &str| !text.is_empty() && text.bytes().all(|it| it.is_ascii_digit());
    (is_number(line) && is_number(column)).then(|| (format!("{before}{rest}"), line, column))
}

/// The sentence in Portuguese, or as it is when it is not one of these.
pub fn told(said: &str) -> String {
    if let Some((reason, line, column)) = placed(said) {
        return format!("{} (linha {line}, coluna {column})", told(&reason));
    }
    let found = KNOWN.iter().find_map(|it| Some((it.own, values(&it.around, said)?)));
    let Some((own, values)) = found else { return said.to_string() };
    let mut pieces = own.split('%');
    let mut whole = pieces.next().unwrap_or_default().to_string();
    for piece in pieces {
        let number = piece.chars().next().and_then(|digit| digit.to_digit(10));
        let value = number.and_then(|number| values.get((number as usize).checked_sub(1)?));
        match value {
            // It may be a reason, which is a sentence too.
            Some(value) => whole += &(told(value) + &piece[1..]),
            None => whole += &format!("%{piece}"),
        }
    }
    whole
}

#[cfg(test)]
mod tests {
    use sigil_chess::board::Board;
    use sigil_chess::core::fen::validate_fen;
    use sigil_chess::core::pgn::parse_pgn_text;

    use super::*;

    #[test]
    fn each_sentence_has_the_values_of_the_english_one() {
        let values = |text: &str| {
            let mut values: Vec<String> =
                text.split('%').skip(1).map(|piece| piece.chars().take(1).collect()).collect();
            values.sort();
            values.dedup();
            values
        };
        assert!(pairs().len() > 100);
        for (english, own) in pairs() {
            assert_eq!(values(english), values(own), "{english}");
            assert_eq!(between(english).len(), values(english).len() + 1, "{english}");
            assert_ne!(english, own);
            // None is hidden by one before it that says something else.
            let said = english.replace('%', "v");
            let is_whole = own.replace('%', "v");
            assert_eq!(told(&said), is_whole, "{english}");
        }
    }

    #[test]
    fn what_is_wrong_with_a_position_is_told_in_portuguese() {
        for (fen, own) in [
            ("8/8/8/8/8/8/8/K7 w - - 0 1", "As pretas estão sem rei."),
            ("k7/8/8/8/8/8/8/KP6 w - - 0 1", "Há um peão branco em b1."),
            ("k7/8/8/8/8/8/8/K7 w K - 0 1", "O roque 'K' precisa do rei branco em e1."),
            (
                "k7/8/8/8/8/8/K7 w - - 0 1",
                "A posição precisa de 8 fileiras separadas por '/'; há 7.",
            ),
            ("", "O FEN está vazio."),
        ] {
            let report = validate_fen(fen, None);
            let said: Vec<String> = report.errors().map(|it| told(&it.message)).collect();
            assert!(said.iter().any(|said| said == own), "{said:?}");
        }
    }

    #[test]
    fn what_is_wrong_with_a_game_is_told_with_its_reason() {
        let report = parse_pgn_text("[Result \"talvez\"]\n\n1. e4 e5 2. Ke5 talvez\n", "a.pgn");
        let said: Vec<String> = report.issues.iter().map(|it| told(&it.message)).collect();
        assert!(said[0].starts_with("Partida 1: lance impossível: 'Ke5' em "), "{said:?}");
        assert!(said.iter().any(|it| it == "A partida 1 tem um resultado desconhecido, 'talvez'."));
        let why = Board::from_fen("8/8 w - - 0 1").unwrap_err().to_string();
        assert_eq!(told(&why), "o FEN deveria ter 8 fileiras: '8/8'");
    }

    #[test]
    fn a_reason_of_the_xml_keeps_its_place() {
        let mut book =
            studio_book::Book::new([("l.opf".to_string(), b"<package/>".to_vec())].into());
        let opf = book.opf().unwrap().to_string();
        book.set_text(&opf, "<package>\n<metadata a=\"1\" a=\"2\"/></package>");
        let why = book.problem().unwrap().split_once(": ").unwrap().1;
        assert_eq!(
            told(why),
            "o atributo 'a' aparece duas vezes na mesma tag (linha 2, coluna 17)"
        );
        assert_eq!(told("looked at 3: nothing"), "looked at 3: nothing");
    }

    #[test]
    fn what_nobody_knows_stays_as_it_is() {
        for said in ["", "%1", "Carlsen, Magnus", "Access is denied (os error 5)"] {
            assert_eq!(told(said), said);
        }
    }
}
