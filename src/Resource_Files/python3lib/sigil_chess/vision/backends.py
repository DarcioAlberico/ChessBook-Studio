"""Where a diagram can be read.

The local pipeline is the default and the only one that runs offline. Some
diagrams defeat it — a photograph, an unusual piece set, a badly degraded scan —
and for those the sensible answer is a second opinion from a service built for
the job.

On using an external service
----------------------------
Sending a page to a third party is a decision the person holding the book gets
to make, not one the software makes for them. Two consequences in the design:

* nothing is uploaded automatically, ever;
* the external option is a *handoff*, not a client. It opens the service in a
  browser with the image ready to paste, and takes the FEN back. It does not
  drive the service programmatically, because that would put unrequested load
  on somebody's free server and none of them publish terms that permit it.

If a service does publish an API, :class:`HttpRecognizer` is the seam to
implement against; the rest of the application talks to
:class:`Recognizer` and does not care which one answered.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

from dataclasses import dataclass, field
from typing import Any, Protocol

from sigil_chess.vision.detect import FenDetection, detect_fen

__all__ = [
    "EXTERNAL_SERVICES",
    "ExternalService",
    "HttpRecognizer",
    "LocalRecognizer",
    "Recognizer",
    "available_recognizers",
    "get_recognizer",
]


class Recognizer(Protocol):
    """Anything that can turn a diagram image into a position."""

    identifier: str
    display_name: str
    needs_network: bool

    def read(self, image, **options) -> FenDetection: ...


@dataclass
class LocalRecognizer:
    """The built-in pipeline. Offline, and the default."""

    identifier: str = "local"
    display_name: str = "Built-in recogniser"
    needs_network: bool = False

    def read(self, image, **options) -> FenDetection:
        return detect_fen(image, **options)


@dataclass
class ExternalService:
    """A web service a user can send a diagram to by hand.

    Described, not called. The interface uses this to offer the handoff and to
    tell the user plainly where their image would be going.
    """

    identifier: str
    display_name: str
    url: str
    author: str = ""
    notes: str = ""
    #: True once someone has confirmed an API exists and may be used.
    has_documented_api: bool = False

    def to_dict(self) -> dict[str, Any]:
        return {
            "id": self.identifier,
            "display_name": self.display_name,
            "url": self.url,
            "author": self.author,
            "notes": self.notes,
            "has_documented_api": self.has_documented_api,
            "sends_image_off_this_machine": True,
        }


#: Services the interface can hand a diagram to. Adding one here makes it
#: available in the dialog; it does not make anything upload by itself.
EXTERNAL_SERVICES: tuple[ExternalService, ...] = (
    ExternalService(
        identifier="komtera-chessocr",
        display_name="Chess OCR (helpman.komtera.lt)",
        url="https://helpman.komtera.lt/chessocr/",
        author="Viktoras Paliulionis",
        notes=(
            "A free web tool: upload, paste or drag a chessboard image and it "
            "returns the position. No API is published, so ChessBook opens it "
            "in your browser rather than calling it. Copy the FEN back when it "
            "is done."
        ),
        has_documented_api=False,
    ),
)


@dataclass
class HttpRecognizer:
    """A recogniser that calls a documented HTTP API.

    Left unimplemented on purpose. The seam exists so that adding a service is
    filling in one method, but no service is wired up: none of the free chess
    OCR tools publish an API or terms that allow automated use, and calling one
    anyway would be taking something that was not offered.
    """

    endpoint: str
    identifier: str = "http"
    display_name: str = "External service"
    needs_network: bool = True
    api_key: str = ""
    headers: dict[str, str] = field(default_factory=dict)

    def read(self, image, **options) -> FenDetection:
        raise NotImplementedError(
            "No external chess OCR service is wired up. If you have an API key "
            "and permission to use one, implement this method: post the image "
            "to self.endpoint and fill in a FenDetection from the reply, "
            "listing every field the service did not actually see in "
            "inferred_fields."
        )


_BUILT_IN: dict[str, Recognizer] = {"local": LocalRecognizer()}


def available_recognizers() -> list[str]:
    return list(_BUILT_IN)


def get_recognizer(identifier: str = "local") -> Recognizer:
    try:
        return _BUILT_IN[identifier]
    except KeyError:
        known = ", ".join(_BUILT_IN)
        raise ValueError(
            f"unknown recogniser {identifier!r}; available: {known}"
        ) from None
