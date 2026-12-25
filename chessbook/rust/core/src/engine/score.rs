//! What an evaluation is worth.

use std::ops::Neg;

use crate::json::{Value, json};

/// What a mate is worth in centipawns for arithmetic. Mate in n comes out as
/// `MATE_VALUE - n`, so a faster mate outranks a slower one and both outrank
/// any material advantage.
pub const MATE_VALUE: i64 = 10000;

/// An evaluation from one side's point of view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Score {
    Cp(i64),
    /// Moves until mate, negative when it is this side that is mated.
    /// `Mate(0)` is being mated already.
    Mate(i64),
    /// Having mated: the other side of `Mate(0)`, which has no sign of its own.
    MateGiven,
}

impl Score {
    /// `cp` and `mate` are the readable pair -- exactly one of them is set, the
    /// way an engine reports it. `value` is the number to do arithmetic with.
    pub fn to_value(self) -> Value {
        let (cp, mate, value) = match self {
            Score::Cp(cp) => (Some(cp), None, cp),
            Score::Mate(moves) if moves > 0 => (None, Some(moves), MATE_VALUE - moves),
            Score::Mate(moves) => (None, Some(moves), (-MATE_VALUE).saturating_sub(moves)),
            Score::MateGiven => (None, Some(0), MATE_VALUE),
        };
        json!({"cp": cp, "mate": mate, "value": value, "text": self.text()})
    }

    /// How a book prints it: `+1.24`, `-0.35`, `#5`, `#-3`.
    pub fn text(self) -> String {
        match self {
            Score::Cp(cp) => format!("{:+.2}", cp as f64 / 100.0),
            Score::Mate(moves) if moves > 0 => format!("#{moves}"),
            Score::Mate(moves) => format!("#-{}", moves.unsigned_abs()),
            Score::MateGiven => "#-0".into(),
        }
    }
}

impl Neg for Score {
    type Output = Score;

    fn neg(self) -> Score {
        match self {
            Score::Cp(cp) => Score::Cp(cp.saturating_neg()),
            Score::Mate(0) => Score::MateGiven,
            Score::Mate(moves) => Score::Mate(moves.saturating_neg()),
            Score::MateGiven => Score::Mate(0),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_faster_mate_is_worth_more_and_material_less() {
        let value = |score: Score| score.to_value()["value"].as_i64();
        assert_eq!(value(Score::Mate(3)), Some(9997));
        assert_eq!(value(Score::Mate(-3)), Some(-9997));
        assert_eq!(value(-Score::Mate(0)), Some(10000));
        assert_eq!(value(Score::Mate(0)), Some(-10000));
        assert_eq!(value(-Score::Cp(35)), Some(-35));
    }

    #[test]
    fn scores_read_as_a_book_prints_them() {
        assert_eq!(Score::Cp(124).text(), "+1.24");
        assert_eq!(Score::Cp(-35).text(), "-0.35");
        assert_eq!(Score::Cp(0).text(), "+0.00");
        assert_eq!(Score::Mate(5).text(), "#5");
        assert_eq!(Score::Mate(-3).text(), "#-3");
    }
}
