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

import re
from collections import Counter
from collections.abc import Sequence
from difflib import SequenceMatcher

from sigil_chess.core.glossary import Rule, scope_matches, untranslated_terms

__all__ = [
    "EVAL_SYMBOLS",
    "SUSPECT_TERMS",
    "eval_symbols",
    "quality_warnings",
    "suspect_terms",
]

# Below this many characters in the original, size ratios say nothing: a
# six-character original makes every translation "too long".
PROPORTION_MINIMUM_LENGTH = 40

# Above this similarity, a translation that is not equal to the original is
# not a translation either: the service gave up and returned what it got.
# ``quick_ratio`` is a cheap upper bound used as a filter; ``ratio`` is the
# real, quadratic comparison and runs only when the filter lets it through.
NEAR_EQUALITY_RATIO = 0.95

# How many items a warning names before it becomes a count.
SAMPLE_LIMIT = 3

NAG_RE = re.compile(r"\$\d+")
REPLACEMENT_CHAR = "�"
BATCH_SEPARATOR_MARK = "|||"

# Evaluation symbols of more than one character. Lone ``!`` and ``?`` are
# punctuation: "Is this sound?" gains or loses a question mark in translation
# without any evaluation having been lost.
EVAL_SYMBOLS = (
    "!!", "??", "!?", "?!",
    "+-", "-+", "+/-", "-/+", "+/=", "=/+",
    "∞", "⩲", "⩱", "±", "∓", "⨀",
)
_EVAL_BY_LENGTH = tuple(sorted(EVAL_SYMBOLS, key=len, reverse=True))

# (term in the original, suspect form in the translation, target scope).
# The term is searched in the ORIGINAL and the suspect form in the TRANSLATION;
# both together make the warning specific: "ritmo" alone is an ordinary word
# and only becomes suspect when the original said "tempo".
SUSPECT_TERMS: tuple[tuple[str, str, str], ...] = (
    # "White"/"Black" left in English are covered by the seed glossary
    # (``Sugestão do glossário``), for every target language it knows.
    # Portuguese: the word exists, but not in this sense.
    ("check", "cheque", "pt"),
    ("file", "arquivo", "pt"),
    ("tempo", "ritmo", "pt"),
    ("tempo", "andamento", "pt"),
    ("piece", "pedaço", "pt"),
    ("piece", "pedaco", "pt"),
    ("pin", "alfinete", "pt"),
    ("square", "quadrado", "pt"),
    ("sound", "som", "pt"),
    ("back rank", "classificação", "pt"),
    ("back rank", "classificacao", "pt"),
    ("castle", "castelo", "pt"),
    # Added for this program; not measured on a corpus, but each is a
    # mistranslation of a chess sense that has no legitimate reading.
    ("exchange sacrifice", "troca", "pt"),
    ("mate", "companheiro", "pt"),
    ("mate", "parceiro", "pt"),
    ("draw", "desenh", "pt"),
    ("draw", "sorteio", "pt"),
    # Seen on the first live run against the service (2026-09-18).
    ("knight", "cavaleiro", "pt"),
    ("resign", "renunci", "pt"),
    ("move", "mudança", "pt"),
)


def _compiled_terms() -> tuple[tuple[str, str, str, re.Pattern[str], re.Pattern[str]], ...]:
    compiled = []
    for term, suspect, scope in SUSPECT_TERMS:
        compiled.append(
            (
                term,
                suspect,
                scope,
                # The English term accepts a plural ``s`` and nothing more: a
                # free suffix would make "tempo" hit "temporary".
                re.compile(r"\b" + re.escape(term) + r"s?\b", re.IGNORECASE),
                # The suspect form is inflected in gender and number, so it
                # accepts any suffix; it is only consulted once the English
                # term was seen in the original.
                re.compile(r"\b" + re.escape(suspect) + r"\w*", re.IGNORECASE),
            )
        )
    return tuple(compiled)


_COMPILED_TERMS = _compiled_terms()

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
    if not original or not translated or not target:
        return []
    found = []
    for term, suspect, scope, term_re, suspect_re in _COMPILED_TERMS:
        if not scope_matches(scope, source, target):
            continue
        if not term_re.search(original):
            continue
        if suspect_re.search(translated):
            found.append((term, suspect))
    return found


def eval_symbols(text: str) -> Counter[str]:
    """Multiset of evaluation symbols, longest first so ``+/-`` is not ``+/``."""
    remaining = text or ""
    found: Counter[str] = Counter()
    for symbol in _EVAL_BY_LENGTH:
        count = remaining.count(symbol)
        if count:
            found[symbol] += count
            remaining = remaining.replace(symbol, " ")
    return found


def _sample(items: Sequence[str]) -> str:
    named = ", ".join(items[:SAMPLE_LIMIT])
    if len(items) > SAMPLE_LIMIT:
        return f"{named} (+{len(items) - SAMPLE_LIMIT})"
    return named


def _multiset_warnings(name: str, left: Counter[str], right: Counter[str]) -> list[str]:
    warnings = []
    missing = left - right
    extra = right - left
    if missing:
        warnings.append(f"{name} do original ausente na tradução: {_sample(sorted(missing.elements()))}")
    if extra:
        warnings.append(f"{name} na tradução que não está no original: {_sample(sorted(extra.elements()))}")
    return warnings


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
    original = (original or "").strip()
    translated = (translated or "").strip()
    warnings: list[str] = []

    if not translated:
        return ["Tradução vazia."] if original else []

    if original and translated.casefold() == original.casefold():
        warnings.append("Tradução igual ao original.")

    if "{" in translated or "}" in translated:
        warnings.append("Contém chaves { } que quebram o comentário PGN.")

    if len(original) >= PROPORTION_MINIMUM_LENGTH:
        warnings.extend(_proportion_warnings(original, translated))

    warnings.extend(
        _multiset_warnings("NAG", Counter(NAG_RE.findall(original)), Counter(NAG_RE.findall(translated)))
    )
    warnings.extend(
        _multiset_warnings("Símbolo de avaliação", eval_symbols(original), eval_symbols(translated))
    )

    if REPLACEMENT_CHAR in original or REPLACEMENT_CHAR in translated:
        warnings.append("Contém U+FFFD: bytes perdidos na leitura do arquivo de origem.")
    if BATCH_SEPARATOR_MARK in translated:
        warnings.append("Contém o separador de lote (|||): sinal de desalinhamento.")

    for term, suspect in suspect_terms(original, translated, source=source, target=target):
        warnings.append(f"Terminologia: '{term}' no original e '{suspect}' na tradução.")

    left = [
        rule
        for rule in untranslated_terms(translated, suggestions)
        if rule.pattern.lower() != rule.replacement.lower()
    ]
    if left:
        warnings.append(
            "Sugestão do glossário: "
            + _sample([f"'{rule.pattern}' → '{rule.replacement}'" for rule in left])
        )

    return warnings


def _proportion_warnings(original: str, translated: str) -> list[str]:
    """What the length and likeness of a whole sentence give away."""
    warnings = []
    if len(translated) < len(original) * 0.35:
        warnings.append("Tradução muito curta em relação ao original.")
    elif len(translated) > len(original) * 2.5:
        warnings.append("Tradução muito longa em relação ao original.")
    if translated.casefold() != original.casefold():
        matcher = SequenceMatcher(None, original, translated)
        if (
            matcher.quick_ratio() >= NEAR_EQUALITY_RATIO
            and matcher.ratio() >= NEAR_EQUALITY_RATIO
        ):
            warnings.append("Tradução quase idêntica ao original.")
    return warnings
