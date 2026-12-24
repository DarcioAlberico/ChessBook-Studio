"""Reversible protection for PGN headers during online translation.

This is obfuscation, not encryption.  Its purpose is to keep translation
services from rewriting chess metadata while leaving the document readable by
ChessBook Studio when the author finalizes the translated book.
"""

from __future__ import annotations

import base64
import json
import re
import zlib

from sigil_chess.core.game import Game

MARKER = "CBH2_"
LEGACY_MARKER = "CBH1_"
SNAPSHOT_MARKER = "CBS2_"
_SNAPSHOT_RE = re.compile(
    r'<metadata[^>]*id=["\']chessbook-snapshot["\'][^>]*>(CBS2_[0-9_]+)</metadata>',
    re.I,
)


def encode_header(value: str) -> str:
    """Encode one header as length/checksum plus Unicode code points."""
    return _pack(MARKER, value)


def _pack(marker: str, text: str) -> str:
    """*text* as digits a translator leaves alone, with length and checksum."""
    checksum = zlib.crc32(text.encode("utf-8"))
    codepoints = "_".join(str(ord(char)) for char in text)
    return f"{marker}{len(text)}_{checksum}_{codepoints}"


def _unpack(marker: str, token: str) -> str | None:
    """The text :func:`_pack` was given, or None when the token was damaged."""
    parts = token[len(marker) :].split("_", 2)
    if len(parts) != 3:
        return None
    try:
        length, checksum = int(parts[0]), int(parts[1])
        text = "".join(chr(int(item)) for item in parts[2].split("_") if item)
        intact = len(text) == length and zlib.crc32(text.encode("utf-8")) == checksum
    except (ValueError, OverflowError):  # not digits, or no such character
        return None
    return text if intact else None


def decode_header(value: str) -> str:
    """Decode a protected value; return ordinary text unchanged."""
    if value.startswith(MARKER):
        decoded = _unpack(MARKER, value)
        return value if decoded is None else decoded
    if not value.startswith(LEGACY_MARKER):
        return value
    encoded = value[len(LEGACY_MARKER):]
    try:
        padded = encoded + "=" * (-len(encoded) % 4)
        decoded = base64.urlsafe_b64decode(padded.encode("ascii")).decode("utf-8")
        # A translation service can leave a partial token such as
        # ``CBH1_Finais`` or concatenate two tokens.  Python's base64 decoder
        # may still turn those into bytes, but they are not our encoding.  A
        # canonical round-trip prevents control characters from being written
        # into XHTML and keeps the original visible token intact.
        if any(ord(char) < 32 for char in decoded):
            return value
        canonical = base64.urlsafe_b64encode(decoded.encode("utf-8")).decode("ascii").rstrip("=")
        if canonical != encoded:
            return value
        return decoded
    except (ValueError, UnicodeDecodeError):
        # A translator or editor may have touched the marker. Never destroy
        # the visible value merely because it is not a valid protected token.
        return value


def protect_game(game: Game) -> Game:
    """Return a copy whose header values cannot be translated accidentally."""
    protected = Game.from_dict(game.to_dict())
    protected.headers = {
        key: value if value.startswith(MARKER) else encode_header(value)
        for key, value in protected.headers.items()
    }
    return protected


def restore_game(game: Game) -> Game:
    """Return a copy with any protected header values restored."""
    restored = Game.from_dict(game.to_dict())
    restored.headers = {
        key: decode_header(value) for key, value in restored.headers.items()
    }
    return restored


def encode_snapshot(game: Game) -> str:
    """Encode headers and the starting FEN in an ASCII numeric payload."""
    restored = restore_game(game)
    payload = json.dumps(
        {
            "headers": dict(sorted(restored.headers.items())),
            "start_fen": restored.start_fen,
        },
        ensure_ascii=False,
        separators=(",", ":"),
    )
    return _pack(SNAPSHOT_MARKER, payload)


def decode_snapshot(token: str) -> dict | None:
    """Validate and decode a numeric snapshot; return None when damaged."""
    if not token.startswith(SNAPSHOT_MARKER):
        return None
    payload = _unpack(SNAPSHOT_MARKER, token)
    if payload is None:
        return None
    try:
        decoded = json.loads(payload)
    except ValueError:
        return None
    if not isinstance(decoded, dict) or not isinstance(decoded.get("headers"), dict):
        return None
    return decoded


def snapshot_svg(game: Game) -> str:
    """Return a hidden, translator-resistant SVG metadata backup."""
    token = encode_snapshot(game)
    return (
        '<h5 class="code" aria-hidden="true" style="display:none">'
        '<svg xmlns="http://www.w3.org/2000/svg" width="0" height="0" '
        'viewBox="0 0 1 1"><metadata id="chessbook-snapshot">'
        f"{token}</metadata></svg></h5>"
    )


def extract_snapshots(text: str) -> list[dict]:
    """Extract only checksum-valid snapshots from an XHTML document."""
    snapshots = []
    for token in _SNAPSHOT_RE.findall(text):
        decoded = decode_snapshot(token)
        if decoded is not None:
            snapshots.append(decoded)
    return snapshots
