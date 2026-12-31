#!/usr/bin/env python3
"""Create a deterministic manifest for a release artifact.

The manifest records every file, its SHA-256, the declared Python packages and
the license inventory used by the release review. It is deliberately usable on
Windows, Linux and macOS without third-party dependencies.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import platform
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
REQUIREMENTS = ROOT / "chessbook/studio/installer/requirements.txt"
LICENSES = ROOT / "chessbook/LICENSES.md"


def sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for chunk in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def declared_packages() -> list[str]:
    if not REQUIREMENTS.is_file():
        return []
    return [line.strip() for line in REQUIREMENTS.read_text(encoding="utf-8").splitlines()
            if line.strip() and not line.lstrip().startswith("#")]


def files(root: Path) -> list[dict[str, object]]:
    result = []
    for path in sorted(p for p in root.rglob("*") if p.is_file()):
        # Bytecode caches are machine- and interpreter-specific and are never
        # part of a release contract. Excluding them keeps manifests useful on
        # the large development Python runtime as well as on CI artifacts.
        if "__pycache__" in path.parts or path.suffix == ".pyc":
            continue
        if path.name == "release-manifest.json":
            continue
        result.append({
            "path": path.relative_to(root).as_posix(),
            "bytes": path.stat().st_size,
            "sha256": sha256(path),
        })
    return result


def build_manifest(artifact: Path, version: str, target: str) -> dict[str, object]:
    return {
        "schema": 1,
        "product": "ChessBook Studio",
        "version": version,
        "target": target,
        "builder": {
            "python": platform.python_version(),
            "platform": platform.platform(),
            "machine": platform.machine(),
        },
        "declared_python_packages": declared_packages(),
        "license_inventory": str(LICENSES.relative_to(ROOT).as_posix()),
        "files": files(artifact),
    }


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("artifact", type=Path)
    parser.add_argument("--output", type=Path, default=None)
    parser.add_argument("--version", default="development")
    parser.add_argument("--target", default=f"{sys.platform}-{platform.machine()}")
    args = parser.parse_args()
    artifact = args.artifact.resolve()
    if not artifact.is_dir():
        parser.error(f"artefato não encontrado: {artifact}")
    output = args.output or artifact / "release-manifest.json"
    output.write_text(
        json.dumps(build_manifest(artifact, args.version, args.target),
                   ensure_ascii=False, indent=2, sort_keys=True) + "\n",
        encoding="utf-8",
    )
    print(f"Manifesto gerado: {output}")
    print(f"Arquivos: {len(json.loads(output.read_text(encoding='utf-8'))['files'])}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
