"""Move notation: languages, figurines and formatting.

A book published in Portuguese prints ``Cf3``, not ``Nf3``. A book imported from
a German source arrives as ``Sf3``. Both must round-trip through the same
internal form, which is English SAN — the notation PGN itself mandates.

So this module owns two conversions:

* between English SAN and any supported language, for import and export;
* between letters and figurines (``♘f3``), for typesetting.

Squares, capture marks, check marks and castling are language-independent in
every notation this module supports; only the piece letters change. Dutch is the
exception worth knowing about: it has no pawn letter at all, which is harmless
because SAN never writes one.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import re
from dataclasses import dataclass
from typing import Any

from sigil_chess.core.nag import split_suffix

__all__ = [
    "DEFAULT_LANGUAGE",
    "FIGURINES",
    "PIECE_LETTERS",
    "PieceNames",
    "SanToken",
    "detect_language",
    "figurine_letters",
    "language_names",
    "to_english",
    "to_figurine",
    "translate_san",
]

DEFAULT_LANGUAGE = "en"

#: Piece letters by language, keyed K/Q/R/B/N/P in English order.
PIECE_LETTERS: dict[str, dict[str, str]] = {
    "en": {"K": "K", "Q": "Q", "R": "R", "B": "B", "N": "N", "P": "P"},
    "pt": {"K": "R", "Q": "D", "R": "T", "B": "B", "N": "C", "P": "P"},
    "es": {"K": "R", "Q": "D", "R": "T", "B": "A", "N": "C", "P": "P"},
    "de": {"K": "K", "Q": "D", "R": "T", "B": "L", "N": "S", "P": "B"},
    "fr": {"K": "R", "Q": "D", "R": "T", "B": "F", "N": "C", "P": "P"},
    "it": {"K": "R", "Q": "D", "R": "T", "B": "A", "N": "C", "P": "P"},
    "nl": {"K": "K", "Q": "D", "R": "T", "B": "L", "N": "P", "P": ""},
    "pl": {"K": "K", "Q": "H", "R": "W", "B": "G", "N": "S", "P": "P"},
    "ru": {"K": "Кр", "Q": "Ф", "R": "Л", "B": "С", "N": "К", "P": "П"},
    "cs": {"K": "K", "Q": "D", "R": "V", "B": "S", "N": "J", "P": "P"},
    "da": {"K": "K", "Q": "D", "R": "T", "B": "L", "N": "S", "P": "B"},
    "sv": {"K": "K", "Q": "D", "R": "T", "B": "L", "N": "S", "P": "B"},
    "hu": {"K": "K", "Q": "V", "R": "B", "B": "F", "N": "H", "P": "G"},
    "ro": {"K": "R", "Q": "D", "R": "T", "B": "N", "N": "C", "P": "P"},
    "fi": {"K": "K", "Q": "D", "R": "T", "B": "L", "N": "R", "P": "P"},
}

#: Unicode chess figurines. White glyphs are the convention in print: a book
#: sets both sides' moves with the same outline symbol, not filled for Black.
FIGURINES: dict[str, str] = {
    "K": "♔",
    "Q": "♕",
    "R": "♖",
    "B": "♗",
    "N": "♘",
    "P": "♙",
}

def figurine_letters(language: str = DEFAULT_LANGUAGE) -> dict[str, str]:
    """The letters *language* writes pieces with, keyed by the letter.

    The inverse of one row of :data:`PIECE_LETTERS`, for building a figurine
    font whose cmap is addressed by the letters the book actually prints. Two
    rows cannot be inverted and are dropped rather than guessed at:

    * Russian writes the king ``Кр``, two characters. A cmap entry addresses
      one, and mapping ``К`` alone would draw a king wherever a knight is meant
      — Russian writes the knight ``К``.
    * Dutch has no letter for the pawn at all.

    A language that drops an entry simply keeps that piece as a letter in the
    figurine text, which is what a reader of that language expects to see
    anyway.
    """
    letters: dict[str, str] = {}
    for piece, letter in PIECE_LETTERS.get(language, PIECE_LETTERS[DEFAULT_LANGUAGE]).items():
        if len(letter) != 1:
            continue
        letters.setdefault(letter, piece)
    return letters


#: Human-readable language names, for the notation settings dialog.
_LANGUAGE_NAMES = {
    "en": "English",
    "pt": "Português",
    "es": "Español",
    "de": "Deutsch",
    "fr": "Français",
    "it": "Italiano",
    "nl": "Nederlands",
    "pl": "Polski",
    "ru": "Русский",
    "cs": "Čeština",
    "da": "Dansk",
    "sv": "Svenska",
    "hu": "Magyar",
    "ro": "Română",
    "fi": "Suomi",
}

_CASTLE_RE = re.compile(r"^(?:O-O-O|O-O|0-0-0|0-0)")
_NULL_MOVES = {"--", "Z0", "@@@@", "0000"}

#: Cyrillic characters that look like the Latin ones used for files and
#: captures. Russian sources and OCR output mix them freely, and a book that
#: silently keeps them produces squares no reader can search for.
_HOMOGLYPHS = str.maketrans({"а": "a", "е": "e", "с": "c", "х": "x", "у": "y"})


@dataclass(frozen=True)
class PieceNames:
    """The piece letters of one language."""

    language: str
    letters: dict[str, str]

    @property
    def display_name(self) -> str:
        return _LANGUAGE_NAMES.get(self.language, self.language)

    def to_dict(self) -> dict[str, Any]:
        return {
            "language": self.language,
            "display_name": self.display_name,
            "letters": dict(self.letters),
        }


@dataclass(frozen=True)
class SanToken:
    """A SAN move broken into the parts a typesetter cares about.

    ``piece`` is the English letter (or ``""`` for a pawn move or castling), so
    the layout engine can wrap it in a figurine span without re-parsing.
    """

    piece: str
    body: str
    check: str
    nags: list[int]
    castling: str = ""
    promotion: str = ""
    is_null: bool = False

    @property
    def is_castling(self) -> bool:
        return bool(self.castling)

    @property
    def is_promotion(self) -> bool:
        return bool(self.promotion)

    def render(self, language: str = DEFAULT_LANGUAGE, *, figurine: bool = False) -> str:
        if self.is_null:
            return self.body
        if self.castling:
            return self.castling + self.check

        tail = ""
        if self.promotion:
            glyph = (
                FIGURINES[self.promotion]
                if figurine
                else _letters_for(language)[self.promotion]
            )
            tail = f"={glyph}"

        if not self.piece:
            return self.body + tail + self.check
        head = FIGURINES[self.piece] if figurine else _letters_for(language)[self.piece]
        return head + self.body + tail + self.check


def language_names() -> dict[str, str]:
    """Supported language codes mapped to their display names."""
    return dict(_LANGUAGE_NAMES)


def parse_san(san: str, *, language: str = DEFAULT_LANGUAGE) -> SanToken:
    """Break a SAN token written in *language* into its parts.

    Trailing ``!``/``?`` annotations are stripped into ``nags``; check and mate
    marks are kept in ``check`` because they belong to the move.
    """
    text = (san or "").strip()
    body, nags = split_suffix(text)

    if body in _NULL_MOVES:
        return SanToken(piece="", body=body, check="", nags=nags, is_null=True)

    check = ""
    while body.endswith(("+", "#")):
        check = body[-1] + check
        body = body[:-1]

    castle = _CASTLE_RE.match(body)
    if castle:
        normalized = castle.group().replace("0", "O")
        return SanToken(piece="", body="", check=check, nags=nags, castling=normalized)

    piece = _match_piece_letter(body, language)
    if piece:
        prefix = _letters_for(language).get(piece, "")
        body = body[len(prefix) :] if body.startswith(prefix) else body[1:]

    body, promotion = _split_promotion(body, language)
    body = body.translate(_HOMOGLYPHS)
    return SanToken(
        piece=piece, body=body, check=check, nags=nags, promotion=promotion
    )


def translate_san(
    san: str,
    *,
    source: str = DEFAULT_LANGUAGE,
    target: str = DEFAULT_LANGUAGE,
    figurine: bool = False,
    castling: str = "O-O",
) -> str:
    """Rewrite one SAN token from *source* language into *target*.

    ``castling`` picks the house style for castling: ``"O-O"`` (letter O, the
    PGN standard and what most publishers set) or ``"0-0"`` (digit zero).
    """
    token = parse_san(san, language=source)
    rendered = token.render(target, figurine=figurine)
    if token.is_castling and castling.startswith("0"):
        rendered = rendered.replace("O", "0")
    return rendered


def to_english(san: str, *, source: str) -> str:
    """Convert a SAN token from *source* language into English SAN.

    This is the import path: everything is stored in English internally so that
    ``python-chess`` can validate it and PGN export stays standard-compliant.
    """
    return translate_san(san, source=source, target=DEFAULT_LANGUAGE)


def to_figurine(san: str, *, source: str = DEFAULT_LANGUAGE) -> str:
    """Convert a SAN token into figurine notation."""
    return translate_san(san, source=source, target=source, figurine=True)


def detect_language(tokens: list[str] | tuple[str, ...]) -> str:
    """Guess which language a run of SAN tokens is written in.

    Scores each language by how many tokens it can account for, and prefers
    English on a tie because that is what PGN specifies. Returns ``"en"`` when
    the sample carries no piece moves to judge by.
    """
    letters_seen: set[str] = set()
    for raw in tokens:
        body, _ = split_suffix((raw or "").strip())
        if not body or body in _NULL_MOVES or _CASTLE_RE.match(body):
            continue
        head = _leading_letters(body)
        if head:
            letters_seen.add(head)

    if not letters_seen:
        return DEFAULT_LANGUAGE

    best = DEFAULT_LANGUAGE
    best_score = -1
    for code in [DEFAULT_LANGUAGE, *(c for c in PIECE_LETTERS if c != DEFAULT_LANGUAGE)]:
        vocabulary = {v for k, v in PIECE_LETTERS[code].items() if k != "P" and v}
        score = sum(1 for letter in letters_seen if letter in vocabulary)
        # A language that explains nothing beyond what English does is no better.
        if score > best_score:
            best, best_score = code, score
    return best


# --------------------------------------------------------------------------
# Helpers
# --------------------------------------------------------------------------


def _letters_for(language: str) -> dict[str, str]:
    return PIECE_LETTERS.get(language, PIECE_LETTERS[DEFAULT_LANGUAGE])


def _match_piece_letter(body: str, language: str) -> str:
    """Return the English piece key that *body* starts with, or ``""``.

    Longest match wins, so Russian ``Кр`` (king) is not read as ``К`` (knight).
    """
    letters = _letters_for(language)
    candidates = sorted(
        ((key, value) for key, value in letters.items() if key != "P" and value),
        key=lambda item: -len(item[1]),
    )
    for key, value in candidates:
        if body.startswith(value):
            return key
    # Figurines may arrive from a previously typeset source.
    for key, glyph in FIGURINES.items():
        if key != "P" and body.startswith(glyph):
            return key
    return ""


def _split_promotion(body: str, language: str) -> tuple[str, str]:
    """Peel a promotion off the end of a SAN body.

    Handles the three spellings in circulation — ``e8=Q``, ``e8/Q`` and bare
    ``e8Q`` — and returns ``(body_without_promotion, english_piece_key)``. The
    character before the promotion must be a rank digit, which keeps
    disambiguation like ``Nbd7`` from being mistaken for one.
    """
    letters = _letters_for(language)
    candidates = sorted(
        ((key, value) for key, value in letters.items() if key != "P" and value),
        key=lambda item: -len(item[1]),
    )
    glyphs = [(key, glyph) for key, glyph in FIGURINES.items() if key != "P"]

    for separator in ("=", "/", ""):
        for key, value in [*candidates, *glyphs]:
            token = separator + value
            head = body[: -len(token)]
            if body.endswith(token) and head and head[-1].isdigit():
                return head, key
    return body, ""


def _leading_letters(body: str) -> str:
    """Return the non-file letters at the front of a SAN body.

    ``"Nf3"`` gives ``"N"``; ``"Кре2"`` gives ``"Кр"``; ``"exd5"`` gives ``""``
    because a lowercase file letter is a pawn move, not a piece.
    """
    head = ""
    for char in body:
        if char.isalpha() and (char.isupper() or not ("a" <= char <= "h")):
            head += char
        else:
            break
    return head
