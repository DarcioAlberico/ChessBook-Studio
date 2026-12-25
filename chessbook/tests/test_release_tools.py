"""Deterministic tests for release manifests and staged-runtime smoke checks."""

from __future__ import annotations

import json
import os
import subprocess
import zipfile

import pytest
from chessbook.tools import (
    build_samples,
    package_plugins,
    pgn_health,
    validate_matrix,
)
from chessbook.tools.release_manifest import build_manifest
from chessbook.tools.release_smoke import main


def test_manifest_contains_sorted_hashed_files(tmp_path):
    (tmp_path / "z.txt").write_text("z", encoding="utf-8")
    (tmp_path / "a.txt").write_text("a", encoding="utf-8")
    manifest = build_manifest(tmp_path, "1.0.0", "test")
    assert [item["path"] for item in manifest["files"]] == ["a.txt", "z.txt"]
    assert all(len(item["sha256"]) == 64 for item in manifest["files"])


def test_windows_smoke_accepts_complete_staged_runtime(tmp_path, monkeypatch):
    for relative in (
        "Sigil.exe", "python314.dll", "python3.dll", "Qt6Core.dll", "Qt6Gui.dll",
        "Qt6PrintSupport.dll", "Qt6Svg.dll", "Qt6WebEngineWidgets.dll",
        "QtWebEngineProcess.exe", "Lib/traceback.py", "python3lib/sigil_chess/_native.pyd",
    ):
        path = tmp_path / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(b"x")
    (tmp_path / "release-manifest.json").write_text(
        json.dumps({"files": [{"path": "Sigil.exe"}]}), encoding="utf-8"
    )
    monkeypatch.setattr("sys.argv", ["release_smoke", str(tmp_path), "--target", "windows"])
    assert main() == 0


@pytest.mark.parametrize("validate", [
    lambda book: validate_matrix.validate("x.jar", book),
    lambda book: build_samples.validate(book, "x.jar"),
])
def test_a_validator_that_crashes_is_not_a_pass(validate, tmp_path, monkeypatch):
    monkeypatch.setattr(subprocess, "run", lambda *a, **k: subprocess.CompletedProcess(
        a, 1, "", "Error: Invalid or corrupt jarfile x.jar\n"))
    errors, _warnings, output = validate(tmp_path / "book.epub")
    assert errors == 1
    assert "corrupt jarfile" in output


def test_the_matrix_keeps_the_books_it_could_not_validate(tmp_path, monkeypatch):
    one_row = validate_matrix.matrix()[:1]
    monkeypatch.setattr(validate_matrix, "matrix", lambda: one_row)
    monkeypatch.setattr(validate_matrix, "ROOT", tmp_path)
    monkeypatch.delenv("EPUBCHECK_JAR", raising=False)
    monkeypatch.setattr("sys.argv", ["validate_matrix"])

    assert validate_matrix.main() == 0

    assert len(list((tmp_path / "chessbook/dist/matrix").glob("*.epub"))) == 1


def _pgn(folder, name):
    folder.mkdir(parents=True, exist_ok=True)
    (folder / name).write_text('[Event "x"]\n\n1. e4 *\n', encoding="utf-8")
    return folder / name


def test_files_with_the_same_name_are_all_inspected(tmp_path):
    expected = {_pgn(tmp_path / "a", "games.pgn"), _pgn(tmp_path / "b", "games.pgn")}
    assert set(pgn_health.collect(tmp_path, 0).values()) == expected


def test_a_copy_is_compared_with_the_original_beside_it(tmp_path):
    pairs = [
        (_pgn(tmp_path / folder, "games.pgn"), _pgn(tmp_path / folder, "games-BR.pgn"))
        for folder in ("a", "b")
    ]
    assert pgn_health.find_pairs(pgn_health.collect(tmp_path, 0)) == pairs


def test_a_copy_still_finds_its_only_original_in_another_folder(tmp_path):
    original = _pgn(tmp_path / "originals", "games.pgn")
    copy = _pgn(tmp_path / "translated", "games-BR.pgn")
    assert pgn_health.find_pairs(pgn_health.collect(tmp_path, 0)) == [(original, copy)]


def test_rebuilding_an_unchanged_plugin_gives_an_identical_zip(tmp_path, monkeypatch):
    plugin = tmp_path / "plugins" / "Demo"
    plugin.mkdir(parents=True)
    (plugin / "plugin.xml").write_text("<plugin/>", encoding="utf-8")
    monkeypatch.setattr(package_plugins, "PLUGIN_DIR", tmp_path / "plugins")
    monkeypatch.setattr(package_plugins, "DIST_DIR", tmp_path / "dist")

    first = package_plugins.package("Demo").read_bytes()
    os.utime(plugin / "plugin.xml", (1_000_000_000, 1_000_000_000))
    target = package_plugins.package("Demo")

    assert target.read_bytes() == first
    with zipfile.ZipFile(target) as archive:
        assert archive.read("Demo/plugin.xml") == b"<plugin/>"
