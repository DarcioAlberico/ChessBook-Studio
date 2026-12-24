"""What is actually in this book?

Four inventories, from chessbook/SPEC.md section 8.2. Between them they answer
the questions an editor asks about a manuscript that a file listing cannot:

Games
    How many, by whom, how long, how heavily diagrammed. A chapter with four
    games and eleven diagrams and one with forty games and none are both
    plausible and only one of them is what was intended.

Diagrams
    Every position, where it is used, and what it costs. Vector diagrams are
    small individually and a book has hundreds; this is where a book that is
    unexpectedly forty megabytes explains itself.

Notation
    Which symbols and NAGs the book actually uses, and which language its
    piece letters are in. A book assembled from two sources shows up here as
    two languages before a reader finds it.

Symbols and fonts
    Which chess fonts are referenced, which are embedded, and which are
    neither -- the last being a book that renders on the machine it was made
    on and nowhere else.

The markup is read with the same helpers the validator uses, so the two agree
about what a move is. See ``sigil_chess.validate``.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import re
from collections import Counter
from collections.abc import Iterable
from dataclasses import dataclass, field
from typing import Any

from sigil_chess.validate import (
    _DIAGRAM_RE,
    _GAME_RE,
    _IMG_RE,
    _LINE_RE,
    _attributes,
    _font_usage,
    _moves_in,
    _notation_candidates,
    _resolve_path,
    _section_text,
    _text_of,
)

__all__ = ["BookReport", "DiagramRow", "GameRow", "build_report"]


@dataclass(frozen=True)
class GameRow:
    number: int
    bookpath: str
    white: str = ""
    black: str = ""
    result: str = ""
    event: str = ""
    eco: str = ""
    moves: int = 0
    diagrams: int = 0

    def to_dict(self) -> dict[str, Any]:
        return {
            "number": self.number, "bookpath": self.bookpath,
            "white": self.white, "black": self.black, "result": self.result,
            "event": self.event, "eco": self.eco,
            "moves": self.moves, "diagrams": self.diagrams,
        }


@dataclass(frozen=True)
class DiagramRow:
    fen: str
    href: str = ""
    mode: str = "svg"
    uses: int = 0
    bytes: int = 0
    used_in: tuple[str, ...] = ()

    def to_dict(self) -> dict[str, Any]:
        return {
            "fen": self.fen, "href": self.href, "mode": self.mode,
            "uses": self.uses, "bytes": self.bytes,
            "used_in": list(self.used_in),
        }


@dataclass
class BookReport:
    games: list[GameRow] = field(default_factory=list)
    diagrams: list[DiagramRow] = field(default_factory=list)
    #: ``[{"symbol": "!?", "nag": 5, "count": 12}]``, most used first.
    notation: list[dict[str, Any]] = field(default_factory=list)
    #: ``[{"family": ..., "embedded": bool, "href": ..., "used_in": [...]}]``
    fonts: list[dict[str, Any]] = field(default_factory=list)
    #: The piece-letter languages the moves are consistent with.
    notation_languages: list[str] = field(default_factory=list)

    @property
    def total_diagram_bytes(self) -> int:
        return sum(row.bytes for row in self.diagrams)

    def to_dict(self) -> dict[str, Any]:
        return {
            "games": [g.to_dict() for g in self.games],
            "diagrams": [d.to_dict() for d in self.diagrams],
            "notation": list(self.notation),
            "fonts": list(self.fonts),
            "notation_languages": list(self.notation_languages),
            "total_diagram_bytes": self.total_diagram_bytes,
        }


#: A NAG span as the markup contract writes it.
_NAG_RE = re.compile(
    r'<span\b(?P<attrs>[^>]*\bclass="[^"]*\bcb-nag\b[^"]*"[^>]*)>(?P<text>.*?)</span\s*>',
    re.S,
)

#: A field from the game header, by its class.
_HEADER_FIELD_RE = (
    r'<(?:span|p|time)\b[^>]*\bclass="[^"]*\b{0}\b[^"]*"[^>]*>(.*?)</(?:span|p|time)\s*>'
)


def build_report(
    documents: Iterable[dict[str, str]],
    *,
    files: Iterable[dict[str, Any]] = (),
    stylesheets: Iterable[dict[str, str]] = (),
) -> BookReport:
    """Inventory a book's chess.

    ``documents`` and ``stylesheets`` are ``{"bookpath", "text"}``. ``files``
    is ``{"bookpath", "bytes"}`` for everything the book carries, which is how
    a diagram's cost is known -- the size is a property of the file, and the
    document that uses it cannot say what it is.
    """
    sizes = {
        entry.get("bookpath", ""): int(entry.get("bytes") or 0)
        for entry in files
    }

    games: list[GameRow] = []
    #: FEN -> the file it is drawn from, and the documents that use it.
    diagram_uses: dict[str, dict[str, Any]] = {}
    nags: Counter[str] = Counter()
    language_sets: list[frozenset[str]] = []
    number = 0

    for document in documents:
        bookpath = document.get("bookpath") or ""
        text = document.get("text") or ""

        for match in _GAME_RE.finditer(text):
            number += 1
            games.append(
                _game_row(number, bookpath, _attributes(match.group("attrs")),
                          _section_text(text, match.end()))
            )

        for match in _DIAGRAM_RE.finditer(text):
            _record_diagram(diagram_uses, bookpath, match, sizes)

        for match in _NAG_RE.finditer(text):
            symbol = _text_of(match.group("text"))
            code = _attributes(match.group("attrs")).get("data-nag", "")
            nags[f"{symbol}\t{code}"] += 1

        for entry in _moves_in(text):
            candidates = _notation_candidates(entry.san)
            if candidates:
                language_sets.append(candidates)

    # Per sheet, so each `@font-face` url is resolved against the stylesheet
    # that wrote it. Resolving them all against nothing would leave every
    # `../Fonts/x.ttf` unmatched and report every embedded font as weightless.
    embedded: dict[str, str] = {}
    used_families: set[str] = set()
    for sheet in stylesheets:
        found, used = _font_usage([sheet])
        used_families |= used
        for family, href in found.items():
            embedded[family] = (
                _resolve_path(sheet.get("bookpath") or "", href) if href else ""
            )

    return BookReport(
        games=games,
        diagrams=_diagram_rows(diagram_uses),
        notation=_notation_rows(nags),
        fonts=_font_rows(embedded, used_families, sizes),
        notation_languages=_languages(language_sets),
    )


# --------------------------------------------------------------------------
# Games
# --------------------------------------------------------------------------


def _game_row(number: int, bookpath: str, attrs: dict[str, str],
              section: str) -> GameRow:
    return GameRow(
        number=number,
        bookpath=bookpath,
        white=_player(section, "cb-white"),
        black=_player(section, "cb-black"),
        result=attrs.get("data-result", "") or _header_field(section, "cb-result"),
        event=_header_field(section, "cb-event-name"),
        eco=attrs.get("data-eco", "") or _header_field(section, "cb-eco"),
        # Plies, halved: an editor counts moves, and a game of 84 plies is a
        # 42-move game in every book ever printed.
        moves=(_main_line_plies(section) + 1) // 2,
        diagrams=len(_DIAGRAM_RE.findall(section)),
    )


def _player(section: str, css_class: str) -> str:
    """The name on a player's line, which also carries the rating."""
    line = re.search(
        rf'<p\b[^>]*\bclass="[^"]*\b{css_class}\b[^"]*"[^>]*>(.*?)</p\s*>',
        section, re.S,
    )
    if not line:
        return _header_field(section, css_class)
    return _header_field(line.group(1), "cb-name") or _text_of(line.group(1))


def _main_line_plies(section: str) -> int:
    """Moves of the game itself, not of the variations printed with it."""
    lines = list(_LINE_RE.finditer(section))
    if not lines:
        return len(_moves_in(section))
    return sum(
        len(_moves_in(line.group("body")))
        for line in lines
        if "cb-mainline" in line.group("attrs")
    )


def _header_field(section: str, css_class: str) -> str:
    match = re.search(_HEADER_FIELD_RE.format(re.escape(css_class)), section, re.S)
    return _text_of(match.group(1)) if match else ""


# --------------------------------------------------------------------------
# Diagrams
# --------------------------------------------------------------------------


def _record_diagram(uses: dict[str, dict[str, Any]], bookpath: str,
                    match: re.Match[str], sizes: dict[str, int]) -> None:
    attrs = _attributes(match.group("attrs"))
    fen = attrs.get("data-fen", "")
    if not fen:
        return

    entry = uses.setdefault(
        fen,
        {"href": "", "mode": attrs.get("data-mode", "svg"),
         "uses": 0, "bytes": 0, "used_in": []},
    )
    entry["uses"] += 1
    if bookpath not in entry["used_in"]:
        entry["used_in"].append(bookpath)

    for img in _IMG_RE.finditer(match.group("body")):
        src = _attributes(img.group(1)).get("src", "")
        if not src:
            continue
        resolved = _resolve_path(bookpath, src)
        entry["href"] = resolved
        # Counted once, however many documents use it: a diagram in three
        # chapters is one file, and adding it up three times would make the
        # book look three times its size.
        entry["bytes"] = _size_of(resolved, sizes)


def _size_of(bookpath: str, sizes: dict[str, int]) -> int:
    if bookpath in sizes:
        return sizes[bookpath]
    tail = bookpath.lstrip("/")
    for known, size in sizes.items():
        if known.endswith("/" + tail) or known == tail:
            return size
    return 0


def _diagram_rows(uses: dict[str, dict[str, Any]]) -> list[DiagramRow]:
    rows = [
        DiagramRow(fen=fen, href=entry["href"], mode=entry["mode"],
                   uses=entry["uses"], bytes=entry["bytes"],
                   used_in=tuple(entry["used_in"]))
        for fen, entry in uses.items()
    ]
    # Biggest first: the report exists to explain a book's size, and the file
    # that explains it is at the top.
    rows.sort(key=lambda row: (-row.bytes, row.fen))
    return rows


# --------------------------------------------------------------------------
# Notation
# --------------------------------------------------------------------------


def _notation_rows(nags: Counter[str]) -> list[dict[str, Any]]:
    rows = []
    for key, count in nags.most_common():
        symbol, _, code = key.partition("\t")
        rows.append({
            "symbol": symbol,
            "nag": int(code) if code.isdigit() else None,
            "count": count,
        })
    return rows


def _languages(sets: list[frozenset[str]]) -> list[str]:
    """The languages every informative move is consistent with.

    Empty when no single language explains them all, which is the book mixing
    notations -- the same condition the validator warns about.
    """
    if not sets:
        return []
    surviving = set(sets[0])
    for candidates in sets[1:]:
        surviving &= candidates
    return sorted(surviving)


# --------------------------------------------------------------------------
# Fonts
# --------------------------------------------------------------------------


def _font_rows(embedded: dict[str, str], used: set[str],
               sizes: dict[str, int]) -> list[dict[str, Any]]:
    rows = []
    for family in sorted(used | set(embedded)):
        href = embedded.get(family, "")
        rows.append({
            "family": family,
            "embedded": family in embedded,
            "href": href,
            "bytes": _size_of(href, sizes) if href else 0,
            "used": family in used,
        })
    return rows
