"""End-to-end acceptance tests for PGN to packaged EPUB output."""

from __future__ import annotations

import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path

import pytest

from sigil_chess.core.pgn import read_pgn_file
from sigil_chess.layout.book import BookSpec, build
from sigil_chess.layout.epub import write_epub

CORPUS = Path(__file__).parent / "corpus" / "pgn"
OPF_NS = {"opf": "http://www.idpf.org/2007/opf"}
CONTAINER_NS = {"root": "urn:oasis:names:tc:opendocument:xmlns:container"}


def test_pgn_to_epub_round_trip_has_a_valid_container(tmp_path):
    report = read_pgn_file(str(CORPUS / "05_multiple_games.pgn"))
    assert report.games

    result = build(
        report.games,
        BookSpec(
            title="Acceptance Book",
            author="ChessBook Studio",
            indexes=["players", "openings", "games", "positions"],
            auto_diagram_every=2,
            keep_source=True,
        ),
    )
    assert result.game_count == len(report.games)
    assert result.chapter_count >= 1
    assert result.files["mimetype"] == b"application/epub+zip"

    target = write_epub(result.files, tmp_path / "acceptance.epub")
    with zipfile.ZipFile(target) as archive:
        entries = archive.infolist()
        assert entries[0].filename == "mimetype"
        assert entries[0].compress_type == zipfile.ZIP_STORED
        names = set(archive.namelist())
        assert "META-INF/container.xml" in names
        assert "OEBPS/content.opf" in names
        assert "OEBPS/nav.xhtml" in names

        container = ET.fromstring(archive.read("META-INF/container.xml"))
        rootfile = container.find("root:rootfiles/root:rootfile", CONTAINER_NS)
        assert rootfile is not None
        assert rootfile.get("full-path") == "OEBPS/content.opf"

        opf = ET.fromstring(archive.read("OEBPS/content.opf"))
        manifest = opf.find("opf:manifest", OPF_NS)
        spine = opf.find("opf:spine", OPF_NS)
        assert manifest is not None
        assert spine is not None
        manifest_items = {item.get("id"): item for item in manifest}
        assert manifest_items
        for item in manifest:
            href = item.get("href")
            assert href and f"OEBPS/{href}" in names
        for itemref in spine:
            assert itemref.get("idref") in manifest_items

        nav = archive.read("OEBPS/nav.xhtml").decode("utf-8")
        assert "epub:type=\"toc\"" in nav
        assert "chapter_001.xhtml" in nav


def test_epub_writer_rejects_an_incomplete_file_map(tmp_path):
    with pytest.raises(ValueError, match="mimetype"):
        write_epub({"OEBPS/content.opf": b""}, tmp_path / "broken.epub")
