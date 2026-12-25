"""The files of a book that is open in Sigil: whose they are, and how they go in.

The rules are the core's: ``layout/package.rs``.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from dataclasses import dataclass

from sigil_chess._core import call

__all__ = [
    "PlacedFile",
    "declared_licences",
    "file_role",
    "import_payload",
    "place_file",
    "safe_id",
]


@dataclass
class PlacedFile:
    """A built file on its way into the open book."""

    #: Relative to the package document, such as ``Text/chapter_001.xhtml``.
    path: str
    #: ``None`` for the sources under ``chess/``, which a book may keep outside
    #: its manifest.
    media_type: str | None
    data: str | bytes


def file_role(path: str) -> str:
    """``games``, ``project``, ``generated`` or, for all the rest, ``author``."""
    return call("layout.file_role", {"path": path})


def place_file(href: str, data: bytes) -> PlacedFile | None:
    """Where a built file goes; ``None`` for one Sigil writes itself."""
    placed = call("layout.place_file", {"href": href, "data": data})
    return placed and PlacedFile(**placed)


def import_payload(href: str, data: str | bytes) -> str | bytes:
    """A built file as Sigil's input plugins hand it over: text as text."""
    return data if isinstance(data, str) else call(
        "layout.import_payload", {"href": href, "data": data}
    )


def safe_id(name: str) -> str:
    """A manifest id for a file name, since ids may not contain a dot."""
    return call("layout.safe_id", {"name": name})


def declared_licences(project: str) -> list[str]:
    """The fonts a ``project.json`` records permission to redistribute."""
    return call("layout.declared_licences", {"text": project})
