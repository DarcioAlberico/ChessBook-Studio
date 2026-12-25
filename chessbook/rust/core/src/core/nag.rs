//! Numeric Annotation Glyphs.
//!
//! PGN stores annotations as `$14`; a book must print `⩲`. Some Informant
//! symbols have no Unicode code point; those are flagged `needs_glyph` and the
//! layout draws them instead of printing an approximation.
//!
//! Codes 0-139 follow the PGN standard; 140-146 are the Informant extensions
//! that appear in published books.

use std::collections::BTreeMap;
use std::sync::LazyLock;

use crate::json::{Value, json};

/// Decides spacing: a move assessment hugs the move, a position one stands off.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Move,
    Position,
    Other,
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Move => "move",
            Kind::Position => "position",
            Kind::Other => "other",
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Style {
    Unicode,
    Ascii,
    Pgn,
}

impl Style {
    pub fn from_name(name: &str) -> Style {
        match name {
            "pgn" => Style::Pgn,
            "ascii" => Style::Ascii,
            _ => Style::Unicode,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Nag {
    pub code: i64,
    pub unicode: &'static str,
    pub ascii: &'static str,
    pub description: String,
    pub kind: Kind,
    pub needs_glyph: bool,
}

impl Nag {
    /// Most codes above `$23` have a meaning but no printed mark. Typesetting
    /// skips those.
    pub fn has_symbol(&self) -> bool {
        !self.unicode.is_empty() || !self.ascii.is_empty()
    }

    pub fn render(&self, style: Style) -> String {
        let text = match style {
            Style::Pgn => "",
            Style::Unicode if !self.needs_glyph && !self.unicode.is_empty() => self.unicode,
            _ => self.ascii,
        };
        if text.is_empty() { format!("${}", self.code) } else { text.to_string() }
    }

    pub fn to_value(&self) -> Value {
        json!({
            "code": self.code,
            "unicode": self.unicode,
            "ascii": self.ascii,
            "description": self.description,
            "kind": self.kind.name(),
            "needs_glyph": self.needs_glyph,
        })
    }
}

/// Code, unicode, ascii, meaning.
const MOVES: [(i64, &str, &str, &str); 9] = [
    (1, "!", "!", "good move"),
    (2, "?", "?", "poor move"),
    (3, "‼", "!!", "very good move"),
    (4, "⁇", "??", "very poor move"),
    (5, "⁉", "!?", "speculative move"),
    (6, "⁈", "?!", "questionable move"),
    (7, "□", "[]", "forced move; all others lose quickly"),
    (8, "□", "[]", "singular move; no reasonable alternative"),
    (9, "", "", "worst move"),
];

const POSITIONS: [(i64, &str, &str, &str); 4] = [
    (10, "=", "=", "drawish position"),
    (11, "=", "=", "equal chances, quiet position"),
    (12, "=", "=", "equal chances, active position"),
    (13, "∞", "unclear", "unclear position"),
];

/// Meanings of the White/Black pairs, from code 14 on, two codes each.
const PAIRS: [&str; 63] = [
    "has a slight advantage",
    "has a moderate advantage",
    "has a decisive advantage",
    "has a crushing advantage",
    "is in zugzwang",
    "has a slight space advantage",
    "has a moderate space advantage",
    "has a decisive space advantage",
    "has a slight development advantage",
    "has a moderate development advantage",
    "has a decisive development advantage",
    "has the initiative",
    "has a lasting initiative",
    "has the attack",
    "has insufficient compensation for the material deficit",
    "has sufficient compensation for the material deficit",
    "has more than adequate compensation for the material deficit",
    "has a slight centre control advantage",
    "has a moderate centre control advantage",
    "has a decisive centre control advantage",
    "has a slight kingside control advantage",
    "has a moderate kingside control advantage",
    "has a decisive kingside control advantage",
    "has a slight queenside control advantage",
    "has a moderate queenside control advantage",
    "has a decisive queenside control advantage",
    "has a vulnerable first rank",
    "has a well protected first rank",
    "has a poorly protected king",
    "has a well protected king",
    "has a poorly placed king",
    "has a well placed king",
    "has a very weak pawn structure",
    "has a moderately weak pawn structure",
    "has a moderately strong pawn structure",
    "has a very strong pawn structure",
    "has poor knight placement",
    "has good knight placement",
    "has poor bishop placement",
    "has good bishop placement",
    "has poor rook placement",
    "has good rook placement",
    "has poor queen placement",
    "has good queen placement",
    "has poor piece coordination",
    "has good piece coordination",
    "has played the opening very poorly",
    "has played the opening poorly",
    "has played the opening well",
    "has played the opening very well",
    "has played the middlegame very poorly",
    "has played the middlegame poorly",
    "has played the middlegame well",
    "has played the middlegame very well",
    "has played the ending very poorly",
    "has played the ending poorly",
    "has played the ending well",
    "has played the ending very well",
    "has slight counterplay",
    "has moderate counterplay",
    "has decisive counterplay",
    "has moderate time control pressure",
    "has severe time control pressure",
];

/// Printed marks of a pair: unicode for each side, then ascii for each side.
fn pair_marks(code: i64) -> [&'static str; 4] {
    match code {
        14 => ["⩲", "⩱", "+/=", "=/+"],
        16 => ["±", "∓", "+/-", "-/+"],
        18 => ["+−", "−+", "+-", "-+"],
        20 => ["+−−", "−−+", "+--", "--+"],
        22 => ["⊙", "⊙", "(zz)", "(zz)"],
        26 => ["○", "○", "(sp)", "(sp)"],
        32 => ["⟳", "⟳", "(dev)", "(dev)"],
        36 => ["→", "→", "->", "->"],
        40 => ["↑", "↑", "^", "^"],
        44 => ["", "", "=/inf", "=/inf"],
        132 => ["⇆", "⇆", "<=>", "<=>"],
        136 => ["", "", "(t)", "(t)"],
        138 => ["", "", "(tt)", "(tt)"],
        _ => [""; 4],
    }
}

const EXTENSIONS: [(i64, &str, &str); 7] = [
    (140, "∆", "with the idea"),
    (141, "∇", "aimed against"),
    (142, "⌓", "better is"),
    (143, "≤", "worse is"),
    (144, "=", "equivalent is"),
    (145, "RR", "editorial comment"),
    (146, "N", "novelty"),
];

static TABLE: LazyLock<BTreeMap<i64, Nag>> = LazyLock::new(|| {
    let mut table = BTreeMap::new();
    let mut add = |code, unicode, ascii, description: &str, kind, needs_glyph| {
        let description = description.to_string();
        table.insert(code, Nag { code, unicode, ascii, description, kind, needs_glyph });
    };
    add(0, "", "", "null annotation", Kind::Other, false);
    for (code, unicode, ascii, meaning) in MOVES {
        add(code, unicode, ascii, meaning, Kind::Move, false);
    }
    for (code, unicode, ascii, meaning) in POSITIONS {
        add(code, unicode, ascii, meaning, Kind::Position, false);
    }
    for (code, meaning) in (14..).step_by(2).zip(PAIRS) {
        let [white, black, ascii_white, ascii_black] = pair_marks(code);
        // Neither compensation nor the clock has a Unicode code point.
        let glyph = matches!(code, 44 | 136 | 138);
        add(code, white, ascii_white, &format!("White {meaning}"), Kind::Position, glyph);
        add(code + 1, black, ascii_black, &format!("Black {meaning}"), Kind::Position, glyph);
    }
    for (code, unicode, meaning) in EXTENSIONS {
        let ascii = if code >= 145 { unicode } else { meaning };
        add(code, unicode, ascii, meaning, Kind::Other, false);
    }
    table
});

pub fn nag(code: i64) -> Option<&'static Nag> {
    TABLE.get(&code)
}

pub fn known_nags() -> impl Iterator<Item = &'static Nag> {
    TABLE.values()
}

/// Inline suffixes, longest first so that `!!` beats `!`.
pub const SUFFIXES: [(&str, i64); 6] =
    [("!!", 3), ("??", 4), ("!?", 5), ("?!", 6), ("!", 1), ("?", 2)];

/// One code as text. Unknown codes come back as `$N`.
pub fn symbol(code: i64, style: Style) -> String {
    nag(code).map_or_else(|| format!("${code}"), |entry| entry.render(style))
}

/// Codes in the order books print them: move assessments, then the rest.
///
/// Known codes with no printed mark are dropped. Unknown ones stay as `$N`:
/// losing an annotation silently is worse than showing a raw code.
pub fn format_nags(codes: &[i64], style: Style) -> String {
    let mut ordered = codes.to_vec();
    ordered.sort_by_key(|&code| (!is_move_assessment(code), code));
    ordered
        .into_iter()
        .filter(|&code| nag(code).is_none_or(Nag::has_symbol))
        .map(|code| symbol(code, style))
        .collect()
}

/// Turns `!?` into `[5]`. Unrecognised text yields nothing.
pub fn nags_from_suffix(suffix: &str) -> Vec<i64> {
    let mut codes = Vec::new();
    let mut rest = crate::pystr::strip(suffix);
    while let Some((token, code)) = SUFFIXES.iter().find(|(token, _)| rest.starts_with(token)) {
        codes.push(*code);
        rest = &rest[token.len()..];
    }
    codes
}

/// Splits `Nf3!?` into `("Nf3", [5])`. Check marks stay on the move.
pub fn split_suffix(san: &str) -> (&str, Vec<i64>) {
    let body = san.trim_end_matches(['!', '?']);
    (body, nags_from_suffix(&san[body.len()..]))
}

pub fn is_move_assessment(code: i64) -> bool {
    nag(code).is_some_and(|entry| entry.kind == Kind::Move)
}

pub fn is_position_assessment(code: i64) -> bool {
    nag(code).is_some_and(|entry| entry.kind == Kind::Position)
}
