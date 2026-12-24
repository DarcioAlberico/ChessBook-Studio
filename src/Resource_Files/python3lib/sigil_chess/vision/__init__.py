"""Reading chess diagrams back out of pictures.

Targets printed and digital diagrams -- book scans, PDF pages, screenshots --
rather than photographs of a physical board. See chessbook/SPEC.md section 6.
"""

from sigil_chess.vision.backends import (
    EXTERNAL_SERVICES,
    ExternalService,
    LocalRecognizer,
    available_recognizers,
    get_recognizer,
)
from sigil_chess.vision.batch import BatchEntry, BatchResult, scan_images
from sigil_chess.vision.caption import CaptionReading, side_to_move_from_caption
from sigil_chess.vision.detect import (
    CONFIDENT,
    BoardBox,
    FenDetection,
    SquareReading,
    detect_fen,
    find_board,
    locate_board,
)
from sigil_chess.vision.orient import (
    OrientationReading,
    detect_orientation,
    orientation_from_pieces,
)
from sigil_chess.vision.templates import (
    CELL,
    CLASSES,
    TemplateSet,
    available_sets,
    load_sets,
)

__all__ = [
    "CELL",
    "CLASSES",
    "CONFIDENT",
    "EXTERNAL_SERVICES",
    "BatchEntry",
    "BatchResult",
    "BoardBox",
    "CaptionReading",
    "ExternalService",
    "FenDetection",
    "LocalRecognizer",
    "OrientationReading",
    "SquareReading",
    "TemplateSet",
    "available_recognizers",
    "available_sets",
    "detect_fen",
    "detect_orientation",
    "find_board",
    "get_recognizer",
    "load_sets",
    "locate_board",
    "orientation_from_pieces",
    "scan_images",
    "side_to_move_from_caption",
]
