"""Cutting a chess font down to what a book actually uses.

A diagram font carries about a hundred glyphs and a book's diagrams need
roughly forty of them, so the font is subset before it is embedded. Measured
across the seventeen shipped profiles, comparing both fonts as the EPUB
delivers them — deflated inside the container — that is a **32-67% saving**,
around 53% typical. See ``chessbook/tools/font_benchmark.py``.

The 70-90% figure quoted for text fonts does not apply here and cannot be
reached: a text font keeps sixty glyphs out of three thousand, while a diagram
font keeps forty out of a hundred — and the forty kept are the board glyphs,
which carry nearly all the outline weight, while the ones discarded are ASCII
letters, which are cheap. Subsetting to the bare twenty-six square characters,
fewer than any real diagram uses, still only reaches 55% typical and 69% at
best.

WOFF was measured and rejected: it is a zlib-compressed sfnt, so inside the
EPUB's own zip it saves nothing and pays for its wrapper — 3% *worse* than the
plain font the container compresses itself.

The awkward part is the symbol cmap. Older chess fonts map their glyphs at
U+F020 rather than U+0020, so a subsetter told to keep "the letter p" keeps
nothing. The character set is translated into the font's own address space
first, and the resulting font is re-tagged so a browser can address it with
plain characters.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from dataclasses import dataclass
from pathlib import Path

from sigil_chess._core import call
from sigil_chess.render.fontprofile import FontProfile

__all__ = [
    "EmbeddedFont",
    "figurine_font",
    "find_font_file",
    "profile_character_set",
    "subset_font",
]


SYMBOL_OFFSET = 0xF000


@dataclass
class EmbeddedFont:
    """A subset font ready to go into a book."""

    data: bytes
    family: str
    basename: str
    characters: str
    original_bytes: int

    @property
    def size(self) -> int:
        return len(self.data)

    @property
    def saving(self) -> float:
        if not self.original_bytes:
            return 0.0
        return 1.0 - self.size / self.original_bytes

    @property
    def media_type(self) -> str:
        return "font/otf" if self.basename.lower().endswith(".otf") else "font/ttf"


def find_font_file(profile: FontProfile, extra_dirs: list[str] | None = None) -> Path | None:
    """Locate the font a profile describes, on this machine."""
    found = call(
        "render.find_font_file", {"profile": profile, "extra_dirs": extra_dirs or []}
    )
    return Path(found) if found else None


def profile_character_set(profile: FontProfile, *, border: str = "") -> str:
    """Every character a diagram in this profile can need.

    All twenty-six square characters are kept even when a particular position
    does not use them, so one subset serves the whole book: a book with fifty
    diagrams should embed one font, not fifty.
    """
    return call("render.profile_character_set", {"profile": profile, "border": border})


def subset_font(
    path: Path,
    characters: str,
    *,
    symbol_encoded: bool,
    family: str = "",
) -> EmbeddedFont:
    """Subset the font at *path* down to *characters*.

    Raises :class:`ValueError` when nothing could be kept, which means the
    character set and the font's encoding disagree — embedding the result would
    ship a font that renders blanks.
    """
    return EmbeddedFont(
        **call(
            "render.subset_font",
            {
                "path": path,
                "characters": characters,
                "symbol_encoded": symbol_encoded,
                "family": family,
            },
        )
    )


def figurine_font(
    profile: FontProfile,
    path: Path,
    letters: dict[str, str],
    *,
    family: str = "",
) -> EmbeddedFont:
    """A font in which the notation's own letters draw pieces.

    Informator-style figurine notation prints ``♘f3`` with a chess font rather
    than the Unicode figurine. The obvious way to do that is to put the font's
    own knight character into the text — and it wrecks the book. The character
    that draws a knight in Chess Merida is a lowercase ``n``; the text layer
    then reads ``nf3``, so searching the book for ``Nf3`` finds nothing,
    copying a line out pastes gibberish, and a screen reader says "en eff
    three". A book is not only its rendering.

    So the letter stays and the *font* moves: the subset is re-addressed so
    that ``N`` reaches the knight glyph. Everything that reads the document as
    text still sees ``Nf3``; only the renderer sees a horse. This is the same
    cmap rebuild the diagram path already does, pointed at different glyphs.

    *letters* maps the character as the book's notation writes it to the
    English piece key — ``{"C": "N", ...}`` for Portuguese, where ``C`` is the
    cavalo. It is built per notation language because the letters collide:
    ``R`` is a rook in English and a rei in Portuguese, and a font that mapped
    both would have to pick one and be wrong in the other book.

    The glyphs used are the pieces as they sit on a *light* square, which in
    every profile shipped is a square with no ink of its own — so what lands in
    the line of text is the piece alone, with no board behind it.
    """
    return EmbeddedFont(
        **call(
            "render.figurine_font",
            {"profile": profile, "path": path, "letters": letters, "family": family},
        )
    )
