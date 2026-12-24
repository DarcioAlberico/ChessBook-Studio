"""Reading every diagram in a book at once.

chessbook/SPEC.md §6.5. The job is not "recognise 200 images" — that part is
:func:`sigil_chess.vision.detect_fen` in a loop. The job is to present 200
results in the order a human should look at them, which is worst first.

That ordering is the whole feature. A batch that reports its results in book
order asks the reviewer to read 200 diagrams to find the 6 that are wrong, and
nobody does that twice; a batch that puts the 6 at the top is a ten-minute job.
So confidence is not decoration here, it is the sort key, and everything that
makes confidence mean less — a repaired position, an illegal one, a board that
could not be found — pushes an entry up rather than being averaged away.

Replacing raster diagrams with vector ones is offered per entry rather than
applied. A batch that rewrote the book on its own would be a batch that turned
six misreadings into six wrong diagrams in a published book, and the size saved
is not worth that.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from collections.abc import Callable
from dataclasses import dataclass, field
from typing import Any

__all__ = [
    "BatchEntry",
    "BatchResult",
    "scan_images",
]

#: Extensions worth opening. A book's images are mostly not diagrams, but
#: deciding that costs a detection, so everything a raster diagram might be
#: stored as is tried.
RASTER_SUFFIXES = (".png", ".jpg", ".jpeg", ".gif", ".bmp", ".tif", ".tiff", ".webp")


@dataclass
class BatchEntry:
    """One image, and what was read out of it."""

    bookpath: str
    ok: bool = False
    fen: str = ""
    placement: str = ""
    confidence: float = 0.0
    orientation: str = "white"
    orientation_source: str = "default"
    side_to_move: str = "w"
    side_to_move_source: str = "default"
    template_set: str = ""
    uncertain_squares: list[str] = field(default_factory=list)
    repaired: list[str] = field(default_factory=list)
    warnings: list[str] = field(default_factory=list)
    #: Bytes on disk, so the interface can say what replacing this would save.
    bytes: int = 0

    @property
    def review_rank(self) -> float:
        """Sort key: ascending, so the entries most likely to be wrong lead.

        A failed reading sorts below every successful one however unsure,
        because there is nothing there to check — it has to be done by hand or
        dropped. Below that it is plain confidence.

        One number rather than a tuple, and published in :meth:`to_dict`,
        because the interface has to sort these too. A rank the caller can read
        is a rank the caller cannot get subtly wrong, and "worst first" is the
        entire point of the feature: an ordering that disagrees with the one
        the core intended would quietly bury the diagrams a reviewer is here
        to find.
        """
        return self.confidence if self.ok else -1.0

    @property
    def needs_review(self) -> bool:
        """Whether a human has to look at this one before it can be trusted."""
        return (
            not self.ok
            or bool(self.uncertain_squares)
            or bool(self.repaired)
            or bool(self.warnings)
        )

    def to_dict(self) -> dict[str, Any]:
        return {
            "bookpath": self.bookpath,
            "ok": self.ok,
            "fen": self.fen,
            "placement": self.placement,
            "confidence": round(self.confidence, 4),
            "orientation": self.orientation,
            "orientation_source": self.orientation_source,
            "side_to_move": self.side_to_move,
            "side_to_move_source": self.side_to_move_source,
            "template_set": self.template_set,
            "uncertain_squares": list(self.uncertain_squares),
            "repaired": list(self.repaired),
            "warnings": list(self.warnings),
            "bytes": self.bytes,
            "needs_review": self.needs_review,
            "review_rank": round(self.review_rank, 6),
        }


@dataclass
class BatchResult:
    """Every image the batch looked at, worst first."""

    entries: list[BatchEntry] = field(default_factory=list)
    skipped: list[str] = field(default_factory=list)
    cancelled: bool = False

    @property
    def recognised(self) -> list[BatchEntry]:
        return [entry for entry in self.entries if entry.ok]

    @property
    def reviewable(self) -> list[BatchEntry]:
        return [entry for entry in self.entries if entry.needs_review]

    @property
    def raster_bytes(self) -> int:
        """What the recognised diagrams currently weigh.

        Only the recognised ones: an image that could not be read is not a
        diagram this tool can replace, so counting it would promise a saving
        that will not arrive.
        """
        return sum(entry.bytes for entry in self.recognised)

    def to_dict(self) -> dict[str, Any]:
        return {
            "entries": [entry.to_dict() for entry in self.entries],
            "skipped": list(self.skipped),
            "cancelled": self.cancelled,
            "counts": {
                "looked_at": len(self.entries),
                "recognised": len(self.recognised),
                "need_review": len(self.reviewable),
                "skipped": len(self.skipped),
            },
            "raster_bytes": self.raster_bytes,
        }


def scan_images(
    images: list[dict[str, Any]],
    *,
    orientation: str = "auto",
    progress: Callable[[int, int, str], bool] | None = None,
) -> BatchResult:
    """Read every image in *images* and return them worst first.

    Each entry is ``{"bookpath": ..., "path": ..., "caption": ..., "bytes": ...}``
    where ``path`` is where the file actually is on disk. Sigil keeps the book
    unpacked in a working folder, so the images are real files and there is no
    reason to move their bytes across the bridge.

    *progress* is called before each image with ``(done, total, bookpath)`` and
    may return ``False`` to stop. A book of two hundred diagrams takes about a
    minute, which is far too long to freeze an interface over, so the caller
    must be able to both watch it and give up on it.
    """
    from sigil_chess.vision.detect import detect_fen

    result = BatchResult()
    total = len(images)

    for index, item in enumerate(images):
        bookpath = str(item.get("bookpath") or item.get("path") or "")
        if progress is not None and not progress(index, total, bookpath):
            result.cancelled = True
            break

        path = item.get("path")
        if not path or not _is_raster(bookpath or str(path)):
            result.skipped.append(bookpath)
            continue

        entry = BatchEntry(bookpath=bookpath, bytes=int(item.get("bytes") or 0))
        detection = detect_fen(
            path,
            orientation=orientation,
            caption=str(item.get("caption") or ""),
        )
        _fill(entry, detection)
        result.entries.append(entry)

    # The bookpath breaks ties, so a batch run twice over an unchanged book
    # lists its results in the same order both times.
    result.entries.sort(key=lambda entry: (entry.review_rank, entry.bookpath))
    return result


def _fill(entry: BatchEntry, detection) -> None:
    """Copy a reading onto its batch entry, confidence included."""
    entry.ok = detection.ok
    entry.fen = detection.fen if detection.ok else ""
    entry.placement = detection.placement
    entry.orientation = detection.orientation
    entry.orientation_source = detection.orientation_source
    entry.side_to_move = detection.side_to_move
    entry.side_to_move_source = detection.side_to_move_source
    entry.template_set = detection.template_set
    entry.uncertain_squares = list(detection.uncertain_squares)
    entry.repaired = list(detection.repaired)
    entry.warnings = list(detection.warnings)
    entry.confidence = _confidence(detection)


def _confidence(detection) -> float:
    """How much this reading deserves to be believed, as one number.

    The classifier's own average is the starting point and the most optimistic
    part of it: it says the squares matched their templates, not that the
    result is a position anyone meant to print. So everything the reading had
    to work around pulls it down, and the sort puts those at the top where a
    reviewer will see them.
    """
    if not detection.ok:
        return 0.0

    score = detection.confidence
    if detection.squares:
        # The weakest square, not the average. A board with sixty-three
        # certainties and one coin toss is a board with a coin toss in it, and
        # averaging hides exactly the entry the reviewer is looking for.
        score = min(score, min(square.confidence for square in detection.squares))
    if detection.repaired:
        score *= 0.6  # the position had to be altered to become legal
    if detection.warnings:
        score *= 0.8
    if detection.orientation_source == "pieces":
        score *= 0.9  # which way round it is was guessed, and it can be wrong
    elif detection.orientation_source == "default":
        score *= 0.75
    return max(0.0, min(1.0, score))


def _is_raster(name: str) -> bool:
    lowered = name.lower()
    return any(lowered.endswith(suffix) for suffix in RASTER_SUFFIXES)
