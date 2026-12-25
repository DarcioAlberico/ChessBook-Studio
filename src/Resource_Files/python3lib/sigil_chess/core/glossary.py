"""Substitution rules that shape a comment before and after machine translation.

A translation service knows the language and not the game. It leaves ``White``
in English, turns a *check* into a bank *cheque* and a *file* into a folder. A
glossary is where the translator's own terminology lives: a list of literal
rules, each with a kind, a language scope and a priority.

Three kinds of rule, applied at three moments::

    cleanup     applied to the ORIGINAL before it is sent (strip ``(D)`` marks,
                fold house-style oddities into plain prose)
    automatic   applied to the TRANSLATION as it comes back, without review
    suggestion  never applied; reported when its pattern is still visible in
                the translation, which is the sign the service left the term
                untranslated

The file format is Python literals, read with :func:`ast.literal_eval` and
never executed. Each rule is a tuple of two to five fields, and a field is
only written when it has something to say::

    escopo = 'pt'                              # file default (optional)

    substituicoes = [
        ('rook', 'torre'),                     # suggestion, priority 0, scope 'pt'
        ('(D)', '', 'cleanup'),                # another kind
        ('torre', 'castle', 'suggestion', 1),  # with priority
        ('×', 'x', 'automatic', 0, '*'),       # exception: every language
        ('@casa@-rook', 'rook on @casa@'),     # one line, 64 rules
    ]

A scope names the *target* language a rule is for (``'pt'``), or the whole
pair when the mistake belongs to one direction (``'en>pt'``). ``'*'`` and an
empty scope mean every language.

Application order matters, and it is derived from the rules rather than from
the file: higher priority first, then the longer pattern, then file order.
Text a rule has already replaced is frozen, so two rules cannot undo each
other and the outcome no longer depends on the order they were typed in.
"""

from __future__ import annotations

import ast
from collections.abc import Iterable, Sequence
from dataclasses import dataclass
from typing import Any

from sigil_chess._core import call

__all__ = [
    "KINDS",
    "SEED_RULES",
    "SQUARE_PLACEHOLDER",
    "GlossaryError",
    "Rule",
    "apply_rules",
    "expand_square_placeholder",
    "find_matches",
    "format_rules",
    "load_rules",
    "match_case",
    "merge_rules",
    "order_rules",
    "parse_rules",
    "rules_for",
    "scope_matches",
    "untranslated_terms",
]


class GlossaryError(ValueError):
    """The glossary file cannot be read as a list of rules."""


KINDS = ("cleanup", "automatic", "suggestion")
SQUARE_PLACEHOLDER = "@casa@"

# The names a glossary file may use for its list and its default scope.  The
# accented spelling is the one older files were written with, and a file is
# something people keep for years.
_RULES_VARIABLES = {"substituições", "substituicoes", "rules"}
_SCOPE_VARIABLES = {"escopo", "escopo_padrao", "scope", "default_scope"}


@dataclass(frozen=True)
class Rule:
    pattern: str
    replacement: str
    kind: str = "suggestion"
    priority: int = 0
    scope: str = ""

    def to_dict(self) -> dict[str, Any]:
        return {
            "pattern": self.pattern,
            "replacement": self.replacement,
            "kind": self.kind,
            "priority": self.priority,
            "scope": self.scope,
        }


def scope_matches(scope: str, source: str | None = None, target: str | None = None) -> bool:
    """Does a rule with *scope* apply to the (*source*, *target*) pair?

    An empty or ``'*'`` scope applies everywhere. A bare language is a target
    language; ``'en>pt'`` is a direction. An unknown target (``None``) keeps
    target-scoped rules, because the caller that does not know the language
    is a tool that wants to see everything, not one that wants nothing.
    Region tags are ignored: ``'pt'`` covers ``'pt-br'``.
    """
    return call(
        "translate.scope_matches", {"scope": scope, "source": source, "target": target}
    )


def parse_rules(text: str, *, default_scope: str = "") -> list[Rule]:
    """Read the rules from a glossary file's *text*.

    Raises :class:`GlossaryError` when the file is not a list at all; a single
    malformed entry is skipped, because one bad line must not take the other
    thousand with it.
    """
    try:
        module = ast.parse(text)
    except SyntaxError as exc:
        raise GlossaryError(f"glossary is not valid Python literal syntax: {exc}") from exc

    entries = None
    for node in module.body:
        if not isinstance(node, ast.Assign):
            continue
        names = {target.id for target in node.targets if isinstance(target, ast.Name)}
        try:
            value = ast.literal_eval(node.value)
        except (ValueError, SyntaxError):
            continue
        if names & _SCOPE_VARIABLES:
            default_scope = str(value or "")
        elif names & _RULES_VARIABLES:
            entries = value
    if entries is None:
        raise GlossaryError("glossary has no `substituicoes = [...]` list")
    if not isinstance(entries, (list, tuple)):
        raise GlossaryError("`substituicoes` must be a list of tuples")

    fields = [
        # An empty pattern or kind counts as absent, whatever its type.
        [_plain(field) if field or index not in (0, 2) else None for index, field in enumerate(item)]
        for item in entries
        if isinstance(item, (list, tuple))
    ]
    return _rules(
        call("translate.rules_from_entries", {"entries": fields, "default_scope": default_scope})
    )


def _plain(field: object) -> object:
    """A field as the core takes it; anything unusual counts as it prints."""
    if isinstance(field, int):
        return field if field.bit_length() < 64 else str(field)
    return field if field is None or isinstance(field, (str, float)) else str(field)


def load_rules(path: str, *, default_scope: str = "") -> list[Rule]:
    """Read a glossary file; a missing file is an empty glossary."""
    try:
        with open(path, encoding="utf-8-sig") as handle:
            text = handle.read()
    except FileNotFoundError:
        return []
    except UnicodeDecodeError as exc:
        raise GlossaryError(f"o arquivo não está em UTF-8 ({exc})") from exc
    return parse_rules(text, default_scope=default_scope)


def format_rules(rules: Iterable[Rule], *, default_scope: str = "") -> str:
    """Serialise *rules* in the file format :func:`parse_rules` reads."""
    return call(
        "translate.format_rules", {"rules": list(rules), "default_scope": default_scope}
    )


def expand_square_placeholder(rule: Rule) -> list[Rule]:
    """A rule with ``@casa@`` in its pattern stands for 64 literal rules."""
    return _rules(call("translate.expand_squares", {"rule": rule}))


def merge_rules(user_rules: Sequence[Rule], seed_rules: Sequence[Rule]) -> list[Rule]:
    """The user's rules, then the seed rules they did not override.

    A user rule with the same pattern and an overlapping scope discards the
    seed's: what the translator wrote is theirs, and a shipped guess must
    never win over it.
    """
    kept = call("translate.seeds_kept", {"rules": user_rules, "seed": seed_rules})
    return [*user_rules, *(seed_rules[index] for index in kept)]


def rules_for(
    rules: Iterable[Rule],
    *,
    kind: str,
    source: str | None = None,
    target: str | None = None,
) -> list[Rule]:
    """The rules of one *kind* that apply to a language pair, expanded."""
    return _rules(
        call(
            "translate.rules_for",
            {"rules": list(rules), "kind": kind, "source": source, "target": target},
        )
    )


def find_matches(text: str, pattern: str) -> list[tuple[int, int]]:
    """Disjoint, ordered spans where *pattern* occurs as a whole word.

    A pattern that starts or ends in a word character must not match inside
    another word (``pin`` must not hit ``opinion``); a pattern that starts or
    ends in punctuation may sit against anything.
    """
    spans = call("translate.find_matches", {"text": text, "pattern": pattern})
    return [(start, end) for start, end in spans]


def match_case(matched: str, replacement: str) -> str:
    """Carry the case of what was matched over to the replacement."""
    return call("translate.match_case", {"matched": matched, "replacement": replacement})


def order_rules(rules: Sequence[Rule]) -> list[Rule]:
    """Most specific first: priority, then pattern length, then file order."""
    return [rules[index] for index in call("translate.order_rules", {"rules": rules})]


def apply_rules(text: str, rules: Sequence[Rule]) -> str:
    """Apply every rule once, most specific first, freezing what it replaced.

    Without freezing, ``('brancas está', 'brancas estão')`` would rewrite the
    output of ``('Rei das brancas estão', 'Rei das brancas está')`` and the
    result would depend on which was typed first.
    """
    if not text or not rules:
        return text or ""
    return call("translate.apply_rules", {"text": text, "rules": rules})


def untranslated_terms(translated: str, rules: Sequence[Rule]) -> list[Rule]:
    """Suggestion rules whose English pattern is still visible in *translated*.

    That is the most common failure of a translation service on chess prose:
    it leaves the term as it found it. Nothing is changed; the caller reports.
    """
    left = call("translate.untranslated_terms", {"text": translated, "rules": rules})
    return [rules[index] for index in left]


def _rules(rows: list[dict[str, Any]]) -> list[Rule]:
    return [Rule(**row) for row in rows]


#: The terminology the program ships with: English to each target language, as
#: suggestions. The table itself is in the core: ``translate/seed.rs``.
SEED_RULES: tuple[Rule, ...] = tuple(_rules(call("translate.seed_rules")))
