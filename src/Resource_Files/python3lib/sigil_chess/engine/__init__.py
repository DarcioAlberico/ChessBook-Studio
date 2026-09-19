"""UCI engine integration — ChessBook Studio Phase 6.

An engine is an *optional* part of this program. A book is written by a person;
the engine is there to catch the line that does not work and to say which
positions are worth a diagram. Everything here degrades to "no engine found"
without an error, because a user who never installs Stockfish must not meet a
broken feature.

Modules
-------
discovery  Find a UCI binary: configured, on PATH, or in the usual places.
uci        Talk to one: process lifetime, options, analysis, shutdown.
analysis   Turn evaluations into assessments, NAG suggestions and findings.

The split matters for testing. ``analysis`` is pure — it takes evaluations and
returns judgements — so every threshold in it is covered by tests that never
start a process. Only ``uci`` needs a binary, and the suite ships a fake one.

Copyright (C) 2026 ChessBook Studio contributors.
Licensed under the GNU General Public License v3 or later.
"""

from __future__ import annotations

__all__ = ["analysis", "discovery", "uci"]
