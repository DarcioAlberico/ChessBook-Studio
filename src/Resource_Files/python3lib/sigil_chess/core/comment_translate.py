"""Translate chess prose without allowing a service to rewrite notation.

Translation providers are very good at prose and are not reliable at chess
notation.  In particular, a provider may turn ``Kf6`` into ``Rf6`` (or the
other way around) when it sees a sentence such as ``better Rf6``.  This module
replaces notation with opaque sentinels before translation and restores the
original spelling afterwards -- and the restore is verified, so a sentinel the
service dropped, duplicated or invented is caught rather than written out.

Around that core sits the pipeline a whole book needs:

* **glossary** rules before (``cleanup``) and after (``automatic``) the
  service, see :mod:`sigil_chess.core.glossary`;
* **batching**: many short comments travel in one request, separated by a
  marker, and are split back; a response that does not split evenly falls
  back to one request per comment;
* **failure isolation**: a comment the service cannot translate, or whose
  sentinels came back damaged, stays in the original language and is listed
  in the report -- one bad sentence no longer aborts a book;
* a **circuit breaker**: after a run of consecutive batches with no answer at
  all the problem is the connection, not the content, and the run stops;
* **quality warnings** per comment, see :mod:`sigil_chess.core.translation_qa`.

The notation inside comments stays in English on purpose.  Every SAN token in
the data model is English, and the book layout is where a target language is
applied; a PGN translated here still round-trips through every other tool.
"""

from __future__ import annotations

import re
from collections.abc import Callable, Iterable, MutableMapping, Sequence
from dataclasses import dataclass, field
from typing import Any

from sigil_chess.core.game import Game
from sigil_chess.core.glossary import Rule, apply_rules, rules_for
from sigil_chess.core.translation_qa import quality_warnings

__all__ = [
    "BATCH_SEPARATOR",
    "TranslationAborted",
    "TranslationFailure",
    "TranslationIntegrityError",
    "TranslationReport",
    "TranslationServiceError",
    "apply_translations",
    "batch_groups",
    "game_comments",
    "join_batch",
    "protect_chess_text",
    "restore_chess_text",
    "split_batch",
    "split_long_text",
    "substitute_sentinels",
    "translate_comment",
    "translate_game_comments",
    "translate_games",
    "translate_texts",
    "verify_sentinels",
]


class TranslationIntegrityError(RuntimeError):
    """The translation service modified or dropped a protected token."""


class TranslationServiceError(RuntimeError):
    """The service gave no usable answer for a request, after any retries."""


class TranslationAborted(RuntimeError):
    """The circuit breaker tripped.

    What was resolved before the trip is on the exception: ``translations``
    holds the finished comments and ``report`` the partial account of the run.
    """

    def __init__(
        self, message: str, translations: dict[str, str], report: TranslationReport
    ) -> None:
        super().__init__(message)
        self.translations = translations
        self.report = report


# The alternatives are deliberately conservative.  A token is protected only
# when it looks like chess notation, never an ordinary word.  This covers SAN,
# coordinate notation, castling, promotions, checks, mate and NAG/eval tags.
_CHESS_TOKEN = re.compile(
    r"(?<![A-Za-z0-9])(?:"
    r"\[%(?:eval|clk|emt|cal|csl|csl|[^\s\]]+)[^\]]*\]"
    r"|\$[0-9]+"
    r"|(?:O|0)-(?:O|0)(?:-(?:O|0))?[+#=!?]*"
    r"|[KQRBN][a-h]?[1-8]?x?[a-h][1-8](?:=[QRBN])?[+#=!?]*"
    r"|[a-h]x[a-h][1-8](?:=[QRBN])?[+#=!?]*"
    r"|[a-h][1-8](?:=[QRBN])?[+#=!?]*"
    r"|[a-h][1-8][a-h][1-8]"
    r"|\d+\.(?:\.\.)?"
    r")(?![A-Za-z0-9])"
)

# Mathematical white brackets around a number: not a word in any language, so
# there is nothing in it to translate, and the number is trapped between the
# two halves.  The reader tolerates spaces a service may insert around the
# number; any other change is exactly what the verification exists to catch.
_SENTINEL = "⟦{index}⟧"
_SENTINEL_RE = re.compile(r"⟦\s*(\d+)\s*⟧")

# Between comments of one batch.  Chosen because no chess comment contains it,
# and a service leaves it alone; the split tolerates whitespace changes.
BATCH_SEPARATOR = " ||| "
_BATCH_SPLIT_RE = re.compile(r"\s*\|\|\|\s*")


def protect_chess_text(text: str) -> tuple[str, dict[str, str]]:
    """Replace chess notation in *text* with stable translation sentinels."""
    protected: dict[str, str] = {}

    def replace(match: re.Match[str]) -> str:
        key = _SENTINEL.format(index=len(protected))
        protected[key] = match.group(0)
        return key

    return _CHESS_TOKEN.sub(replace, text), protected


def verify_sentinels(text: str, expected: int) -> None:
    """Fail closed unless sentinels ``0 .. expected-1`` each appear exactly once.

    A missing one is a token the service ate; a duplicated one is a token it
    invented; an unknown index is a neighbour's sentinel leaking across a
    batch boundary.
    """
    found = sorted(int(index) for index in _SENTINEL_RE.findall(text))
    wanted = list(range(expected))
    if found != wanted:
        missing = sorted(set(wanted) - set(found))
        extra = sorted(set(found) - set(wanted))
        duplicated = sorted({index for index in found if found.count(index) > 1})
        raise TranslationIntegrityError(
            "translation changed protected tokens; "
            f"missing={missing}, extra={extra}, duplicated={duplicated}"
        )


def substitute_sentinels(text: str, values: Sequence[str]) -> str:
    """Replace every sentinel in *text* by ``values[index]``."""
    return _SENTINEL_RE.sub(lambda match: values[int(match.group(1))], text)


def restore_chess_text(text: str, protected: dict[str, str]) -> str:
    """Restore sentinels and fail closed if the service changed one."""
    verify_sentinels(text, len(protected))
    values = [protected[_SENTINEL.format(index=index)] for index in range(len(protected))]
    return substitute_sentinels(text, values)


_SENTENCE_END_RE = re.compile(r"(?<=[.!?;:])\s+")


def split_long_text(text: str, max_chars: int) -> list[str]:
    """Cut *text* at sentence ends so no piece exceeds *max_chars*.

    A single sentence longer than the limit is cut at the limit; the join is a
    space, which is what the sentence boundary was.  ``max_chars`` of zero
    means no cutting.
    """
    if max_chars <= 0 or len(text) <= max_chars:
        return [text]
    pieces: list[str] = []
    current = ""
    for sentence in _SENTENCE_END_RE.split(text):
        if not sentence:
            continue
        if len(sentence) > max_chars:
            if current:
                pieces.append(current)
                current = ""
            pieces.extend(
                sentence[start : start + max_chars] for start in range(0, len(sentence), max_chars)
            )
            continue
        candidate = sentence if not current else f"{current} {sentence}"
        if len(candidate) <= max_chars:
            current = candidate
        else:
            pieces.append(current)
            current = sentence
    if current:
        pieces.append(current)
    return pieces


def translate_comment(
    text: str,
    translator: Callable[[str], str],
) -> str:
    """Translate one comment while preserving every protected chess token."""
    if not text.strip():
        return text
    protected_text, protected = protect_chess_text(text)
    if not protected:
        return translator(text)
    translated = translator(protected_text)
    return restore_chess_text(translated, protected)


# --------------------------------------------------------------------------
# Batching
# --------------------------------------------------------------------------


def batch_groups(texts: Sequence[str], max_chars: int) -> list[list[int]]:
    """Indices of *texts* grouped so each joined batch stays under *max_chars*.

    A text longer than the limit on its own travels alone; the service layer
    is expected to cope with one long text (or to fail it, which is reported
    for that comment only).  ``max_chars`` of zero disables batching.
    """
    if max_chars <= 0:
        return [[index] for index in range(len(texts))]
    groups: list[list[int]] = []
    current: list[int] = []
    length = 0
    separator = len(BATCH_SEPARATOR)
    for index, text in enumerate(texts):
        size = len(text)
        extra = separator if current else 0
        if size > max_chars:
            if current:
                groups.append(current)
            groups.append([index])
            current, length = [], 0
        elif length + extra + size > max_chars:
            groups.append(current)
            current, length = [index], size
        else:
            current.append(index)
            length += extra + size
    if current:
        groups.append(current)
    return groups


def join_batch(texts: Sequence[str]) -> str:
    return BATCH_SEPARATOR.join(texts)


def split_batch(translated: str, expected: int) -> list[str] | None:
    """Split a batch answer back, or ``None`` when the count does not match."""
    if expected == 1:
        return [translated.strip()]
    parts = [part.strip() for part in _BATCH_SPLIT_RE.split(translated)]
    if len(parts) == expected:
        return parts
    return None


# --------------------------------------------------------------------------
# Pipeline
# --------------------------------------------------------------------------


@dataclass
class TranslationFailure:
    text: str
    reason: str


@dataclass
class TranslationReport:
    """What a run did, comment by comment, for the summary and the QA file."""

    #: Distinct comments the run had to resolve.
    total: int = 0
    #: Answered from the cache without a request.
    cached: int = 0
    #: Sent to the service and translated.
    translated: int = 0
    #: Emptied by a cleanup rule; written as an empty comment.
    cleaned_empty: int = 0
    #: Requests made to the service, batches and fallbacks included.
    requests: int = 0
    #: Batches whose answer did not split evenly and were retried one by one.
    misaligned_batches: int = 0
    #: Texts left alone because they are not in the source language's script.
    skipped: int = 0
    failures: list[TranslationFailure] = field(default_factory=list)
    #: original comment -> warning sentences.
    warnings: dict[str, list[str]] = field(default_factory=dict)
    aborted: bool = False

    @property
    def failed(self) -> int:
        return len(self.failures)

    @property
    def flagged(self) -> int:
        return len(self.warnings)


def game_comments(games: Iterable[Game]) -> list[str]:
    """Every distinct non-empty comment of *games*, in reading order."""
    seen: dict[str, None] = {}
    for game in games:
        for value in _comment_values(game):
            if value:
                seen.setdefault(value, None)
    return list(seen)


def _comment_values(game: Game) -> list[str]:
    values = [game.comment_before, game.comment_after]
    for move in game.all_moves():
        values.append(move.comment_before)
        values.append(move.comment_after)
    return values


def apply_translations(games: Iterable[Game], translations: dict[str, str]) -> int:
    """Write *translations* into the games in place; returns comments changed."""
    changed = 0
    for game in games:
        for attribute in ("comment_before", "comment_after"):
            changed += _assign(game, attribute, translations)
        for move in game.all_moves():
            for attribute in ("comment_before", "comment_after"):
                changed += _assign(move, attribute, translations)
    return changed


def _assign(owner: object, attribute: str, translations: dict[str, str]) -> int:
    value = getattr(owner, attribute)
    if value and value in translations and translations[value] != value:
        setattr(owner, attribute, translations[value])
        return 1
    return 0


def translate_texts(
    texts: Sequence[str],
    translator: Callable[[str], str],
    *,
    cache: MutableMapping[str, str] | None = None,
    glossary: Sequence[Rule] = (),
    source: str | None = None,
    target: str | None = None,
    max_batch_chars: int = 4500,
    max_consecutive_failures: int = 3,
    progress: Callable[[int, int, str], None] | None = None,
    protect: Callable[[str], tuple[str, Any]] = protect_chess_text,
    restore: Callable[[str, Any], str] = restore_chess_text,
) -> tuple[dict[str, str], TranslationReport]:
    """Translate distinct *texts*; returns ``(original -> translation, report)``.

    *translator* takes one request text and returns its translation, raising
    :class:`TranslationServiceError` when the service cannot answer.  Any other
    exception it raises (a cancellation, say) propagates untouched.

    *cache* maps originals to finished translations and is filled as the run
    goes; a persistent mapping makes a rerun free.  *progress* is called once
    per distinct text as it is resolved, with ``(done, total, original)``.

    *protect* turns a text into what the service sees plus whatever *restore*
    needs to put the protected parts back; the defaults hide chess notation.
    *restore* raises :class:`TranslationIntegrityError` when the answer does
    not carry every protected part back, which fails that text only.

    A text longer than *max_batch_chars* is cut at sentence ends and sent in
    pieces; a failed piece fails the whole text.  A failed text is absent from
    the result and present in the report; the caller leaves it as it was.
    When *max_consecutive_failures* batches in a row get no answer,
    :class:`TranslationAborted` is raised with the partial result and report
    attached.
    """
    memo = cache if cache is not None else {}
    cleanup = rules_for(glossary, kind="cleanup", source=source, target=target)
    automatic = rules_for(glossary, kind="automatic", source=source, target=target)
    suggestions = rules_for(glossary, kind="suggestion", source=source, target=target)

    unique = list(dict.fromkeys(value for value in texts if value and value.strip()))
    report = TranslationReport(total=len(unique))
    result: dict[str, str] = {}
    done = 0

    def resolved(original: str, translation: str | None, *, store: bool = True) -> None:
        nonlocal done
        done += 1
        if translation is not None:
            result[original] = translation
            if store:
                memo[original] = translation
            warnings = quality_warnings(
                original, translation, source=source, target=target, suggestions=suggestions
            )
            if warnings:
                report.warnings[original] = warnings
        if progress is not None:
            progress(done, report.total, original)

    entries: list[_Entry] = []
    for original in unique:
        cached = memo.get(original)
        if cached is not None:
            report.cached += 1
            resolved(original, cached, store=False)
            continue
        cleaned = " ".join(apply_rules(original, cleanup).split())
        if not cleaned:
            report.cleaned_empty += 1
            resolved(original, "")
            continue
        protected_text, tokens = protect(cleaned)
        pieces = split_long_text(protected_text, max_batch_chars)
        entries.append(_Entry(original, tokens, pieces, [None] * len(pieces)))

    def fail(entry: _Entry, reason: str) -> None:
        if entry.failed:
            return
        entry.failed = True
        report.failures.append(TranslationFailure(entry.original, reason))
        resolved(entry.original, None)

    def deliver(entry: _Entry, index: int, answer: str) -> None:
        if entry.failed:
            return
        entry.answers[index] = answer
        if any(part is None for part in entry.answers):
            return
        joined = apply_rules(" ".join(part or "" for part in entry.answers), automatic)
        try:
            restored = restore(joined, entry.tokens)
        except TranslationIntegrityError as exc:
            fail(entry, str(exc))
            return
        report.translated += 1
        resolved(entry.original, restored)

    def request(text: str) -> tuple[str | None, str]:
        """``(answer, reason)``: one of the two is empty."""
        report.requests += 1
        try:
            answer = translator(text)
        except TranslationServiceError as exc:
            return None, str(exc) or "sem resposta do serviço"
        if answer is None or not str(answer).strip():
            return None, "resposta vazia do serviço"
        return str(answer), ""

    flat = [(entry, index, piece) for entry in entries for index, piece in enumerate(entry.pieces)]
    consecutive = 0
    groups = batch_groups([piece for _, _, piece in flat], max_batch_chars)
    for position, group in enumerate(groups):
        items = [flat[index] for index in group]
        answer, reason = request(join_batch([piece for _, _, piece in items]))
        if answer is None:
            consecutive += 1
            for entry, _, _ in items:
                fail(entry, reason)
            if consecutive >= max_consecutive_failures:
                report.aborted = True
                for later in groups[position + 1 :]:
                    for index in later:
                        fail(flat[index][0], "não enviado: execução abortada")
                raise TranslationAborted(
                    f"{consecutive} lotes seguidos sem resposta do serviço de tradução",
                    result,
                    report,
                )
            continue

        consecutive = 0
        parts = split_batch(answer, len(items))
        if parts is not None:
            for (entry, index, _), part in zip(items, parts, strict=True):
                deliver(entry, index, part)
            continue

        # The answer came back but does not split into as many parts as went
        # in: the service merged or split a separator.  One request per
        # piece is the only safe realignment.
        report.misaligned_batches += 1
        for entry, index, piece in items:
            if entry.failed:
                continue
            single, reason = request(piece)
            if single is None:
                fail(entry, reason)
            else:
                deliver(entry, index, single)

    return result, report


@dataclass
class _Entry:
    """One text on its way through the service, possibly in pieces."""

    original: str
    tokens: Any
    pieces: list[str]
    answers: list[str | None]
    failed: bool = False


def translate_games(
    games: Sequence[Game],
    translator: Callable[[str], str],
    **options: object,
) -> tuple[dict[str, str], TranslationReport]:
    """Translate every comment of *games* in place; see :func:`translate_texts`.

    Comments are collected across all games first, so a sentence repeated in
    twelve games ("Diagram", a recurring caption) is sent once.  Failed
    comments keep their original text.  On :class:`TranslationAborted` the
    comments resolved before the abort are still written into the games.
    """
    comments = game_comments(games)
    try:
        translations, report = translate_texts(comments, translator, **options)  # type: ignore[arg-type]
    except TranslationAborted as exc:
        apply_translations(games, exc.translations)
        raise
    apply_translations(games, translations)
    return translations, report


def translate_game_comments(
    game: Game,
    translator: Callable[[str], str],
    *,
    cache: MutableMapping[str, str] | None = None,
    progress: Callable[[int, int, str], None] | None = None,
) -> Game:
    """Translate all prose comments in a game, including every variation.

    The game is edited in place and returned for convenient pipeline use.
    This is the one-game, one-request-per-comment form kept for callers that
    supply their own translator; :func:`translate_games` is the batched one.
    """
    translate_games([game], translator, cache=cache, progress=progress, max_batch_chars=0)
    return game
