//! The sentinels a service sees in place of what it must not touch.
//!
//! Mathematical white brackets around a number: not a word in any language, so
//! there is nothing in it to translate, and the number is trapped between the
//! two halves. The reader tolerates spaces a service may insert around the
//! number; any other change is what the verification exists to catch.

use std::collections::BTreeSet;
use std::sync::LazyLock;

use regex::Regex;

use crate::error::{Error, Result};
use crate::pystr;
use crate::regexes::compile;

static SENTINEL: LazyLock<Regex> = LazyLock::new(|| compile(r"⟦\s*(\d+)\s*⟧"));

pub fn sentinel(index: usize) -> String {
    format!("⟦{index}⟧")
}

/// The number written in each sentinel of `text`, in order.
pub fn indices(text: &str) -> Vec<u128> {
    SENTINEL.captures_iter(text).map(|found| number(&found[1])).collect()
}

/// Rewrites every sentinel; `with` gets its digits as they are written.
pub fn rewrite(text: &str, with: impl Fn(&str) -> String) -> String {
    SENTINEL.replace_all(text, |found: &regex::Captures| with(&found[1])).into_owned()
}

/// Whether sentinels `0..expected` are all there, once each, and no other.
pub fn intact(text: &str, expected: usize) -> bool {
    let mut found = indices(text);
    found.sort_unstable();
    found.len() == expected && found.into_iter().eq(0..expected as u128)
}

/// Why `text` cannot be restored, if it cannot.
///
/// A missing sentinel is a token the service ate; a duplicated one is a token
/// it invented; an unknown one leaked in from a neighbour of the same batch.
pub fn problem(text: &str, expected: usize) -> Option<String> {
    if intact(text, expected) {
        return None;
    }
    let (mut found, mut duplicated) = (BTreeSet::new(), BTreeSet::new());
    for index in indices(text) {
        if !found.insert(index) {
            duplicated.insert(index);
        }
    }
    let missing: Vec<_> = (0..expected as u128).filter(|index| !found.contains(index)).collect();
    let extra: Vec<_> = found.iter().filter(|&&index| index >= expected as u128).collect();
    Some(format!(
        "translation changed protected tokens; \
         missing={missing:?}, extra={extra:?}, duplicated={:?}",
        Vec::from_iter(duplicated)
    ))
}

/// `text` with each sentinel replaced by its value, and the prose between
/// them passed through `prose`.
pub fn restore(text: &str, values: &[String], prose: fn(&str) -> String) -> Result<String> {
    let mut out = String::with_capacity(text.len());
    let mut done = 0;
    for found in SENTINEL.captures_iter(text) {
        let whole = found.get_match();
        let value = usize::try_from(number(&found[1])).ok().and_then(|index| values.get(index));
        out.push_str(&prose(&text[done..whole.start()]));
        out.push_str(value.ok_or_else(|| Error::new("IndexError", "list index out of range"))?);
        done = whole.end();
    }
    Ok(out + &prose(&text[done..]))
}

fn number(digits: &str) -> u128 {
    ascii_digits(digits).bytes().fold(0u128, |value, digit| {
        value.saturating_mul(10).saturating_add(u128::from(digit - b'0'))
    })
}

/// Rewrites the decimal digits of any script as `0` to `9`: a service that
/// translates into Arabic may well translate the numbers too.
pub fn ascii_digits(text: &str) -> String {
    text.chars()
        .map(|c| {
            if c.is_ascii() || !pystr::is_decimal(c) {
                return c;
            }
            // Unicode encodes each script's digits in a run from zero to nine,
            // and runs that touch have ten members each.
            let below = (0..c as u32).rev().map_while(char::from_u32);
            let position = below.take_while(|&c| pystr::is_decimal(c)).count() % 10;
            char::from(b'0' + position as u8)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_damaged_answer_is_named() {
        assert_eq!(problem("a ⟦ 1 ⟧ b ⟦0⟧", 2), None);
        assert_eq!(
            problem("⟦0⟧⟦0⟧ ⟦7⟧", 2).as_deref(),
            Some("translation changed protected tokens; missing=[1], extra=[7], duplicated=[0]")
        );
    }

    #[test]
    fn numbers_may_come_back_in_another_script() {
        assert_eq!(ascii_digits("٣ ९ １ 𝟗 𝟘 x"), "3 9 1 9 0 x");
        let values = ["a".to_string(), "b".to_string()];
        assert_eq!(restore("⟦١⟧-⟦0⟧", &values, str::to_string).unwrap(), "b-a");
        assert_eq!(restore("⟦2⟧", &values, str::to_string).unwrap_err().kind, "IndexError");
    }
}
