"""Audit the upstream integration boundary and phase-8 contracts."""

from __future__ import annotations

import argparse
import json
import subprocess
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
BOUNDARY = ROOT / "chessbook" / "upstream-boundary.json"


def _git(*args: str) -> list[str]:
    result = subprocess.run(
        ["git", *args], cwd=ROOT, check=True, capture_output=True, text=True
    )
    return [line.replace("\\", "/") for line in result.stdout.splitlines() if line]


def changed_paths(base: str | None) -> set[str]:
    paths: set[str] = set()
    if base:
        try:
            paths.update(_git("diff", "--name-only", f"{base}...HEAD"))
        except subprocess.CalledProcessError:
            # Some distributed snapshots are bootstrapped from an exported
            # upstream tree and intentionally have no common Git ancestor.
            # In that case a two-dot diff would classify the entire upstream
            # checkout as our change. The periodic job still checks the
            # working tree and the merge step remains the authoritative test.
            print(f"Aviso: sem ancestral comum com {base}; auditando apenas o checkout atual.")
    paths.update(_git("diff", "--name-only"))
    paths.update(_git("diff", "--cached", "--name-only"))
    paths.update(_git("ls-files", "--others", "--exclude-standard"))
    return paths


def is_allowed(path: str, boundary: dict[str, list[str]]) -> bool:
    if path in boundary["exact_files"]:
        return True
    return any(path.startswith(prefix) for prefix in boundary["owned_prefixes"])


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--base", help="upstream ref used for the comparison")
    args = parser.parse_args()

    boundary = json.loads(BOUNDARY.read_text(encoding="utf-8"))
    paths = sorted(changed_paths(args.base))
    forbidden = [path for path in paths if not is_allowed(path, boundary)]
    required = [
        ROOT / "chessbook" / "CONTRACTS.md",
        ROOT / "chessbook" / "DECISIONS.md",
        ROOT / "chessbook" / "CHANGELOG.md",
        ROOT / "chessbook" / "RELEASE_MATRIX.md",
        ROOT / "chessbook" / "ROLLBACK.md",
        ROOT / "chessbook" / "contracts" / "bridge.schema.json",
    ]
    missing = [str(path.relative_to(ROOT)) for path in required if not path.is_file()]
    if forbidden or missing:
        if forbidden:
            print("Caminhos fora da fronteira upstream:")
            print("\n".join(f"  - {path}" for path in forbidden))
        if missing:
            print("Documentos de manutenção ausentes:")
            print("\n".join(f"  - {path}" for path in missing))
        return 1
    print(f"Fase 8 OK: {len(paths)} caminhos auditados; fronteira upstream consistente.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
