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
import re
from collections.abc import Iterable, Sequence
from dataclasses import dataclass
from functools import lru_cache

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
SCOPE_ALL = "*"

# The names a glossary file may use for its list and its default scope.  The
# accented spelling is the one older files were written with, and a file is
# something people keep for years.
_RULES_VARIABLES = {"substituições", "substituicoes", "rules"}
_SCOPE_VARIABLES = {"escopo", "escopo_padrao", "scope", "default_scope"}

# How a kind may be spelled in a hand-edited file.  ``automatico`` without the
# accent is the easiest mistake to make, and silently turning it into a
# suggestion would stop the rule from running without a word of warning.
_KIND_ALIASES = {
    "cleanup": "cleanup", "clean": "cleanup", "limpeza": "cleanup", "limpar": "cleanup",
    "automatic": "automatic", "auto": "automatic", "automatica": "automatic",
    "automática": "automatic", "automatico": "automatic", "automático": "automatic",
    "suggestion": "suggestion", "sugestao": "suggestion", "sugestão": "suggestion",
    "sugestões": "suggestion",
}

_SQUARES = tuple(f"{file}{rank}" for file in "abcdefgh" for rank in "12345678")


@dataclass(frozen=True)
class Rule:
    pattern: str
    replacement: str
    kind: str = "suggestion"
    priority: int = 0
    scope: str = ""


# --------------------------------------------------------------------------
# Scope
# --------------------------------------------------------------------------


def _normalise_language(value: str) -> str:
    return (value or "").strip().lower().replace("_", "-")


def scope_matches(scope: str, source: str | None = None, target: str | None = None) -> bool:
    """Does a rule with *scope* apply to the (*source*, *target*) pair?

    An empty or ``'*'`` scope applies everywhere. A bare language is a target
    language; ``'en>pt'`` is a direction. An unknown target (``None``) keeps
    target-scoped rules, because the caller that does not know the language
    is a tool that wants to see everything, not one that wants nothing.
    Region tags are ignored: ``'pt'`` covers ``'pt-br'``.
    """
    scope = _normalise_language(scope)
    if not scope or scope == SCOPE_ALL:
        return True
    source = _normalise_language(source or "")
    target = _normalise_language(target or "")
    if ">" in scope:
        wanted_source, wanted_target = (part.strip() for part in scope.split(">", 1))
        if wanted_source and source and not _same_language(wanted_source, source):
            return False
        return not (wanted_target and target and not _same_language(wanted_target, target))
    return not target or _same_language(scope, target)


def _same_language(a: str, b: str) -> bool:
    return a.split("-", 1)[0] == b.split("-", 1)[0]


# --------------------------------------------------------------------------
# Parsing
# --------------------------------------------------------------------------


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

    rules: list[Rule] = []
    for item in entries:
        rule = _rule_from_entry(item, default_scope)
        if rule is not None:
            rules.append(rule)
    return rules


def _rule_from_entry(item: object, default_scope: str) -> Rule | None:
    if not isinstance(item, (list, tuple)) or not 2 <= len(item) <= 5:
        return None
    pattern = str(item[0] or "")
    replacement = str(item[1] if item[1] is not None else "")
    if not pattern:
        return None
    kind = str(item[2] or "suggestion").strip().lower() if len(item) > 2 else "suggestion"
    kind = _KIND_ALIASES.get(kind, "suggestion")
    try:
        priority = int(item[3]) if len(item) > 3 and item[3] is not None else 0
    except (TypeError, ValueError):
        priority = 0
    scope = str(item[4]).strip() if len(item) > 4 and item[4] is not None else default_scope
    return Rule(pattern, replacement, kind, priority, scope)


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
    lines = []
    if default_scope:
        lines.append(f"escopo = {default_scope!r}\n")
    lines.append("substituicoes = [")
    for rule in rules:
        fields: list[object] = [rule.pattern, rule.replacement]
        scope = rule.scope if rule.scope != default_scope else None
        if rule.kind != "suggestion" or rule.priority or scope is not None:
            fields.append(rule.kind)
        if rule.priority or scope is not None:
            fields.append(rule.priority)
        if scope is not None:
            fields.append(scope)
        lines.append("    (" + ", ".join(repr(field) for field in fields) + "),")
    lines.append("]")
    return "\n".join(lines) + "\n"


# --------------------------------------------------------------------------
# Selection
# --------------------------------------------------------------------------


def expand_square_placeholder(rule: Rule) -> list[Rule]:
    """A rule with ``@casa@`` in its pattern stands for 64 literal rules."""
    if SQUARE_PLACEHOLDER not in rule.pattern:
        return [rule]
    return [
        Rule(
            rule.pattern.replace(SQUARE_PLACEHOLDER, square),
            rule.replacement.replace(SQUARE_PLACEHOLDER, square),
            rule.kind,
            rule.priority,
            rule.scope,
        )
        for square in _SQUARES
    ]


def merge_rules(user_rules: Sequence[Rule], seed_rules: Sequence[Rule]) -> list[Rule]:
    """The user's rules, then the seed rules they did not override.

    A user rule with the same pattern and an overlapping scope discards the
    seed's: what the translator wrote is theirs, and a shipped guess must
    never win over it.
    """
    taken = {(rule.pattern, _normalise_language(rule.scope)) for rule in user_rules}
    unscoped = {rule.pattern for rule in user_rules if not rule.scope or rule.scope == SCOPE_ALL}
    merged = list(user_rules)
    for rule in seed_rules:
        if rule.pattern in unscoped:
            continue
        if (rule.pattern, _normalise_language(rule.scope)) in taken:
            continue
        merged.append(rule)
    return merged


def rules_for(
    rules: Iterable[Rule],
    *,
    kind: str,
    source: str | None = None,
    target: str | None = None,
) -> list[Rule]:
    """The rules of one *kind* that apply to a language pair, expanded."""
    selected: list[Rule] = []
    for rule in rules:
        if rule.kind != kind or not scope_matches(rule.scope, source, target):
            continue
        selected.extend(expand_square_placeholder(rule))
    return selected


# --------------------------------------------------------------------------
# Application
# --------------------------------------------------------------------------


def _is_word_char(char: str) -> bool:
    return bool(char) and (char.isalnum() or char == "_")


@lru_cache(maxsize=32768)
def _compiled(pattern: str) -> re.Pattern[str]:
    # Searched on the original text, never on ``text.lower()``: lower-casing
    # does not preserve length in Unicode, and an index taken from the folded
    # text lands in the wrong place on the real one.
    flags = re.IGNORECASE if pattern == pattern.lower() else 0
    return re.compile(re.escape(pattern), flags)


def find_matches(text: str, pattern: str) -> list[tuple[int, int]]:
    """Disjoint, ordered spans where *pattern* occurs as a whole word.

    A pattern that starts or ends in a word character must not match inside
    another word (``pin`` must not hit ``opinion``); a pattern that starts or
    ends in punctuation may sit against anything.
    """
    if not text or not pattern:
        return []
    regex = _compiled(pattern)
    spans = []
    position = 0
    while position <= len(text):
        found = regex.search(text, position)
        if found is None:
            break
        start, end = found.span()
        if _bounded(text, start, end, pattern):
            spans.append((start, end))
            position = end if end > start else start + 1
        else:
            position = start + 1
    return spans


def _bounded(text: str, start: int, end: int, pattern: str) -> bool:
    if _is_word_char(pattern[0]) and start > 0 and _is_word_char(text[start - 1]):
        return False
    return not (_is_word_char(pattern[-1]) and end < len(text) and _is_word_char(text[end]))


def match_case(matched: str, replacement: str) -> str:
    """Carry the case of what was matched over to the replacement."""
    if not matched or not replacement:
        return replacement
    letters = [char for char in matched if char.isalpha()]
    if letters and all(char.isupper() for char in letters) and len(letters) > 1:
        return replacement.upper()
    if letters and letters[0].isupper():
        return replacement[:1].upper() + replacement[1:]
    return replacement


def order_rules(rules: Sequence[Rule]) -> list[Rule]:
    """Most specific first: priority, then pattern length, then file order."""
    return [
        rule
        for _, rule in sorted(
            enumerate(rules),
            key=lambda pair: (-pair[1].priority, -len(pair[1].pattern), pair[0]),
        )
    ]


def apply_rules(text: str, rules: Sequence[Rule]) -> str:
    """Apply every rule once, most specific first, freezing what it replaced.

    Without freezing, ``('brancas está', 'brancas estão')`` would rewrite the
    output of ``('Rei das brancas estão', 'Rei das brancas está')`` and the
    result would depend on which was typed first.
    """
    if not text or not rules:
        return text or ""
    segments: list[tuple[str, bool]] = [(text, False)]
    for rule in order_rules(rules):
        updated: list[tuple[str, bool]] = []
        for chunk, frozen in segments:
            if frozen or not chunk:
                updated.append((chunk, frozen))
                continue
            spans = find_matches(chunk, rule.pattern)
            if not spans:
                updated.append((chunk, frozen))
                continue
            last = 0
            for start, end in spans:
                if start > last:
                    updated.append((chunk[last:start], False))
                updated.append((match_case(chunk[start:end], rule.replacement), True))
                last = end
            if last < len(chunk):
                updated.append((chunk[last:], False))
        segments = updated
    return "".join(chunk for chunk, _ in segments)


def untranslated_terms(translated: str, rules: Sequence[Rule]) -> list[Rule]:
    """Suggestion rules whose English pattern is still visible in *translated*.

    That is the most common failure of a translation service on chess prose:
    it leaves the term as it found it. Nothing is changed; the caller reports.
    """
    return [rule for rule in order_rules(rules) if find_matches(translated, rule.pattern)]


# --------------------------------------------------------------------------
# Seed: the terminology the program ships with
# --------------------------------------------------------------------------

# Every seed rule goes from English to a target language and is a suggestion.
# English patterns cannot match Portuguese or Italian prose by accident, so a
# seed rule can never corrupt a translation that was already right; and a
# suggestion is never applied, only reported. Gaps are deliberate: where the
# established term was not certain, no rule is better than a wrong one.
_SEED = {
    "king": {"pt": "rei", "es": "rey", "fr": "roi", "de": "König", "it": "re", "ru": "король"},
    "queen": {"pt": "dama", "es": "dama", "fr": "dame", "de": "Dame", "it": "donna", "ru": "ферзь"},
    "rook": {"pt": "torre", "es": "torre", "fr": "tour", "de": "Turm", "it": "torre", "ru": "ладья"},
    "rooks": {"pt": "torres", "es": "torres", "fr": "tours", "de": "Türme", "it": "torri", "ru": "ладьи"},
    "bishop": {"pt": "bispo", "es": "alfil", "fr": "fou", "de": "Läufer", "it": "alfiere", "ru": "слон"},
    "bishops": {"pt": "bispos", "es": "alfiles", "fr": "fous", "de": "Läufer", "it": "alfieri", "ru": "слоны"},
    "knight": {"pt": "cavalo", "es": "caballo", "fr": "cavalier", "de": "Springer", "it": "cavallo", "ru": "конь"},
    "knights": {"pt": "cavalos", "es": "caballos", "fr": "cavaliers", "de": "Springer", "it": "cavalli", "ru": "кони"},
    "pawn": {"pt": "peão", "es": "peón", "fr": "pion", "de": "Bauer", "it": "pedone", "ru": "пешка"},
    "pawns": {"pt": "peões", "es": "peones", "fr": "pions", "de": "Bauern", "it": "pedoni", "ru": "пешки"},
    "White": {"pt": "as brancas", "es": "las blancas", "fr": "les blancs", "de": "Weiß", "it": "il bianco", "ru": "белые"},
    "Black": {"pt": "as pretas", "es": "las negras", "fr": "les noirs", "de": "Schwarz", "it": "il nero", "ru": "чёрные"},
    "check": {"pt": "xeque", "es": "jaque", "fr": "échec", "de": "Schach", "it": "scacco", "ru": "шах"},
    "checkmate": {"pt": "xeque-mate", "es": "jaque mate", "fr": "échec et mat", "de": "Schachmatt", "it": "scacco matto", "ru": "мат"},
    "stalemate": {"pt": "rei afogado", "es": "ahogado", "fr": "pat", "de": "Patt", "it": "stallo", "ru": "пат"},
    "castling": {"pt": "roque", "es": "enroque", "fr": "roque", "de": "Rochade", "it": "arrocco", "ru": "рокировка"},
    "draw": {"pt": "empate", "es": "tablas", "fr": "partie nulle", "de": "Remis", "it": "patta", "ru": "ничья"},
    "resigns": {"pt": "abandona", "es": "abandona", "fr": "abandonne", "de": "gibt auf", "it": "abbandona", "ru": "сдаётся"},
    "square": {"pt": "casa", "es": "casilla", "fr": "case", "de": "Feld", "it": "casa", "ru": "поле"},
    "file": {"pt": "coluna", "es": "columna", "fr": "colonne", "de": "Linie", "it": "colonna", "ru": "вертикаль"},
    "rank": {"pt": "fileira", "es": "fila", "fr": "rangée", "de": "Reihe", "it": "traversa", "ru": "горизонталь"},
    "open file": {"pt": "coluna aberta", "es": "columna abierta", "fr": "colonne ouverte", "de": "offene Linie", "it": "colonna aperta"},
    "kingside": {"pt": "ala do rei", "es": "flanco de rey", "fr": "aile roi", "de": "Königsflügel", "it": "ala di re"},
    "queenside": {"pt": "ala da dama", "es": "flanco de dama", "fr": "aile dame", "de": "Damenflügel", "it": "ala di donna"},
    "pin": {"pt": "cravada", "es": "clavada", "fr": "clouage", "de": "Fesselung", "it": "inchiodatura", "ru": "связка"},
    "fork": {"pt": "garfo", "es": "horquilla", "fr": "fourchette", "de": "Gabel", "it": "forchetta", "ru": "вилка"},
    "skewer": {"pt": "espeto", "es": "enfilada", "de": "Spieß", "it": "infilata"},
    "sacrifice": {"pt": "sacrifício", "es": "sacrificio", "de": "Opfer", "it": "sacrificio", "ru": "жертва"},
    "discovered check": {"pt": "xeque descoberto", "es": "jaque descubierto", "de": "Abzugsschach", "it": "scacco di scoperta"},
    "opening": {"pt": "abertura", "es": "apertura", "fr": "ouverture", "de": "Eröffnung", "it": "apertura", "ru": "дебют"},
    "middlegame": {"pt": "meio-jogo", "es": "medio juego", "fr": "milieu de partie", "de": "Mittelspiel", "it": "medio gioco", "ru": "миттельшпиль"},
    "endgame": {"pt": "final", "es": "final", "fr": "finale", "de": "Endspiel", "it": "finale", "ru": "эндшпиль"},
    "passed pawn": {"pt": "peão passado", "es": "peón pasado", "fr": "pion passé", "de": "Freibauer", "it": "pedone passato"},
    "isolated pawn": {"pt": "peão isolado", "es": "peón aislado", "fr": "pion isolé", "de": "isolierter Bauer", "it": "pedone isolato"},
    "doubled pawns": {"pt": "peões dobrados", "es": "peones doblados", "fr": "pions doublés", "de": "Doppelbauern", "it": "pedoni doppiati"},
    "outpost": {"pt": "posto avançado", "es": "puesto avanzado", "de": "Stützpunkt", "it": "avamposto"},
    "initiative": {"pt": "iniciativa", "es": "iniciativa", "de": "Initiative", "it": "iniziativa", "ru": "инициатива"},
    "counterplay": {"pt": "contrajogo", "es": "contrajuego", "fr": "contre-jeu", "de": "Gegenspiel", "it": "controgioco"},
    "blunder": {"pt": "erro grave", "es": "error grave", "fr": "gaffe", "de": "grober Fehler", "it": "errore grave"},
    "threat": {"pt": "ameaça", "es": "amenaza", "fr": "menace", "de": "Drohung", "it": "minaccia", "ru": "угроза"},
    "advantage": {"pt": "vantagem", "es": "ventaja", "fr": "avantage", "de": "Vorteil", "it": "vantaggio", "ru": "преимущество"},
}

SEED_RULES: tuple[Rule, ...] = tuple(
    Rule(term, translation, "suggestion", 0, language)
    for term, by_language in _SEED.items()
    for language, translation in by_language.items()
)
