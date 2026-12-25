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

The run itself is the core's (``translate/run.rs``), which calls back here for
the service, the cache and the progress bar.
"""

from __future__ import annotations

from collections.abc import Callable, Iterable, MutableMapping, Sequence
from dataclasses import dataclass, field
from typing import Any

from sigil_chess._core import call, translate_run
from sigil_chess.core.game import Game
from sigil_chess.core.glossary import Rule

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


# Between comments of one batch.  Chosen because no chess comment contains it,
# and a service leaves it alone; the split tolerates whitespace changes.
BATCH_SEPARATOR = " ||| "


def protect_chess_text(text: str) -> tuple[str, dict[str, str]]:
    """Replace chess notation in *text* with stable translation sentinels."""
    protected, tokens = call("translate.protect_chess_text", {"text": text})
    return protected, {f"⟦{index}⟧": token for index, token in enumerate(tokens)}


def verify_sentinels(text: str, expected: int) -> None:
    """Fail closed unless sentinels ``0 .. expected-1`` each appear exactly once.

    A missing one is a token the service ate; a duplicated one is a token it
    invented; an unknown index is a neighbour's sentinel leaking across a
    batch boundary.
    """
    problem = call("translate.sentinel_problem", {"text": text, "expected": expected})
    if problem:
        raise TranslationIntegrityError(problem)


def substitute_sentinels(text: str, values: Sequence[str]) -> str:
    """Replace every sentinel in *text* by ``values[index]``."""
    return call("translate.substitute_sentinels", {"text": text, "values": values})


def restore_chess_text(text: str, protected: dict[str, str]) -> str:
    """Restore sentinels and fail closed if the service changed one."""
    verify_sentinels(text, len(protected))
    values = [protected[f"⟦{index}⟧"] for index in range(len(protected))]
    return substitute_sentinels(text, values)


def split_long_text(text: str, max_chars: int) -> list[str]:
    """Cut *text* at sentence ends so no piece exceeds *max_chars*.

    A single sentence longer than the limit is cut between words; the join is
    a space, which is what either boundary was.  ``max_chars`` of zero means
    no cutting.
    """
    return call("translate.split_long_text", {"text": text, "max_chars": max_chars})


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
    sizes = [len(text) for text in texts]
    return call("translate.batch_groups", {"sizes": sizes, "max_chars": max_chars})


def join_batch(texts: Sequence[str]) -> str:
    return BATCH_SEPARATOR.join(texts)


def split_batch(translated: str, expected: int) -> list[str] | None:
    """Split a batch answer back, or ``None`` when it does not line up.

    Nothing blank is ever sent, so a blank part means the service moved its
    text into a neighbour -- as misaligned as a wrong count.
    """
    return call("translate.split_batch", {"text": translated, "expected": expected})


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


def apply_translations(games: Iterable[Game], translations: dict[str, str]) -> None:
    """Write *translations* into the games in place."""
    for game in games:
        for owner in (game, *game.all_moves()):
            for attribute in ("comment_before", "comment_after"):
                value = getattr(owner, attribute)
                setattr(owner, attribute, translations.get(value, value))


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
) -> tuple[dict[str, str], TranslationReport]:
    """Translate distinct *texts*; returns ``(original -> translation, report)``.

    *translator* takes one request text and returns its translation, raising
    :class:`TranslationServiceError` when the service cannot answer.  Any other
    exception it raises (a cancellation, say) propagates untouched.

    *cache* maps originals to finished translations and is filled as the run
    goes; a persistent mapping makes a rerun free.  *progress* is called once
    per distinct text as it is resolved, with ``(done, total, original)``.

    A text longer than *max_batch_chars* is cut between sentences and sent in
    pieces; a failed piece fails the whole text.  A failed text is absent from
    the result and present in the report; the caller leaves it as it was.
    When *max_consecutive_failures* requests in a row get no answer,
    :class:`TranslationAborted` is raised with the partial result and report
    attached.
    """
    return run_translation(
        {
            "texts": [text for text in texts if text],
            "glossary": glossary,
            "source": source,
            "target": target,
            "max_batch_chars": max_batch_chars,
            "max_consecutive_failures": max_consecutive_failures,
        },
        translator,
        cache,
        progress,
    )


def run_translation(
    request: dict[str, Any],
    translator: Callable[[str], str],
    cache: MutableMapping[str, str] | None,
    progress: Callable[[int, int, str], None] | None,
) -> tuple[dict[str, str], TranslationReport]:
    """Run ``texts`` or document ``units`` through the core's pipeline."""
    reply = translate_run(request, translator, TranslationServiceError, cache, progress)
    counts = reply["report"]
    failures = [TranslationFailure(**failure) for failure in counts.pop("failures")]
    report = TranslationReport(failures=failures, **counts)
    if reply["aborted"]:
        raise TranslationAborted(reply["aborted"], reply["translations"], report)
    return reply["translations"], report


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
