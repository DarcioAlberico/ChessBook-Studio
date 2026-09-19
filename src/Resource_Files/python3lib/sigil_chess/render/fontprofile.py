"""Chess font profiles.

A profile says how one font encodes a board: which character is an empty light
square, which is a black knight on a dark square, which characters draw the
frame. Every family does it differently, and getting it wrong turns a diagram
into nonsense, so profiles are derived from the font file rather than written
from memory. See ``chessbook/tools/derive_font_profile.py``.

Profiles ship as JSON beside this module. Users can add their own to
``~/.chessbook/fontprofiles/``, which is also where the derivation tool writes
when it is run against a font the application has never seen.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import json
import os
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

__all__ = [
    "FRAME_ROLES",
    "FontProfile",
    "available_profiles",
    "load_profile",
    "profile_from_dict",
    "user_profile_dir",
]

BUILTIN_DIR = Path(__file__).parent / "profiles"  # data directory beside this module

#: The eight positions of a frame, named for where they sit around the board.
FRAME_ROLES = (
    "top_left", "top", "top_right",
    "left", "right",
    "bottom_left", "bottom", "bottom_right",
)

_PIECE_KEYS = ("P", "N", "B", "R", "Q", "K", "p", "n", "b", "r", "q", "k")


class ProfileError(ValueError):
    """A profile is missing something a diagram cannot be drawn without."""


@dataclass
class FontProfile:
    """One font's board encoding."""

    identifier: str
    display_name: str
    family: str
    squares: dict[str, dict[str, str]]
    borders: dict[str, dict[str, str]] = field(default_factory=dict)
    source_file: str = ""
    symbol_encoded: bool = False
    license: str = ""
    bundled: bool = False
    line_height: float = 1.0
    letter_spacing: float = 0.0
    derivation: dict[str, Any] = field(default_factory=dict)

    # -- Lookup -------------------------------------------------------------

    def square(self, piece: str | None, is_light: bool) -> str:
        """The character for *piece* on a light or dark square.

        ``piece`` uses FEN letters: upper case for White, lower for Black, and
        ``None`` for an empty square.
        """
        shade = self.squares["light" if is_light else "dark"]
        if piece is None:
            return shade["empty"]
        try:
            return shade[piece]
        except KeyError:
            raise ProfileError(
                f"{self.identifier} has no character for {piece!r}"
            ) from None

    def border_style(self, name: str) -> dict[str, str] | None:
        """A frame by name, or the nearest thing available.

        Asking for a weight the font does not carry gives whatever it does
        carry rather than nothing: a book with the wrong frame weight is a
        cosmetic problem, a book with no frame is a broken diagram.
        """
        if name in ("none", ""):
            return None
        if name in self.borders:
            return self.borders[name]
        return next(iter(self.borders.values()), None)

    @property
    def border_styles(self) -> list[str]:
        return list(self.borders)

    @property
    def is_complete(self) -> bool:
        return all(
            key in self.squares.get(shade, {})
            for shade in ("light", "dark")
            for key in (*_PIECE_KEYS, "empty")
        )

    @property
    def confidence(self) -> float:
        scores = self.derivation.get("scores") or {}
        return min(scores.values()) if scores else 0.0

    # -- Serialization ------------------------------------------------------

    def to_dict(self) -> dict[str, Any]:
        return {
            "id": self.identifier,
            "display_name": self.display_name,
            "family": self.family,
            "source_file": self.source_file,
            "symbol_encoded": self.symbol_encoded,
            "license": self.license,
            "bundled": self.bundled,
            "squares": {k: dict(v) for k, v in self.squares.items()},
            "border": {k: dict(v) for k, v in self.borders.items()},
            "metrics": {
                "line_height": self.line_height,
                "letter_spacing": self.letter_spacing,
            },
            "derivation": dict(self.derivation),
        }


def profile_from_dict(data: dict[str, Any]) -> FontProfile:
    """Build a profile from parsed JSON, checking what a diagram needs."""
    squares = data.get("squares") or {}
    for shade in ("light", "dark"):
        if shade not in squares:
            raise ProfileError(f"profile {data.get('id')!r} has no {shade} squares")
        if "empty" not in squares[shade]:
            raise ProfileError(
                f"profile {data.get('id')!r} has no empty {shade} square"
            )

    borders = data.get("border") or {}
    # Older hand-written profiles used a flat {role: char} map; accept both.
    if borders and all(isinstance(v, str) for v in borders.values()):
        borders = {"thin": borders}

    metrics = data.get("metrics") or {}
    return FontProfile(
        identifier=data.get("id") or "unnamed",
        display_name=data.get("display_name") or data.get("id") or "Unnamed",
        family=data.get("family") or data.get("display_name") or "",
        squares={k: dict(v) for k, v in squares.items()},
        borders={k: dict(v) for k, v in borders.items()},
        source_file=data.get("source_file", ""),
        symbol_encoded=bool(data.get("symbol_encoded")),
        license=data.get("license", ""),
        bundled=bool(data.get("bundled")),
        line_height=float(metrics.get("line_height", 1.0)),
        letter_spacing=float(metrics.get("letter_spacing", 0.0)),
        derivation=dict(data.get("derivation") or {}),
    )


def user_profile_dir() -> Path:
    override = os.environ.get("CHESSBOOK_PROFILE_DIR")
    if override:
        return Path(override)
    return Path.home() / ".chessbook" / "fontprofiles"


def _search_dirs() -> list[Path]:
    # User profiles come first, so a user can correct a shipped one.
    return [user_profile_dir(), BUILTIN_DIR]


def available_profiles() -> dict[str, Path]:
    """Every profile that can be loaded, keyed by identifier."""
    found: dict[str, Path] = {}
    for directory in reversed(_search_dirs()):
        if not directory.is_dir():
            continue
        for path in sorted(directory.glob("*.json")):
            found[path.stem] = path
    return found


def load_profile(identifier: str) -> FontProfile:
    """Load a profile by identifier. Raises :class:`ProfileError` if unknown."""
    paths = available_profiles()
    if identifier not in paths:
        known = ", ".join(sorted(paths)) or "none"
        raise ProfileError(f"unknown font profile {identifier!r}; available: {known}")
    data = json.loads(paths[identifier].read_text(encoding="utf-8"))
    return profile_from_dict(data)
