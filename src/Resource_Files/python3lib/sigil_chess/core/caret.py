"""Where in the game is the caret?

The PGN tab shows a board next to the text. Put the cursor after ``24. Nxe6``
and that is the position you see. This module answers the only question that
makes that work: given the whole file and a character offset into it, which
position is the author looking at?

Three things make it more than "replay the moves":

Variations
    A caret inside ``(12. Bc4 e5)`` is looking at the variation, not the main
    line. Entering a bracket un-plays the move that was just made and the
    variation continues from there; leaving it restores what was set aside.
    Getting this wrong shows a board that is plausible and false, which is
    worse than showing nothing.

Many games in one file
    The offset selects a game before it selects a move, and each game may
    carry its own ``FEN`` header to start from.

Text that is mid-edit
    An author typing ``Nxe6`` produces ``N``, ``Nx``, ``Nxe`` on the way. None
    of those is a move. Replay stops at the first token it cannot play and
    reports it, so the board holds the last position that was real instead of
    blanking or complaining on every keystroke.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import re
from dataclasses import dataclass
from typing import Any

import chess

from sigil_chess.core.fen import STARTING_FEN

__all__ = ["CaretPosition", "resolve_caret"]

#: A tag pair on a line of its own: ``[Event "Wijk aan Zee"]``.
_TAG_LINE_RE = re.compile(r'^\s*\[\s*(\w+)\s*"((?:[^"\\]|\\.)*)"\s*\]\s*$')

#: A move number with its dots, which carries no information we replay from --
#: the board already knows whose turn it is.
_MOVE_NUMBER_RE = re.compile(r"^\d+\.*$")

#: What real files glue onto a move: the number in front (``12.Nf3``,
#: ``12...Nf6``) and annotations behind (``Nf3!?``, ``Nf3$1``).
_DECORATION_RE = re.compile(r"^\d*\.+|(?:\$\d+|[!?])+$")

#: Numeric annotation glyphs, and the symbolic suffixes that mean the same.
_NAG_RE = re.compile(r"^\$\d+$")

_RESULTS = frozenset({"1-0", "0-1", "1/2-1/2", "1/2", "*"})

#: Tokens that sit in movetext without being moves. Kept in step with
#: pgn._NON_MOVE_TOKENS; both exist because Informant-style sources write
#: evaluation symbols inline.
_NON_MOVE_TOKENS = frozenset(
    {
        "e.p.", "ep", "N", "RR", "TN", "D",
        "=", "+-", "-+", "+/-", "-/+", "+/=", "=/+", "+=", "=+",
        "!", "?", "!!", "??", "!?", "?!",
        "∞", "±", "∓", "⩲", "⩱", "→", "↑", "⇆", "∆", "⊙",
    }
)


@dataclass(frozen=True)
class CaretPosition:
    """The board the caret is looking at."""

    #: The position, always a full FEN. Never empty: a caret before any move
    #: resolves to the game's starting position.
    fen: str = STARTING_FEN

    #: Which game in the file, counting from zero.
    game_index: int = 0

    #: Plies played to reach this position, from the game's own start.
    ply: int = 0

    #: The move that produced it, in SAN. Empty at the start of a game.
    san: str = ""

    #: True when the caret is inside a variation rather than the main line.
    in_variation: bool = False

    #: The token replay stopped on, empty when it read everything. This is the
    #: normal state while an author is typing a move, not an error to report.
    unread_token: str = ""

    def to_dict(self) -> dict[str, Any]:
        return {
            "fen": self.fen,
            "game_index": self.game_index,
            "ply": self.ply,
            "san": self.san,
            "in_variation": self.in_variation,
            "unread_token": self.unread_token,
        }


def resolve_caret(text: str, offset: int) -> CaretPosition:
    """Resolve a character offset in PGN text to a position.

    ``offset`` is clamped, so a caret past the end of the text resolves to the
    end of the last game rather than raising.
    """
    if not text:
        return CaretPosition()
    offset = max(0, min(offset, len(text)))

    game_start, game_index, start_fen = _locate_game(text, offset)
    movetext_start = _skip_tag_section(text, game_start)
    if movetext_start > offset:
        # The caret is still in the headers: the game has not started.
        return CaretPosition(fen=start_fen, game_index=game_index)

    return _replay(
        text[movetext_start:offset], start_fen=start_fen, game_index=game_index
    )


# --------------------------------------------------------------------------
# Finding the game
# --------------------------------------------------------------------------


def _locate_game(text: str, offset: int) -> tuple[int, int, str]:
    """Start offset, index and starting FEN of the game containing ``offset``.

    Games are separated by the tag section that opens each one. The rule is
    the one every PGN reader uses: a tag line that follows movetext begins a
    new game. Testing for ``[Event`` specifically would lose the games that
    real files ship without one.
    """
    game_start = 0
    game_index = 0
    seen_movetext = False
    position = 0

    for line in text.splitlines(keepends=True):
        line_start = position
        position += len(line)
        stripped = line.strip()

        if not stripped:
            continue

        if _TAG_LINE_RE.match(line):
            if seen_movetext:
                if line_start > offset:
                    break
                game_start = line_start
                game_index += 1
                seen_movetext = False
        else:
            seen_movetext = True

    return game_start, game_index, _start_fen(text, game_start)


def _skip_tag_section(text: str, game_start: int) -> int:
    """The offset where the movetext of the game at ``game_start`` begins."""
    position = game_start
    for line in text[game_start:].splitlines(keepends=True):
        if line.strip() and not _TAG_LINE_RE.match(line):
            return position
        position += len(line)
    return position


def _start_fen(text: str, game_start: int) -> str:
    """The ``FEN`` header of the game at ``game_start``, or the initial array.

    A malformed FEN header falls back to the standard position rather than
    failing: the validator is where a bad header gets reported, and a tab that
    refuses to show a board because of one is a tab that is no use for fixing
    it.
    """
    for line in text[game_start:].splitlines():
        if not line.strip():
            continue
        match = _TAG_LINE_RE.match(line)
        if not match:
            break
        if match.group(1).lower() == "fen":
            candidate = match.group(2).replace('\\"', '"').replace("\\\\", "\\")
            try:
                return chess.Board(candidate).fen()
            except ValueError:
                return STARTING_FEN
    return STARTING_FEN


# --------------------------------------------------------------------------
# Replay
# --------------------------------------------------------------------------


def _replay(movetext: str, *, start_fen: str, game_index: int) -> CaretPosition:
    try:
        board = chess.Board(start_fen)
    except ValueError:
        board = chess.Board()

    #: Positions set aside on entering a variation, restored on leaving it.
    stack: list[chess.Board] = []
    last_san = ""
    #: Parallel to `stack`: the move that was showing before each `(`.
    san_stack: list[str] = []

    for token in _tokens(movetext):
        if token == "(":
            stack.append(board.copy())
            san_stack.append(last_san)
            if board.move_stack:
                # A variation replaces the move just played, so take it back.
                board.pop()
                last_san = ""
            continue

        if token == ")":
            if stack:
                board = stack.pop()
                last_san = san_stack.pop()
            continue

        san = _DECORATION_RE.sub("", token)
        if not san or _is_noise(token) or _is_noise(san):
            continue

        try:
            move = board.parse_san(san)
        except (ValueError, AssertionError):
            # Not a move we can play: an unfinished one the author is typing,
            # or a genuinely illegal one. Either way the honest board is the
            # last one that was real.
            return CaretPosition(
                fen=board.fen(),
                game_index=game_index,
                ply=len(board.move_stack),
                san=last_san,
                in_variation=bool(stack),
                unread_token=token,
            )
        board.push(move)
        last_san = san

    return CaretPosition(
        fen=board.fen(),
        game_index=game_index,
        ply=len(board.move_stack),
        san=last_san,
        in_variation=bool(stack),
    )


def _is_noise(token: str) -> bool:
    """True for a token that is legitimately in movetext but is not a move."""
    return (
        _MOVE_NUMBER_RE.match(token) is not None
        or _NAG_RE.match(token) is not None
        or token in _RESULTS
        or token in _NON_MOVE_TOKENS
    )


def _tokens(movetext: str) -> list[str]:
    """Split movetext into moves and the two bracket tokens.

    Comments are dropped rather than returned, including an unterminated one:
    a caret inside ``{ this move loses to`` is inside prose, and the position
    to show is the one before the comment opened.
    """
    tokens: list[str] = []
    index = 0
    length = len(movetext)

    while index < length:
        char = movetext[index]

        if char.isspace():
            index += 1
        elif char == "{":
            close = movetext.find("}", index)
            index = length if close < 0 else close + 1
        elif char == ";":
            newline = movetext.find("\n", index)
            index = length if newline < 0 else newline + 1
        elif char == "%" and (index == 0 or movetext[index - 1] == "\n"):
            # The PGN escape mechanism: the rest of the line is not movetext.
            newline = movetext.find("\n", index)
            index = length if newline < 0 else newline + 1
        elif char in "()":
            tokens.append(char)
            index += 1
        elif char in "<>}":
            # Two are reserved by the standard; the third closes a comment that
            # is not open, as nested braces in a comment leave behind.
            index += 1
        else:
            end = index
            while end < length and not movetext[end].isspace() and movetext[end] not in "(){};":
                end += 1
            tokens.append(movetext[index:end])
            index = end

    return tokens
