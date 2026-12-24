from itertools import pairwise

import pytest

from sigil_chess.core.comment_translate import (
    BATCH_SEPARATOR,
    TranslationAborted,
    TranslationIntegrityError,
    TranslationServiceError,
    batch_groups,
    game_comments,
    join_batch,
    protect_chess_text,
    restore_chess_text,
    split_batch,
    split_long_text,
    translate_comment,
    translate_game_comments,
    translate_games,
    translate_texts,
)
from sigil_chess.core.game import Game, Move
from sigil_chess.core.glossary import Rule

# --------------------------------------------------------------------------
# Protection
# --------------------------------------------------------------------------


def test_protection_keeps_king_and_rook_spelling_distinct():
    source = "The better Rf6 is safer than Kf6. Try Qxf7+ and e8=Q! $1."
    protected, tokens = protect_chess_text(source)

    assert "Rf6" not in protected
    assert "Kf6" not in protected
    assert restore_chess_text(protected, tokens) == source


def test_sentinel_is_not_a_word_and_tolerates_inserted_spaces():
    protected, tokens = protect_chess_text("Play Rf6 then Kf6.")

    assert "⟦0⟧" in protected
    spaced = protected.replace("⟦0⟧", "⟦ 0 ⟧")
    assert restore_chess_text(spaced, tokens) == "Play Rf6 then Kf6."


def test_translation_restores_original_notation_after_service_changes_prose():
    source = "The better Rf6 is safer than Kf6."

    def fake_translate(value):
        return value.replace("The better", "La melhor").replace("is safer than", "é mais segura que")

    assert translate_comment(source, fake_translate) == "La melhor Rf6 é mais segura que Kf6."


def test_integrity_error_when_service_drops_token():
    protected, tokens = protect_chess_text("Play Rf6!")
    broken = protected.replace("⟦0⟧", "")

    with pytest.raises(TranslationIntegrityError, match="missing"):
        restore_chess_text(broken, tokens)


def test_integrity_error_when_service_duplicates_or_invents_token():
    protected, tokens = protect_chess_text("Play Rf6!")

    with pytest.raises(TranslationIntegrityError, match="duplicated"):
        restore_chess_text(protected + " ⟦0⟧", tokens)
    with pytest.raises(TranslationIntegrityError, match="extra"):
        restore_chess_text(protected + " ⟦7⟧", tokens)
    with pytest.raises(TranslationIntegrityError):
        restore_chess_text("leaked ⟦0⟧", {})


# --------------------------------------------------------------------------
# Batching
# --------------------------------------------------------------------------


def test_batch_groups_respect_the_limit_and_isolate_oversized_texts():
    texts = ["aaaa", "bbbb", "c" * 30, "dd", "ee"]

    assert batch_groups(texts, 13) == [[0, 1], [2], [3, 4]]
    assert batch_groups(texts, 0) == [[0], [1], [2], [3], [4]]
    assert batch_groups([], 100) == []


def test_split_batch_tolerates_whitespace_changes_and_detects_misalignment():
    joined = join_batch(["one", "two", "three"])
    assert BATCH_SEPARATOR in joined

    assert split_batch("um|||dois |||  três ", 3) == ["um", "dois", "três"]
    assert split_batch("um ||| dois", 3) is None
    assert split_batch("só um", 1) == ["só um"]


# --------------------------------------------------------------------------
# Pipeline
# --------------------------------------------------------------------------


def _pt(value):
    """A deterministic 'service' that translates a few English words."""
    return (
        value.replace("better", "melhor")
        .replace("Start with", "Comece com")
        .replace("White wins", "As brancas vencem")
    )


def test_translate_texts_batches_and_restores_each_comment():
    calls = []

    def service(text):
        calls.append(text)
        return _pt(text)

    texts = ["better Rf6", "Start with Kf6", "White wins after Nxe5+"]
    translations, report = translate_texts(texts, service, source="en", target="pt")

    assert len(calls) == 1
    assert calls[0].count("|||") == 2
    assert translations == {
        "better Rf6": "melhor Rf6",
        "Start with Kf6": "Comece com Kf6",
        "White wins after Nxe5+": "As brancas vencem after Nxe5+",
    }
    assert report.total == 3
    assert report.translated == 3
    assert report.requests == 1
    assert report.failed == 0


def test_misaligned_batch_falls_back_to_one_request_per_comment():
    calls = []

    def service(text):
        calls.append(text)
        if "|||" in text:
            return "tudo junto sem separador"
        return _pt(text)

    translations, report = translate_texts(["better Rf6", "better Kf6"], service)

    assert translations == {"better Rf6": "melhor Rf6", "better Kf6": "melhor Kf6"}
    assert report.misaligned_batches == 1
    assert report.requests == 3
    assert len(calls) == 3


def test_damaged_sentinel_fails_that_comment_only():
    def service(text):
        parts = text.split(BATCH_SEPARATOR)
        parts[0] = parts[0].replace("⟦0⟧", "")  # the service ate a move
        return BATCH_SEPARATOR.join(_pt(part) for part in parts)

    translations, report = translate_texts(["better Rf6", "better Kf6"], service)

    assert translations == {"better Kf6": "melhor Kf6"}
    assert report.failed == 1
    assert report.failures[0].text == "better Rf6"
    assert "missing" in report.failures[0].reason


def test_service_failure_is_isolated_and_counted():
    attempts = []

    def service(text):
        attempts.append(text)
        if len(attempts) == 1:
            raise TranslationServiceError("HTTP 500")
        return _pt(text)

    translations, report = translate_texts(
        ["better Rf6", "better Kf6"], service, max_batch_chars=0, max_consecutive_failures=5
    )

    assert translations == {"better Kf6": "melhor Kf6"}
    assert report.failed == 1
    assert report.failures[0].text == "better Rf6"
    assert report.failures[0].reason == "HTTP 500"
    assert report.translated == 1


def test_circuit_breaker_aborts_after_consecutive_failed_batches():
    def service(text):
        raise TranslationServiceError("timeout")

    with pytest.raises(TranslationAborted) as info:
        translate_texts(
            ["a Rf6", "b Rf6", "c Rf6", "d Rf6"],
            service,
            max_batch_chars=0,
            max_consecutive_failures=2,
        )

    report = info.value.report
    assert report.aborted is True
    assert report.requests == 2
    reasons = [failure.reason for failure in report.failures]
    assert reasons == ["timeout", "timeout", "não enviado: execução abortada", "não enviado: execução abortada"]


def test_cache_answers_without_a_request_and_is_filled():
    cache = {"better Rf6": "melhor Rf6"}
    calls = []

    def service(text):
        calls.append(text)
        return _pt(text)

    translations, report = translate_texts(["better Rf6", "better Kf6"], service, cache=cache)

    assert len(calls) == 1
    assert report.cached == 1
    assert cache == {"better Rf6": "melhor Rf6", "better Kf6": "melhor Kf6"}
    assert translations == cache


def test_glossary_cleanup_runs_before_and_automatic_after_the_service():
    seen = []

    def service(text):
        seen.append(text)
        return text.replace("better", "melhor").replace("king", "rei")

    glossary = [
        Rule("(D)", "", "cleanup"),
        Rule("×", "x", "automatic", 0, "*"),
        Rule("rei", "Rei", "automatic", 0, "pt"),
        Rule("rei", "REI", "automatic", 0, "it"),
    ]
    translations, report = translate_texts(
        ["better Rf6 (D) for the king", "(D)"], service, glossary=glossary, target="pt"
    )

    assert "(D)" not in seen[0]
    assert translations["better Rf6 (D) for the king"] == "melhor Rf6 for the Rei"
    assert translations["(D)"] == ""
    assert report.cleaned_empty == 1


def test_quality_warnings_are_collected_per_comment():
    def service(text):
        return text.replace("check", "cheque").replace("on the file", "no arquivo")

    original = "A check on the file after Rf6!? wins."
    translations, report = translate_texts([original], service, source="en", target="pt")

    assert translations[original] == "A cheque no arquivo after Rf6!? wins."
    assert original in report.warnings
    assert any("cheque" in warning for warning in report.warnings[original])
    assert any("arquivo" in warning for warning in report.warnings[original])


def test_progress_reports_every_distinct_comment_once():
    updates = []

    translate_texts(
        ["better Rf6", "better Rf6", "", "  ", "Start with Kf6"],
        _pt,
        progress=lambda done, total, value: updates.append((done, total, value)),
    )

    assert updates == [(1, 2, "better Rf6"), (2, 2, "Start with Kf6")]


# --------------------------------------------------------------------------
# Games
# --------------------------------------------------------------------------


def _game():
    move = Move(san="Rf6", comment_after="better Rf6")
    variation = Move(san="Kf6", comment_after="better Rf6")
    move.variations = [[variation]]
    return Game(moves=[move], comment_before="Start with Rf6")


def test_game_comments_are_distinct_and_in_reading_order():
    assert game_comments([_game(), _game()]) == ["Start with Rf6", "better Rf6"]


def test_game_translation_covers_variations_and_caches_repeated_comments():
    game = _game()
    calls = []
    updates = []

    def fake_translate(value):
        calls.append(value)
        return _pt(value)

    translate_game_comments(
        game,
        fake_translate,
        progress=lambda current, total, value: updates.append((current, total, value)),
    )

    assert game.comment_before == "Comece com Rf6"
    assert game.moves[0].comment_after == "melhor Rf6"
    assert game.moves[0].variations[0][0].comment_after == "melhor Rf6"
    assert len(calls) == 2
    assert updates == [(1, 2, "Start with Rf6"), (2, 2, "better Rf6")]


def test_translate_games_sends_shared_comments_once_and_keeps_failures_original():
    games = [_game(), _game()]

    def service(text):
        if "Comece" in _pt(text) and "|||" not in text:
            raise TranslationServiceError("no")
        parts = text.split(BATCH_SEPARATOR)
        return BATCH_SEPARATOR.join(_pt(part) for part in parts)

    translations, report = translate_games(games, service, max_batch_chars=0)

    assert report.total == 2
    assert report.failed == 1
    assert games[0].comment_before == "Start with Rf6"
    assert games[1].moves[0].comment_after == "melhor Rf6"
    assert translations == {"better Rf6": "melhor Rf6"}


def test_translate_games_writes_partial_work_before_aborting():
    games = [_game()]
    answered = []

    def service(text):
        if not answered:
            answered.append(text)
            return _pt(text)
        raise TranslationServiceError("down")

    with pytest.raises(TranslationAborted):
        translate_games(games, service, max_batch_chars=0, max_consecutive_failures=1)

    assert games[0].comment_before == "Comece com Rf6"
    assert games[0].moves[0].comment_after == "better Rf6"


LONG = "One two. Three four five; six! Seveneightnineten⟦0⟧eleven ⟦1⟧ twelve? End"


@pytest.mark.parametrize("limit", range(4, len(LONG) + 2))
def test_long_text_is_cut_within_the_limit_and_nothing_is_lost(limit):
    pieces = split_long_text(LONG, limit)
    assert all(0 < len(piece) <= limit for piece in pieces)
    assert "".join(pieces).replace(" ", "") == LONG.replace(" ", "")
    for sentinel in ("⟦0⟧", "⟦1⟧"):
        assert sum(sentinel in piece for piece in pieces) == 1


def test_long_text_is_cut_where_it_reads_best():
    assert split_long_text("One. Two. Three", 9) == ["One. Two.", "Three"]
    assert split_long_text("One. Two. Three", 8) == ["One.", "Two.", "Three"]
    assert split_long_text("alpha beta gamma", 10) == ["alpha beta", "gamma"]
    assert split_long_text("One. Two", 0) == ["One. Two"]
    assert split_long_text("ab", 1) == ["a", "b"]


@pytest.mark.parametrize("limit", range(1, 30))
def test_batches_are_as_full_as_the_limit_allows(limit):
    texts = ["aaaa", "bbbbbbbb", "c", "dd", "eeeeeeeeeeee", "f", "ggg", "h"]
    groups = batch_groups(texts, limit)
    assert [index for group in groups for index in group] == list(range(len(texts)))

    def size(group):
        return len(join_batch([texts[index] for index in group]))

    assert all(size(group) <= limit or len(group) == 1 for group in groups)
    assert all(size([*one, two[0]]) > limit for one, two in pairwise(groups))


@pytest.mark.parametrize("failing", ["First", "Second", "Third"])
def test_a_long_comment_with_one_lost_piece_stays_whole_in_the_original(failing):
    long_text = "First part here. Second part here. Third part here."

    def service(text):
        if failing in text:
            raise TranslationServiceError("HTTP 500")
        return text.upper()

    translations, report = translate_texts(
        [long_text, "Rest"], service, max_batch_chars=18, max_consecutive_failures=9
    )
    assert translations == {"Rest": "REST"}
    assert [failure.text for failure in report.failures] == [long_text]
    assert (report.translated, report.failed) == (1, 1)


def test_a_long_comment_comes_back_in_order():
    long_text = "First part here. Second part here. Third part here."
    translations, report = translate_texts([long_text], str.upper, max_batch_chars=18)
    assert translations == {long_text: long_text.upper()}
    assert report.requests == 3
