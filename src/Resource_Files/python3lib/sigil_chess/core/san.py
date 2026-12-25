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

from dataclasses import asdict, dataclass

from sigil_chess._core import call

#: Piece letters by language, keyed K/Q/R/B/N/P in English order.
PIECE_LETTERS: dict[str, dict[str, str]] = call("core.piece_letters")

#: Unicode chess figurines. White glyphs are the convention in print: a book
#: sets both sides' moves with the same outline symbol, not filled for Black.
FIGURINES: dict[str, str] = call("core.figurines")

__all__ = [
    "DEFAULT_LANGUAGE",
    "FIGURINES",
    "PIECE_LETTERS",
    "SanToken",
    "detect_language",
    "figurine_letters",
    "to_english",
    "to_figurine",
    "translate_san",
]


DEFAULT_LANGUAGE = "en"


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
    return call("core.figurine_letters", {"language": language})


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

    def render(self, language: str = DEFAULT_LANGUAGE, *, figurine: bool = False) -> str:
        return call(
            "core.render_san", {"token": asdict(self), "language": language, "figurine": figurine}
        )


def parse_san(san: str, *, language: str = DEFAULT_LANGUAGE) -> SanToken:
    """Break a SAN token written in *language* into its parts.

    Trailing ``!``/``?`` annotations are stripped into ``nags``; check and mate
    marks are kept in ``check`` because they belong to the move.
    """
    return SanToken(**call("core.parse_san", {"text": san, "language": language}))


def translate_san(
    san: str,
    *,
    source: str = DEFAULT_LANGUAGE,
    target: str = DEFAULT_LANGUAGE,
    figurine: bool = False,
    castling: str = "O-O",
) -> str:
    """Rewrite one SAN token from *source* language into *target*.

    Trailing ``!``/``?`` marks are carried over unchanged.

    ``castling`` picks the house style for castling: ``"O-O"`` (letter O, the
    PGN standard and what most publishers set) or ``"0-0"`` (digit zero).
    """
    return call(
        "core.translate_san",
        {
            "text": san,
            "source": source,
            "target": target,
            "figurine": figurine,
            "castling": castling,
        },
    )


def to_english(san: str, *, source: str) -> str:
    """Convert a SAN token from *source* language into English SAN.

    This is the import path: everything is stored in English internally so that
    ``python-chess`` can validate it and PGN export stays standard-compliant.
    """
    return translate_san(san, source=source, target="en")


def to_figurine(san: str, *, source: str = DEFAULT_LANGUAGE) -> str:
    """Convert a SAN token into figurine notation."""
    return translate_san(san, source=source, target="en", figurine=True)


def detect_language(tokens: list[str] | tuple[str, ...]) -> str:
    """Guess which language a run of SAN tokens is written in.

    Scores each language by how many tokens it can account for, and prefers
    English on a tie because that is what PGN specifies. Returns ``"en"`` when
    the sample carries no piece moves to judge by.
    """
    return call("core.detect_language", {"tokens": tokens})
