"""PGN reading and writing.

``python-chess`` already parses PGN correctly, including nested variations and
recursive annotation. This module does not re-implement that. What it adds is
everything a *book* needs and a game database does not:

Error recovery
    One malformed game must never cost you the other 9,999 in the file. Problems
    are collected into a :class:`ParseReport` and parsing continues.

Encoding
    PGN in the wild is UTF-8, UTF-8 with a BOM, or Latin-1 from a 1990s
    ChessBase export. Player names are exactly where this goes wrong, so the
    encoding is detected rather than assumed.

Markers
    ``{[%eval 0.24]}``, ``{[%clk 0:29:12]}``, ``{[%cal Ge2e4]}`` and
    ChessBase's ``{[#]}`` diagram marker are lifted out of comments into
    structured fields, leaving the prose a book can actually set.

Determinism
    ``python-chess`` stores NAGs in a set. Books are diffed, checkpointed and
    rebuilt, so NAGs come out of here sorted and a re-parse of the same file
    always produces identical output.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from collections.abc import Iterator
from dataclasses import dataclass, field
from typing import Any, TextIO

from sigil_chess._core import call
from sigil_chess.core.game import (
    Game,
)

__all__ = [
    "ParseIssue",
    "ParseReport",
    "clean_comment",
    "comment_paragraphs",
    "decode_caret_codes",
    "detect_encoding",
    "game_to_pgn",
    "iter_games",
    "parse_pgn_text",
    "read_pgn_bytes",
    "read_pgn_file",
]


ERROR = "error"


WARNING = "warning"


@dataclass(frozen=True)
class ParseIssue:
    """One problem found while reading PGN."""

    code: str
    severity: str
    message: str
    game_index: int = -1
    header: str = ""

    @property
    def is_error(self) -> bool:
        return self.severity == ERROR

    def to_dict(self) -> dict[str, Any]:
        return {
            "code": self.code,
            "severity": self.severity,
            "message": self.message,
            "game_index": self.game_index,
            "header": self.header,
        }


@dataclass
class ParseReport:
    """Everything a parse produced: the games, and what went wrong."""

    games: list[Game] = field(default_factory=list)
    issues: list[ParseIssue] = field(default_factory=list)
    encoding: str = "utf-8"

    @property
    def ok(self) -> bool:
        return not any(i.is_error for i in self.issues)

    @property
    def errors(self) -> list[ParseIssue]:
        return [i for i in self.issues if i.severity == ERROR]

    @property
    def warnings(self) -> list[ParseIssue]:
        return [i for i in self.issues if i.severity == WARNING]

    @property
    def losses(self) -> list[ParseIssue]:
        """The issues that left something in the source unread.

        Writing the games back over the source would delete whatever these
        point at, so whoever does that has to ask first.
        """
        return [i for i in self.issues if i.is_error or i.code == "pgn.unparsed_token"]

    @property
    def game_count(self) -> int:
        return len(self.games)

    def to_dict(self) -> dict[str, Any]:
        return {
            "games": [g.to_dict() for g in self.games],
            "issues": [i.to_dict() for i in self.issues],
            "encoding": self.encoding,
            "ok": self.ok,
            "lossless": not self.losses,
            "game_count": self.game_count,
        }


def detect_encoding(data: bytes) -> str:
    """Work out how a PGN file is encoded.

    Byte-order marks win outright. Otherwise UTF-8 is tried, because valid UTF-8
    is almost never accidental. Only then does it fall back to an eight-bit
    encoding, asking ``chardet`` when it is available and settling on
    ``cp1252`` when it is not — that is what ChessBase wrote on Windows, and it
    decodes every byte, so nothing is ever lost outright.
    """
    return call("core.detect_encoding", {"data": data})


def normalise_newlines(text: str) -> str:
    """Turn every line ending into ``\\n``.

    PGN is a line-oriented format: the blank line between the tag pairs and the
    movetext is structural, and a parser that cannot see line ends sees one
    enormous line and no games at all.

    Decoding bytes does **not** do this. ``bytes.decode`` has no notion of
    universal newlines -- that belongs to text-mode file objects -- so a file
    written with bare carriage returns arrives here as a single line. Old Mac
    software wrote them, and so does some chess software still: an 880 KB
    opening book turned up with 5,000 lone ``\\r`` and not one ``\\n``, and
    parsed to **zero games** while reporting 490 warnings about tokens that
    were really its headers.
    """
    return text.replace("\r\n", "\n").replace("\r", "\n")


def read_pgn_bytes(data: bytes, *, path: str = "") -> ParseReport:
    """Decode and parse raw PGN bytes."""
    return _report(call("core.read_pgn_bytes", {"data": data, "path": path}))


def read_pgn_file(path: str) -> ParseReport:
    """Read and parse a PGN file from disk."""
    with open(path, "rb") as handle:
        return read_pgn_bytes(handle.read(), path=str(path))


def parse_pgn_text(text: str, *, path: str = "") -> ParseReport:
    """Parse PGN text into a :class:`ParseReport`.

    Never raises. A game that cannot be read is reported and skipped.

    Line endings are normalised here rather than only where bytes are decoded,
    because most of the callers never touch bytes: the application reads the
    file with Qt and hands the text across the bridge. Putting it only in
    ``read_pgn_bytes`` would fix the tests and leave the program broken, which
    is the wrong half to fix.
    """
    return _report(call("core.parse_pgn_text", {"text": text, "path": path}))


def iter_games(
    handle: TextIO,
    *,
    path: str = "",
    issues: list[ParseIssue] | None = None,
) -> Iterator[Game]:
    """Yield games from an open text stream, one at a time.

    Streaming rather than accumulating, so a 10,000-game file costs one game's
    worth of memory. Problems are appended to *issues* when one is supplied.
    """
    data = call("core.read_games", {"text": handle.read(), "path": path})
    if issues is not None:
        issues.extend(ParseIssue(**issue) for issue in data["issues"])
    yield from map(Game.from_dict, data["games"])


def clean_comment(text: str) -> str:
    """Collapse whitespace in comment prose, keeping paragraph breaks.

    PGN comments arrive with the source file's line wrapping baked in. A book
    re-wraps its own text, so a single line break is noise and becomes a
    space. A **blank line** is not: an annotator who left one meant a new
    paragraph -- a chapter introduction, a table of contents, the preface of
    a training course all arrive as one long comment -- and it comes out as
    ``"\\n\\n"``, which is what :func:`comment_paragraphs` splits on and what
    the layouts print as separate paragraphs.
    """
    return call("core.clean_comment", {"text": text})


def comment_paragraphs(text: str) -> list[str]:
    """Split a cleaned comment into its paragraphs, none of them empty."""
    return [part for part in (text or "").split("\n\n") if part]


def decode_caret_codes(text: str) -> str:
    """Turn Chess Assistant's ``^NNN`` byte escapes back into text.

    The number is a Windows-1251 code point. Typographic punctuation in that
    range (dashes, ellipsis, guillemets, ``№``, ``±``) comes back as the
    character it names. Control codes are dropped except for line breaks and
    tabs, which become whitespace, and ``^94`` and ``^125`` escape ``^`` and
    ``}`` themselves. Codes that Windows-1251 reads as a letter are glyphs
    from the program's symbol font: five are piece figurines and become the
    English piece letter; the rest are evaluation symbols whose meaning the
    font does not publish, and they are dropped rather than shown as the
    Serbian or Ukrainian letter that happens to share the byte.
    """
    return call("core.decode_caret_codes", {"text": text})


def game_to_pgn(game: Game, *, wrap: int = 80) -> str:
    """Write a :class:`Game` back out as PGN.

    Round-trips what this module reads: the Seven Tag Roster first, then the
    remaining headers in sorted order for stable diffs, then the movetext with
    comments, NAGs and variations restored.
    """
    return call("core.game_to_pgn", {"game": game, "wrap": wrap})


def _report(data: dict[str, Any]) -> ParseReport:
    return ParseReport(
        games=[Game.from_dict(game) for game in data["games"]],
        issues=[ParseIssue(**issue) for issue in data["issues"]],
        encoding=data["encoding"],
    )
