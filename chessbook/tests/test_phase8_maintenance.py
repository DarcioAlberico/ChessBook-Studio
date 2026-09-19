import json
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]


def test_phase8_documents_and_bridge_contract_are_present():
    for relative in (
        "CONTRACTS.md",
        "DECISIONS.md",
        "CHANGELOG.md",
        "RELEASE_MATRIX.md",
        "ROLLBACK.md",
        "contracts/bridge.schema.json",
        "upstream-boundary.json",
    ):
        assert (ROOT / "chessbook" / relative).is_file()

    schema = json.loads(
        (ROOT / "chessbook/contracts/bridge.schema.json").read_text(encoding="utf-8")
    )
    assert schema["properties"]["schema"]["const"] == 1
    assert set(schema["required"]) == {"ok", "schema"}


def test_phase8_boundary_checker_accepts_current_tree():
    sys.path.insert(0, str(ROOT / "chessbook" / "tools"))
    import check_phase8

    boundary = json.loads(
        (ROOT / "chessbook/upstream-boundary.json").read_text(encoding="utf-8")
    )
    for path in check_phase8.changed_paths(None):
        assert check_phase8.is_allowed(path, boundary), path

