//! The chess terminology the program ships with.
//!
//! Every rule goes from English to a target language and is a suggestion.
//! English patterns cannot match Portuguese or Italian prose by accident, so a
//! seed rule can never corrupt a translation that was already right. Gaps are
//! deliberate: where the established term was not certain, no rule is better
//! than a wrong one.

use super::glossary::{Kind, Rule};

const LANGUAGES: [&str; 6] = ["pt", "es", "fr", "de", "it", "ru"];

/// English terms, each with its translations in the order of [`LANGUAGES`].
#[rustfmt::skip]
const SEED: [(&str, [&str; 6]); 41] = [
    ("king", ["rei", "rey", "roi", "König", "re", "король"]),
    ("queen", ["dama", "dama", "dame", "Dame", "donna", "ферзь"]),
    ("rook", ["torre", "torre", "tour", "Turm", "torre", "ладья"]),
    ("rooks", ["torres", "torres", "tours", "Türme", "torri", "ладьи"]),
    ("bishop", ["bispo", "alfil", "fou", "Läufer", "alfiere", "слон"]),
    ("bishops", ["bispos", "alfiles", "fous", "Läufer", "alfieri", "слоны"]),
    ("knight", ["cavalo", "caballo", "cavalier", "Springer", "cavallo", "конь"]),
    ("knights", ["cavalos", "caballos", "cavaliers", "Springer", "cavalli", "кони"]),
    ("pawn", ["peão", "peón", "pion", "Bauer", "pedone", "пешка"]),
    ("pawns", ["peões", "peones", "pions", "Bauern", "pedoni", "пешки"]),
    ("White", ["as brancas", "las blancas", "les blancs", "Weiß", "il bianco", "белые"]),
    ("Black", ["as pretas", "las negras", "les noirs", "Schwarz", "il nero", "чёрные"]),
    ("check", ["xeque", "jaque", "échec", "Schach", "scacco", "шах"]),
    ("checkmate", ["xeque-mate", "jaque mate", "échec et mat", "Schachmatt", "scacco matto", "мат"]),
    ("stalemate", ["rei afogado", "ahogado", "pat", "Patt", "stallo", "пат"]),
    ("castling", ["roque", "enroque", "roque", "Rochade", "arrocco", "рокировка"]),
    ("draw", ["empate", "tablas", "partie nulle", "Remis", "patta", "ничья"]),
    ("resigns", ["abandona", "abandona", "abandonne", "gibt auf", "abbandona", "сдаётся"]),
    ("square", ["casa", "casilla", "case", "Feld", "casa", "поле"]),
    ("file", ["coluna", "columna", "colonne", "Linie", "colonna", "вертикаль"]),
    ("rank", ["fileira", "fila", "rangée", "Reihe", "traversa", "горизонталь"]),
    ("open file", ["coluna aberta", "columna abierta", "colonne ouverte", "offene Linie", "colonna aperta", ""]),
    ("kingside", ["ala do rei", "flanco de rey", "aile roi", "Königsflügel", "ala di re", ""]),
    ("queenside", ["ala da dama", "flanco de dama", "aile dame", "Damenflügel", "ala di donna", ""]),
    ("pin", ["cravada", "clavada", "clouage", "Fesselung", "inchiodatura", "связка"]),
    ("fork", ["garfo", "horquilla", "fourchette", "Gabel", "forchetta", "вилка"]),
    ("skewer", ["espeto", "enfilada", "", "Spieß", "infilata", ""]),
    ("sacrifice", ["sacrifício", "sacrificio", "", "Opfer", "sacrificio", "жертва"]),
    ("discovered check", ["xeque descoberto", "jaque descubierto", "", "Abzugsschach", "scacco di scoperta", ""]),
    ("opening", ["abertura", "apertura", "ouverture", "Eröffnung", "apertura", "дебют"]),
    ("middlegame", ["meio-jogo", "medio juego", "milieu de partie", "Mittelspiel", "medio gioco", "миттельшпиль"]),
    ("endgame", ["final", "final", "finale", "Endspiel", "finale", "эндшпиль"]),
    ("passed pawn", ["peão passado", "peón pasado", "pion passé", "Freibauer", "pedone passato", ""]),
    ("isolated pawn", ["peão isolado", "peón aislado", "pion isolé", "isolierter Bauer", "pedone isolato", ""]),
    ("doubled pawns", ["peões dobrados", "peones doblados", "pions doublés", "Doppelbauern", "pedoni doppiati", ""]),
    ("outpost", ["posto avançado", "puesto avanzado", "", "Stützpunkt", "avamposto", ""]),
    ("initiative", ["iniciativa", "iniciativa", "", "Initiative", "iniziativa", "инициатива"]),
    ("counterplay", ["contrajogo", "contrajuego", "contre-jeu", "Gegenspiel", "controgioco", ""]),
    ("blunder", ["erro grave", "error grave", "gaffe", "grober Fehler", "errore grave", ""]),
    ("threat", ["ameaça", "amenaza", "menace", "Drohung", "minaccia", "угроза"]),
    ("advantage", ["vantagem", "ventaja", "avantage", "Vorteil", "vantaggio", "преимущество"]),
];

pub fn seed_rules() -> impl Iterator<Item = Rule> {
    SEED.iter().flat_map(|(term, translations)| {
        LANGUAGES.iter().zip(translations).filter(|(_, translation)| !translation.is_empty()).map(
            |(language, translation)| Rule {
                pattern: term.to_string(),
                replacement: translation.to_string(),
                kind: Kind::Suggestion,
                priority: 0,
                scope: language.to_string(),
            },
        )
    })
}
