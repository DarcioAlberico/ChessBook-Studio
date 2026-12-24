"""The book's notation, inside the annotator's prose.

Comments are written in English SAN, like the rest of a PGN. A Portuguese book
prints ``Cf3`` in its movetext, so it has to print ``Cf3`` in the sentence
about that move too.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from collections.abc import Callable

from sigil_chess.core.san import PIECE_LETTERS, parse_san
from sigil_chess.core.xhtml_translate import chess_token_pattern
from sigil_chess.render.xmltext import xml_escape

__all__ = ["prose_renderer"]

_ENGLISH_LETTERS = frozenset(PIECE_LETTERS["en"].values())


def prose_renderer(
    comment: str,
    *,
    language: str,
    figurine: bool,
    show: Callable[[str], str],
) -> Callable[[str], str]:
    """How to turn the paragraphs of *comment* into markup.

    *show* takes one English SAN token and returns it as the movetext would
    print it. Text that names no piece is only escaped, and so is the whole
    comment when it is already written in the book's language: ``R`` is a rook
    in English and a king in Portuguese, so converting it again would turn a
    king move into a rook move.
    """
    if (language == "en" and not figurine) or _written_in(comment, language):
        return xml_escape
    pattern = chess_token_pattern("en")

    def render(text: str) -> str:
        out: list[str] = []
        done = 0
        for match in pattern.finditer(text):
            token = match.group(0).rstrip("!?")
            if not _names_a_piece(token):
                continue
            out.append(xml_escape(text[done : match.start()]))
            out.append(show(token))
            done = match.start() + len(token)
        out.append(xml_escape(text[done:]))
        return "".join(out)

    return render


def _names_a_piece(token: str) -> bool:
    if token.startswith(("[%", "$")) or not token[:1].isalpha():
        return False
    parsed = parse_san(token)
    return bool(parsed.piece or parsed.promotion)


def _written_in(comment: str, language: str) -> bool:
    """Whether a move in *comment* uses a letter English does not have."""
    foreign = tuple(
        letter
        for piece, letter in PIECE_LETTERS.get(language, {}).items()
        if piece != "P" and letter and letter not in _ENGLISH_LETTERS
    )
    if not foreign:
        return False
    return any(
        token.startswith(foreign) or token.rstrip("+#!?").endswith(foreign)
        for token in chess_token_pattern(language).findall(comment)
    )
