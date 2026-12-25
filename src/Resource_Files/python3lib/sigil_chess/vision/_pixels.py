"""Pictures as the core takes them: the path of a file, or raw pixels.

The core opens files itself. Pillow images and numpy arrays are accepted too, and
neither library is imported here: whoever hands one in has it already.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

import os
from typing import Any

__all__ = ["array_argument", "image_argument"]


def image_argument(image: Any) -> str | dict[str, Any]:
    """*image*, being a path, a Pillow image or an array, for a call to the core."""
    if isinstance(image, (str, bytes)) or hasattr(image, "__fspath__"):
        return os.fsdecode(image)
    if hasattr(image, "dtype"):
        return array_argument(image)
    # Transparency shows the page behind it, which only the core knows how to do;
    # any other mode is greyscale by Pillow's own rules.
    on_paper = "A" in image.getbands() or "transparency" in image.info
    image = image.convert("RGBA" if on_paper else "L")
    return {
        "pixels": image.tobytes(),
        "shape": [image.height, image.width, 4 if on_paper else 1],
        "dtype": "uint8",
        "on_paper": on_paper,
    }


def array_argument(array: Any) -> dict[str, Any]:
    """A numpy array of rows, columns and maybe channels, which are averaged."""
    if array.dtype != "uint8":
        array = array.astype("float64")
    return {"pixels": array.tobytes(), "shape": list(array.shape), "dtype": array.dtype.name}
