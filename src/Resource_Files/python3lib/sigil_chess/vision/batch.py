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

from collections.abc import Callable, Iterator
from dataclasses import dataclass, field
from typing import Any

from sigil_chess._core import call

__all__ = [
    "BatchEntry",
    "BatchResult",
    "scan_images",
]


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
    may return ``False`` to stop, so that a caller can both watch a large book and
    give up on it. Without it several images are read at a time.
    """
    result = BatchResult()
    groups = [images] if progress is None else _watched(images, progress, result)
    for group in groups:
        data = call("vision.scan_images", {"images": group, "orientation": orientation})
        result.entries.extend(BatchEntry(**entry) for entry in data["entries"])
        result.skipped.extend(data["skipped"])
    result.entries.sort(key=lambda entry: (entry.review_rank, entry.bookpath))
    return result


def _watched(
    images: list[dict[str, Any]],
    progress: Callable[[int, int, str], bool],
    result: BatchResult,
) -> Iterator[list[dict[str, Any]]]:
    """The images one at a time, for as long as *progress* wants more."""
    for index, item in enumerate(images):
        bookpath = str(item.get("bookpath") or item.get("path") or "")
        if not progress(index, len(images), bookpath):
            result.cancelled = True
            return
        yield [item]
