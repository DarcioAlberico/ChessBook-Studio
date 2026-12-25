"""Quality warnings for a translated chess comment.

None of this corrects anything. Each heuristic compares the original with its
translation and produces a sentence that leads a reviewer to the line. The
first ones are generic to any translation; the rest know the text is chess.

The terminology list was not guessed: it is the set of mistakes that survived
being run against thousands of real book translations and *read*. Candidates
that mostly flagged correct sentences (``exchange`` → ``troca`` is right for
the verb) were left out on purpose. A gap is better than a wrong warning.
"""

from __future__ import annotations

from collections import Counter
from collections.abc import Sequence

from sigil_chess._core import call
from sigil_chess.core.glossary import Rule

__all__ = [
    "EVAL_SYMBOLS",
    "SUSPECT_TERMS",
    "eval_symbols",
    "quality_warnings",
    "suspect_terms",
]

#: Evaluation symbols of more than one character, and the single ones that are
#: not punctuation. Lone ``!`` and ``?`` are: "Is this sound?" gains or loses a
#: question mark in translation without any evaluation having been lost.
EVAL_SYMBOLS: tuple[str, ...] = tuple(call("translate.eval_symbol_names"))

#: (term in the original, suspect form in the translation, target scope).
#: Both together make the warning specific: "ritmo" alone is an ordinary word
#: and only becomes suspect when the original said "tempo". The table itself
#: is in the core: ``translate/qa.rs``.
SUSPECT_TERMS: tuple[tuple[str, str, str], ...] = tuple(
    map(tuple, call("translate.suspect_term_table"))
)


def suspect_terms(
    original: str,
    translated: str,
    *,
    source: str | None = None,
    target: str | None = None,
) -> list[tuple[str, str]]:
    """``(term, suspect form)`` pairs found on both sides, for this pair.

    Without a target language nothing applies: the Portuguese list run on an
    Italian translation would flag mistakes that are not there.
    """
    pairs = call(
        "translate.suspect_terms",
        {"original": original, "text": translated, "source": source, "target": target},
    )
    return [(term, suspect) for term, suspect in pairs]


def eval_symbols(text: str) -> Counter[str]:
    """Multiset of evaluation symbols, longest first so ``+/-`` is not ``+/``."""
    return Counter(dict(call("translate.eval_symbols", {"text": text})))


def quality_warnings(
    original: str,
    translated: str,
    *,
    source: str | None = None,
    target: str | None = None,
    suggestions: Sequence[Rule] = (),
) -> list[str]:
    """The warning sentences for one translation, or an empty list.

    *suggestions* are glossary rules already filtered to the language pair;
    one whose pattern is still visible in the translation means the service
    left that term in English.
    """
    return call(
        "translate.quality_warnings",
        {
            "original": original,
            "text": translated,
            "source": source,
            "target": target,
            "rules": suggestions,
        },
    )
