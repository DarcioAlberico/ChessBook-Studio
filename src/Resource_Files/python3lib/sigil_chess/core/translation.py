"""Reversible protection for PGN headers during online translation.

This is obfuscation, not encryption.  Its purpose is to keep translation
services from rewriting chess metadata while leaving the document readable by
ChessBook Studio when the author finalizes the translated book.
"""

from __future__ import annotations

from sigil_chess._core import call
from sigil_chess.core.game import Game

MARKER = "CBH2_"
LEGACY_MARKER = "CBH1_"
SNAPSHOT_MARKER = "CBS2_"


def encode_header(value: str) -> str:
    """Encode one header as length/checksum plus Unicode code points."""
    return call("translate.encode_header", {"text": value})


def decode_header(value: str) -> str:
    """Decode a protected value; return ordinary text unchanged.

    So does a token a translator or an editor has damaged: the visible value
    is never destroyed.
    """
    return call("translate.decode_header", {"text": value})


def protect_game(game: Game) -> Game:
    """Return a copy whose header values cannot be translated accidentally."""
    return Game.from_dict(call("translate.protect_game", {"game": game}))


def restore_game(game: Game) -> Game:
    """Return a copy with any protected header values restored."""
    return Game.from_dict(call("translate.restore_game", {"game": game}))


def encode_snapshot(game: Game) -> str:
    """Encode headers and the starting FEN in an ASCII numeric payload."""
    return call("translate.encode_snapshot", {"game": game})


def decode_snapshot(token: str) -> dict | None:
    """Validate and decode a numeric snapshot; return None when damaged."""
    return call("translate.decode_snapshot", {"text": token})


def snapshot_svg(game: Game) -> str:
    """Return a hidden, translator-resistant SVG metadata backup."""
    return call("translate.snapshot_svg", {"game": game})


def extract_snapshots(text: str) -> list[dict]:
    """Extract only checksum-valid snapshots from an XHTML document."""
    return call("translate.extract_snapshots", {"text": text})
