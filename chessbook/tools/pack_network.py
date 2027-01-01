"""Pack the trained network of ChessVisionOFF for the program to bring along.

    python chessbook/tools/pack_network.py piece_classifier.pt [OUTPUT]

It writes the weights and nothing else: numbers of sixteen bits, one after
another in the order `chessbook/rust/core/src/vision/trained/network.rs` takes
them in. The checkpoint also says how and where the network was trained, with
folders of the machine it was done on. None of that goes along.

It needs PyTorch, which is only used here. The program does not need this tool
either, unless the network is trained again.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import argparse
import hashlib
from pathlib import Path

OUTPUT = Path(__file__).resolve().parents[1] / "rust/core/src/vision/trained/network.f16"

ARCHITECTURE = "cnn-gray-64-linear"
CLASSES = ["empty", *"PNBRQKpnbrqk"]

#: Each convolution and the normalisation after it.
CONVOLUTIONS = (("features.0", "features.1"), ("features.4", "features.5"),
                ("features.8", "features.9"))
FULL = ("classifier.1", "classifier.4")

#: What batch normalisation adds to a variance.
EPSILON = 1e-5


def pack(checkpoint: Path) -> bytes:
    """The numbers of the network, its normalisation worked into its weights."""
    import torch

    # Without `weights_only` a checkpoint can run anything.
    kept = torch.load(checkpoint, map_location="cpu", weights_only=True)
    about, state = kept["metadata"], kept["model_state"]
    if about["arch_version"] != ARCHITECTURE or list(about["class_names"]) != CLASSES:
        raise SystemExit(f"{checkpoint} is a network of another kind")
    state = {name: numbers.double() for name, numbers in state.items()}

    parts = []
    for layer, norm in CONVOLUTIONS:
        scale = state[f"{norm}.weight"] / (state[f"{norm}.running_var"] + EPSILON).sqrt()
        shift = (state[f"{layer}.bias"] - state[f"{norm}.running_mean"]) * scale
        parts += [state[f"{layer}.weight"] * scale[:, None, None, None],
                  shift + state[f"{norm}.bias"]]
    for layer in FULL:
        # By input, as it is read.
        parts += [state[f"{layer}.weight"].T, state[f"{layer}.bias"]]

    packed = torch.cat([part.reshape(-1) for part in parts]).half()
    if not packed.isfinite().all():
        raise SystemExit("a number of this network does not fit in sixteen bits")
    return packed.numpy().astype("<f2").tobytes()


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("checkpoint", type=Path)
    parser.add_argument("output", type=Path, nargs="?", default=OUTPUT)
    options = parser.parse_args()
    data = pack(options.checkpoint)
    options.output.write_bytes(data)
    for name, file in (("from", options.checkpoint), ("made", options.output)):
        print(f"{name} {file.name}: {hashlib.sha256(file.read_bytes()).hexdigest()}")
    print(f"{len(data)} bytes")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
