"""Deterministic tests for release manifests and staged-runtime smoke checks."""

from __future__ import annotations

import json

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
        "Sigil.exe", "python314.dll", "Qt6Core.dll", "Qt6Gui.dll",
        "Qt6PrintSupport.dll", "Qt6Svg.dll", "Qt6WebEngineWidgets.dll",
        "QtWebEngineProcess.exe", "Lib/traceback.py", "python3lib/sigil_chess/__init__.py",
    ):
        path = tmp_path / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(b"x")
    (tmp_path / "release-manifest.json").write_text(
        json.dumps({"files": [{"path": "Sigil.exe"}]}), encoding="utf-8"
    )
    monkeypatch.setattr("sys.argv", ["release_smoke", str(tmp_path), "--target", "windows"])
    assert main() == 0
