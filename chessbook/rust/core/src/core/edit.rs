//! Editing a game tree: promote, demote, delete, annotate.
//!
//! A move is addressed by a path that alternates move index and variation
//! index. `[3]` is the fourth move of the main line; `[3, 0, 1]` is the second
//! move of the first variation hanging off it. A promotion renumbers all that
//! follows, so every edit returns where the cursor should go.

use super::game::{Game, Move};
use crate::board::Board;
use crate::json::{Value, json};

/// Where the cursor goes, or why the edit did nothing.
pub type Edit = Result<Vec<i64>, &'static str>;

/// The reply callers get: the game as it is now, and the outcome.
pub fn to_value(game: &Game, path: &[i64], edit: Edit) -> Value {
    let (ok, path, message) = match edit {
        Ok(path) => (true, path, ""),
        Err(message) => (false, path.to_vec(), message),
    };
    json!({"ok": ok, "game": game.to_value(), "path": path, "message": message})
}

const NO_MOVE: &str = "no such move";
const NO_VARIATION: &str = "no such variation";

fn at<T>(items: &mut [T], index: i64) -> Option<&mut T> {
    items.get_mut(usize::try_from(index).ok()?)
}

pub fn move_at<'g>(game: &'g mut Game, path: &[i64]) -> Option<&'g mut Move> {
    let (&last, steps) = path.split_last()?;
    let (steps, rest) = steps.as_chunks::<2>();
    if !rest.is_empty() {
        return None;
    }
    let mut line = &mut game.moves;
    for &[position, variation] in steps {
        line = at(&mut at(line, position)?.variations, variation)?;
    }
    at(line, last)
}

/// The line a move lives in, so that it can be cut or spliced, and its index.
fn line_of<'g>(game: &'g mut Game, path: &[i64]) -> Option<(&'g mut Vec<Move>, usize)> {
    let (&last, steps) = path.split_last()?;
    let mut line = &mut game.moves;
    for step in steps.chunks(2) {
        // With an even number of indices the last one names both.
        let variation = step.get(1).copied().unwrap_or(last);
        line = at(&mut at(line, step[0])?.variations, variation)?;
    }
    let position = usize::try_from(last).ok()?;
    (position < line.len()).then_some((line, position))
}

/// Makes the variation holding `path` the main line at its branch point. The
/// line it replaces becomes a variation there, so nothing is lost.
pub fn promote_variation(game: &mut Game, path: &[i64]) -> Edit {
    let [branch @ .., variation, _] = path else {
        return Err("that move is already on the main line");
    };
    if branch.is_empty() {
        return Err("that move is already on the main line");
    }
    let (line, position) = line_of(game, branch).ok_or(NO_MOVE)?;
    let owner = &mut line[position];
    let promoted = at(&mut owner.variations, *variation).ok_or(NO_VARIATION)?;
    if promoted.is_empty() {
        return Err("that variation is empty");
    }
    let mut promoted = std::mem::take(promoted);

    // The other variations move with the branch, and the displaced line joins
    // them.
    let mut variations = std::mem::take(&mut owner.variations);
    variations.remove(*variation as usize);
    variations.push(line.split_off(position));
    promoted[0].variations = variations;
    line.append(&mut promoted);

    renumber(game);
    Ok(branch.to_vec())
}

/// Swaps the line from `path` on with its first variation.
pub fn demote_to_variation(game: &mut Game, path: &[i64]) -> Edit {
    let (line, position) = line_of(game, path).ok_or(NO_MOVE)?;
    if line[position].variations.is_empty() {
        return Err("there is no variation to promote in its place");
    }
    promote_variation(game, &[path, &[0, 0]].concat())
}

/// Removes the whole variation that `path` points into.
pub fn delete_variation(game: &mut Game, path: &[i64]) -> Edit {
    let [branch @ .., variation, _] = path else {
        return Err("that is the main line, not a variation");
    };
    if branch.is_empty() {
        return Err("that is the main line, not a variation");
    }
    let (line, position) = line_of(game, branch).ok_or(NO_MOVE)?;
    let variations = &mut line[position].variations;
    at(variations, *variation).ok_or(NO_VARIATION)?;
    variations.remove(*variation as usize);
    renumber(game);
    Ok(branch.to_vec())
}

/// Drops a move and everything after it, with the move's own variations.
pub fn delete_from(game: &mut Game, path: &[i64]) -> Edit {
    let (line, position) = line_of(game, path).ok_or(NO_MOVE)?;
    if position == 0 && path.len() >= 3 {
        // A variation cut at its first move would print as "()".
        return delete_variation(game, path);
    }
    line.truncate(position);
    renumber(game);
    // The cursor goes to where the line now ends.
    let mut landing = path.to_vec();
    landing.pop();
    if position > 0 {
        landing.push(position as i64 - 1);
    } else {
        landing.pop();
    }
    Ok(landing)
}

/// Attaches prose to a move. An empty string removes it.
pub fn set_comment(game: &mut Game, path: &[i64], text: &str, before: bool) -> Edit {
    let mv = move_at(game, path).ok_or(NO_MOVE)?;
    let comment = if before { &mut mv.comment_before } else { &mut mv.comment_after };
    *comment = text.into();
    Ok(path.to_vec())
}

/// Replaces a move's annotation symbols.
pub fn set_nags(game: &mut Game, path: &[i64], nags: &[i64]) -> Edit {
    let mv = move_at(game, path).ok_or(NO_MOVE)?;
    mv.nags = nags.iter().copied().filter(|code| (0..=255).contains(code)).collect();
    mv.nags.sort_unstable();
    mv.nags.dedup();
    Ok(path.to_vec())
}

/// Restores ply numbers, which is what the book prints move numbers from.
fn renumber(game: &mut Game) {
    fn line(moves: &mut [Move], first: i64) {
        for (ply, mv) in (first..).zip(moves) {
            mv.ply = ply;
            // A variation replaces the move it hangs off, so it starts level.
            mv.variations.iter_mut().for_each(|variation| line(variation, ply));
        }
    }
    let first = game
        .start_fen
        .as_deref()
        .filter(|fen| !fen.is_empty())
        .and_then(|fen| Board::from_fen(fen).ok())
        .map_or(1, |board| board.ply() + 1);
    line(&mut game.moves, first);
}
