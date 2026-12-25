"""Reading a font's character map with fontTools, to check the core against.

The core cuts fonts down with code of its own. The tests compare what a glyph
draws before and after, and for "before" they need a reader that is not the one
under test and that survives the damaged maps two of the fonts carry.
"""

from __future__ import annotations

import struct

#: Where a cmap subtable keeps its own byte length, by format.
_CMAP_LENGTH_FIELD = {
    0: (">H", 2), 2: (">H", 2), 4: (">H", 2), 6: (">H", 2),
    8: (">L", 4), 10: (">L", 4), 12: (">L", 4), 13: (">L", 4),
    14: (">L", 2),
}


def cmap_subtables(font) -> list | None:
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
