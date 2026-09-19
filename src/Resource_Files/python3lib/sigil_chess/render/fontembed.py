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

import io
import struct
from dataclasses import dataclass
from pathlib import Path

from sigil_chess.render.fontprofile import FontProfile

__all__ = [
    "EmbeddedFont",
    "figurine_font",
    "find_font_file",
    "profile_character_set",
    "subset_font",
]

SYMBOL_OFFSET = 0xF000

#: Where installed fonts live, per platform.
FONT_DIRS = (
    "%LOCALAPPDATA%\\Microsoft\\Windows\\Fonts",
    "%WINDIR%\\Fonts",
    "/usr/share/fonts",
    "/usr/local/share/fonts",
    "/Library/Fonts",
    "/System/Library/Fonts",
    "~/.fonts",
    "~/Library/Fonts",
)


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
    import os

    if not profile.source_file:
        return None
    for directory in list(extra_dirs or []) + list(FONT_DIRS):
        base = Path(os.path.expandvars(os.path.expanduser(directory)))
        candidate = base / profile.source_file
        if candidate.is_file():
            return candidate
        if base.is_dir():
            for found in base.rglob(profile.source_file):
                return found
    return None


def profile_character_set(profile: FontProfile, *, border: str = "") -> str:
    """Every character a diagram in this profile can need.

    All twenty-six square characters are kept even when a particular position
    does not use them, so one subset serves the whole book: a book with fifty
    diagrams should embed one font, not fifty.
    """
    used: set[str] = set()
    for shade in ("light", "dark"):
        used.update(profile.squares.get(shade, {}).values())

    styles = [border] if border and border in profile.borders else list(profile.borders)
    for style in styles:
        used.update(profile.borders[style].values())

    return "".join(sorted(used))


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
    from fontTools import subset
    from fontTools.ttLib import TTFont

    original = path.read_bytes()
    font = TTFont(io.BytesIO(original), fontNumber=0, ignoreDecompileErrors=True)

    wanted = {ord(c) for c in characters}
    if symbol_encoded:
        wanted = {SYMBOL_OFFSET + code for code in wanted}

    subtables = _cmap_subtables(font)
    if subtables is None:
        raise ValueError(
            f"{path.name} has no readable character map; every cmap subtable in "
            "it is malformed, so there is no way to tell which glyph draws which "
            "square"
        )

    # Resolve to glyph names rather than handing the subsetter code points.
    # fontTools picks a "best" cmap to look them up in, and for a symbol-encoded
    # font that choice comes back empty -- the subset then keeps nothing but
    # .notdef and the book embeds a font full of blanks.
    #
    # The plain-character mapping is captured here, before subsetting, because
    # populating by glyph name makes the subsetter discard the cmap entirely.
    # It is rebuilt afterwards so CSS can address the font with ordinary text.
    plain_map: dict[int, str] = {}
    for table in subtables:
        for code, name in table.cmap.items():
            if code in wanted:
                plain = code - SYMBOL_OFFSET if symbol_encoded else code
                plain_map.setdefault(plain, name)

    if not plain_map:
        raise ValueError(
            f"{path.name} has none of the {len(wanted)} characters the profile "
            "asks for; the profile and the font disagree about encoding"
        )

    return _emit(font, path, original, subtables, plain_map, characters, family)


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
    from fontTools.ttLib import TTFont

    original = path.read_bytes()
    font = TTFont(io.BytesIO(original), fontNumber=0, ignoreDecompileErrors=True)

    subtables = _cmap_subtables(font)
    if subtables is None:
        raise ValueError(
            f"{path.name} has no readable character map, so its pieces cannot "
            "be addressed"
        )

    by_code: dict[int, str] = {}
    for table in subtables:
        for code, name in table.cmap.items():
            by_code.setdefault(code, name)

    light = profile.squares.get("light", {})
    plain_map: dict[int, str] = {}
    for letter, piece in letters.items():
        square_char = light.get(piece)
        if not square_char:
            continue
        code = ord(square_char)
        if profile.symbol_encoded:
            code += SYMBOL_OFFSET
        name = by_code.get(code)
        if name:
            plain_map[ord(letter)] = name

    if not plain_map:
        raise ValueError(
            f"{path.name} has none of the piece glyphs {profile.identifier} "
            "describes, so no figurine font can be built from it"
        )

    return _emit(
        font, path, original, subtables, plain_map,
        "".join(sorted(letters)), family,
    )


def _emit(
    font,
    path: Path,
    original: bytes,
    subtables: list,
    plain_map: dict[int, str],
    characters: str,
    family: str,
) -> EmbeddedFont:
    """Subset *font* to the glyphs *plain_map* names and re-address it."""
    from fontTools import subset

    # Hand the subsetter a cmap it can work with. When the salvage path was
    # used the font still holds the undecodable original, and the subsetter
    # would carry those raw bytes through into the output.
    _install_cmap(font, subtables)

    options = subset.Options()
    options.desubroutinize = True
    options.recalc_bounds = True
    options.drop_tables += ["DSIG"]
    options.name_IDs = ["*"]
    options.notdef_outline = True
    options.layout_features = []
    # TrueType hinting instructions live inside `glyf` and are the single
    # largest thing that can be dropped without changing a shape: up to twelve
    # points of saving on the fonts that carry them. They tune stem alignment
    # on a pixel grid at text sizes; a diagram glyph is set at roughly 2em and
    # e-readers grey-scale antialias rather than following instructions, so
    # nothing here is being rendered the way hinting exists to protect.
    options.hinting = False

    subsetter = subset.Subsetter(options=options)
    subsetter.populate(glyphs=sorted(set(plain_map.values())))
    subsetter.subset(font)

    _rebuild_cmap(font, plain_map)

    buffer = io.BytesIO()
    font.save(buffer)
    font.close()

    return EmbeddedFont(
        data=buffer.getvalue(),
        family=family or path.stem,
        basename=path.name,
        characters=characters,
        original_bytes=len(original),
    )


#: Where a cmap subtable keeps its own byte length, by format.
_CMAP_LENGTH_FIELD = {
    0: (">H", 2), 2: (">H", 2), 4: (">H", 2), 6: (">H", 2),
    8: (">L", 4), 10: (">L", 4), 12: (">L", 4), 13: (">L", 4),
    14: (">L", 2),
}


def _cmap_subtables(font) -> list | None:
    """Every cmap subtable of *font* that can actually be read.

    fontTools decompiles the character map as a unit, so **one** malformed
    subtable costs the whole table: the font arrives as an opaque blob and the
    caller cannot tell which glyph draws which square. Two of the seventeen
    shipped profiles are fonts like that — a Windows format-4 subtable whose
    declared length overruns the bytes present — and both carry a perfectly
    good Macintosh format-0 subtable next to it that says the same thing.

    So each subtable is decoded on its own and the broken ones are skipped.
    Returns ``None`` when nothing survives, which is the case where the font
    genuinely cannot be used.
    """
    from fontTools.ttLib.tables._c_m_a_p import CmapSubtable

    readable = getattr(font["cmap"], "tables", None)
    if readable is not None:
        return [t for t in readable if getattr(t, "cmap", None)]

    data = font.reader["cmap"]
    try:
        _, count = struct.unpack(">HH", data[:4])
    except struct.error:  # pragma: no cover - a cmap too short to have a header
        return None

    salvaged = []
    for index in range(count):
        record = data[4 + index * 8 : 12 + index * 8]
        if len(record) < 8:
            break
        platform_id, encoding_id, offset = struct.unpack(">HHL", record)
        if offset + 4 > len(data):
            continue
        (fmt,) = struct.unpack(">H", data[offset : offset + 2])
        field = _CMAP_LENGTH_FIELD.get(fmt)
        if field is None:
            continue
        code, at = field
        (length,) = struct.unpack(code, data[offset + at : offset + at + struct.calcsize(code)])
        if not length or offset + length > len(data):
            continue
        table = CmapSubtable.newSubtable(fmt)
        table.platformID, table.platEncID = platform_id, encoding_id
        try:
            table.decompileHeader(data[offset : offset + length], font)
        except Exception:
            continue  # this subtable is the broken one; another may not be
        if getattr(table, "cmap", None):
            salvaged.append(table)

    return salvaged or None


def _install_cmap(font, subtables: list) -> None:
    """Replace the font's character map with *subtables*.

    Assigning onto the existing table is not enough when it arrived as an
    undecodable blob: that object compiles back to the raw bytes it was read
    from, so the damage would be written straight into the embedded font.
    """
    from fontTools.ttLib import newTable

    cmap = newTable("cmap")
    cmap.tableVersion = 0
    cmap.tables = subtables
    font["cmap"] = cmap


def _rebuild_cmap(font, plain_map: dict[int, str]) -> None:
    """Give the subset font a Unicode cmap addressed by plain characters.

    Two standard subtables are written: a Windows BMP table, which is what
    browsers read, and a platform-independent Unicode one for readers that
    prefer it. Both point at the same glyphs.
    """
    from fontTools.ttLib.tables._c_m_a_p import CmapSubtable

    surviving = set(font.getGlyphOrder())
    mapping = {
        code: name for code, name in plain_map.items() if name in surviving
    }
    if not mapping:  # pragma: no cover - would mean subsetting kept nothing
        return

    tables = []
    for platform_id, encoding_id in ((3, 1), (0, 3)):
        table = CmapSubtable.newSubtable(4)
        table.platformID = platform_id
        table.platEncID = encoding_id
        table.language = 0
        table.cmap = dict(mapping)
        tables.append(table)

    _install_cmap(font, tables)
