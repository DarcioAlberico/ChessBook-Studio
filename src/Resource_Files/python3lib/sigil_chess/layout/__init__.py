"""Games to book.

Phase 1 ships :mod:`basic`, which proves the path end to end and fixes the
``cb-*`` markup contract. Phase 3 adds the template engine, the New In Chess
typography, chapter grouping and the generated indexes on top of the same
contract and the same packager.
"""

from sigil_chess.layout.basic import (
    STYLESHEET,
    BookOptions,
    BuildResult,
    build_book,
    game_to_xhtml,
)
from sigil_chess.layout.epub import BookFile, EpubBuilder, media_type_for, xml_escape
from sigil_chess.layout.export import (
    count_sections,
    html_folder,
    printable_html,
    single_file_html,
)

__all__ = [
    "STYLESHEET",
    "BookFile",
    "BookOptions",
    "BuildResult",
    "EpubBuilder",
    "build_book",
    "count_sections",
    "game_to_xhtml",
    "html_folder",
    "media_type_for",
    "printable_html",
    "single_file_html",
    "xml_escape",
]
