"""Text the author would lose: every case here once erased or damaged a book."""

import http.client
import io
import json
import sqlite3
import urllib.error
import urllib.parse

import pytest

from sigil_chess.core import translation_service as service
from sigil_chess.core.comment_translate import (
    TranslationAborted,
    TranslationServiceError,
    protect_chess_text,
    split_long_text,
    translate_texts,
)
from sigil_chess.core.glossary import GlossaryError, Rule, load_rules
from sigil_chess.core.translation_service import TranslationCancelled, TranslationMemory
from sigil_chess.core.xhtml_translate import (
    parse_xhtml,
    prepare_document,
    translate_documents,
)


def _book(body, translator, **options):
    document = prepare_document("a.xhtml", f"<html><body>{body}</body></html>", source="en")
    results, report = translate_documents(
        [document], translator, source="en", target="pt", **options
    )
    return results["a.xhtml"], report


# -- answers that do not fit ------------------------------------------------


def test_the_same_words_under_different_markup_never_break_the_tags():
    body = "<p><img/>Great<br/> move</p><p><b>Great</b> move</p>"
    text, _ = _book(body, lambda _text: "⟦1⟧ lance ⟦0⟧Ótimo", max_batch_chars=0)

    stack = [parse_xhtml(text)]
    while stack:  # a stray closing tag is kept as Raw; a well-formed book has none
        node = stack.pop()
        assert not getattr(node, "raw", "").startswith("</")
        stack.extend(getattr(node, "children", []))


def test_a_damaged_answer_never_reaches_the_memory():
    memory = {}

    def translator(text):
        if "other" in text:
            raise TranslationCancelled
        return "⟦1⟧Boa⟦0⟧ ideia"

    with pytest.raises(TranslationCancelled):
        _book("<p><i>Good</i> idea</p><p>other words</p>", translator, cache=memory, max_batch_chars=0)
    assert memory == {}


def test_a_damaged_answer_already_in_the_memory_is_asked_again():
    memory = {"⟦0⟧Good⟦1⟧ idea": "⟦1⟧Boa⟦0⟧ ideia", "Bye": ""}
    text, report = _book(
        "<p><i>Good</i> idea</p><p>Bye</p>",
        lambda t: "Tchau" if t == "Bye" else "⟦0⟧Boa⟦1⟧ ideia",
        cache=memory,
        max_batch_chars=0,
    )
    assert "<p><i>Boa</i> ideia</p><p>Tchau</p>" in text
    assert (report.translated, report.cached, report.failed) == (2, 0, 0)
    assert memory["Bye"] == "Tchau"


def test_a_blank_part_of_a_batch_is_asked_again_instead_of_erasing_the_text():
    def translator(text):
        if "|||" in text:
            return "Olá amigo tchau amigo ||| "
        return {"Hello friend": "Olá amigo", "Goodbye friend": "Tchau amigo"}[text]

    result, report = translate_texts(["Hello friend", "Goodbye friend"], translator)
    assert result["Goodbye friend"] == "Tchau amigo"
    assert report.misaligned_batches == 1


def test_removing_a_cleanup_rule_brings_the_comment_back():
    memory = {}
    rule = Rule("(D)", "", "cleanup", 0, "*")
    result, _ = translate_texts(["(D)"], lambda _t: "x", cache=memory, glossary=[rule])
    assert result == {"(D)": ""}
    result, _ = translate_texts(["(D)"], lambda _t: "(diagrama)", cache=memory)
    assert result == {"(D)": "(diagrama)"}


def test_the_circuit_breaker_also_guards_the_one_by_one_fallback():
    requests = []

    def translator(text):
        requests.append(text)
        if "|||" in text:
            return "one lump"
        raise TranslationServiceError("down")

    with pytest.raises(TranslationAborted) as caught:
        translate_texts([f"text number {n}" for n in range(40)], translator)
    assert len(requests) == 4  # the batch, then three dead requests
    assert caught.value.report.aborted and caught.value.report.failed == 40


# -- characters that matter ---------------------------------------------------


def test_non_breaking_and_thin_spaces_reach_the_service():
    seen = []

    def translator(text):
        seen.append(text)
        return text

    _book("<p>10&#8201;000 games by Mr.&nbsp;Smith</p>", translator)
    assert seen == ["10\u2009000 games by Mr.\u00a0Smith"]


def test_a_run_in_comment_keeps_the_spaces_around_it():
    text, _ = _book(
        '<p><span class="cb-comment"> best by test </span></p>', lambda _t: "melhor pelo teste"
    )
    assert '<span class="cb-comment"> melhor pelo teste </span>' in text


@pytest.mark.parametrize("move", ["e8Q", "dxc8Q+", "e8=Q#"])
def test_promotions_are_protected_with_or_without_the_equals_sign(move):
    protected, tokens = protect_chess_text(f"then {move} wins")
    assert protected == "then ⟦0⟧ wins" and list(tokens.values()) == [move]


def test_a_long_sentence_is_cut_between_words_and_never_inside_a_sentinel():
    text = " ".join(["then sees"] * 20)
    pieces = split_long_text(text, 25)
    assert " ".join(pieces) == text and max(map(len, pieces)) <= 25
    assert split_long_text("ab⟦0⟧⟦1⟧cd", 6) == ["ab⟦0⟧", "⟦1⟧cd"]


# -- the memory and the glossary ------------------------------------------------


def test_two_plugins_can_write_the_same_memory(tmp_path):
    first = TranslationMemory(tmp_path / "m.sqlite3", "en", "pt")
    first["Hello"] = "Olá"
    other = sqlite3.connect(tmp_path / "m.sqlite3", timeout=0)
    other.execute("INSERT INTO translations VALUES ('Bye', 'en', 'pt', 'Tchau')")
    other.commit()
    other.close()
    assert dict(first) == {"Hello": "Olá", "Bye": "Tchau"}
    first.close()


def test_a_glossary_in_another_encoding_is_reported_not_raised(tmp_path):
    path = tmp_path / "glossary.txt"
    path.write_bytes("substituicoes = [('pawn', 'peão')]".encode("cp1252"))
    with pytest.raises(GlossaryError, match="UTF-8"):
        load_rules(str(path))


# -- services ---------------------------------------------------------------------


class _Reply(io.BytesIO):
    def __enter__(self):
        return self

    def __exit__(self, *_exc):
        self.close()


def _network(monkeypatch, *replies):
    """Serve *replies* to ``urlopen`` in order; returns the requests made."""
    requests, queue = [], list(replies)

    def urlopen(request, timeout=None):
        requests.append(request)
        reply = queue.pop(0)
        if isinstance(reply, BaseException):
            raise reply
        return _Reply(json.dumps(reply).encode("utf-8"))

    clock = {"now": 0.0}
    monkeypatch.setattr(service.urllib.request, "urlopen", urlopen)
    monkeypatch.setattr(service.time, "monotonic", lambda: clock["now"])
    monkeypatch.setattr(service.time, "sleep", lambda s: clock.update(now=clock["now"] + s))
    return requests


def _http(code):
    return urllib.error.HTTPError("https://x", code, "msg", {}, io.BytesIO(b""))


def _keyed(name, **options):
    config = {"deepl_key": "k:fx", "google_cloud_key": "k"}
    return service.make_translator(name, config, "en", "pt", log=lambda _line: None, **options)


def _answer(name, text):
    if name == "deepl":
        return {"translations": [{"text": text}]}
    return {"data": {"translations": [{"translatedText": text}]}}


def test_deepl_speaks_xml_both_ways(monkeypatch):
    requests = _network(
        monkeypatch, _answer("deepl", 'Preto &amp; branco: <x i="0"></x> &lt; <x i="1"/>')
    )
    assert _keyed("deepl")("Black & white: ⟦0⟧ < ⟦1⟧") == "Preto & branco: ⟦0⟧ < ⟦1⟧"
    sent = urllib.parse.parse_qs(requests[0].data.decode())
    assert sent["text"] == ['Black &amp; white: <x i="0"/> &lt; <x i="1"/>']
    assert (sent["source_lang"], sent["target_lang"]) == (["EN"], ["PT-BR"])


def test_google_cloud_sends_plain_text_and_keeps_the_key_out_of_the_url(monkeypatch):
    requests = _network(monkeypatch, _answer("google-cloud", "Olá & tchau"))
    assert _keyed("google-cloud")("Hi & bye") == "Olá & tchau"
    sent = urllib.parse.parse_qs(requests[0].data.decode())
    assert sent["q"] == ["Hi & bye"] and sent["target"] == ["pt"] and sent["source"] == ["en"]
    assert "?" not in requests[0].full_url


@pytest.mark.parametrize("name", ["deepl", "google-cloud"])
def test_keyed_services_wait_out_a_429(monkeypatch, name):
    waits = []
    _network(monkeypatch, _http(429), _http(429), _answer(name, "ok"))
    translator = _keyed(name, on_wait=lambda _left, total, reason: waits.append((total, reason)))
    assert translator("x") == "ok"
    assert set(waits) == {(5.0, "HTTP 429"), (10.0, "HTTP 429")}
    assert translator.requests == 3 and translator.cooldown_used == 15.0


@pytest.mark.parametrize("name", ["deepl", "google-cloud"])
def test_keyed_services_stop_waiting_when_the_budget_ends(monkeypatch, name):
    _network(monkeypatch, *[_http(429)] * 40)
    translator = _keyed(name)
    with pytest.raises(TranslationServiceError, match="429"):
        translator("x")
    assert translator.cooldown_used <= service.COOLDOWN_BUDGET_SECONDS


@pytest.mark.parametrize("name", ["deepl", "google-cloud"])
def test_cancel_interrupts_the_wait_of_a_keyed_service(monkeypatch, name):
    pressed = []
    _network(monkeypatch, _http(429), _answer(name, "never"))
    translator = _keyed(name, cancelled=lambda: bool(pressed), on_wait=lambda *a: pressed.append(a))
    with pytest.raises(TranslationCancelled):
        translator("x")


@pytest.mark.parametrize(
    ("name", "failure", "message"),
    [
        ("deepl", _http(456), "cota mensal"),
        ("deepl", _http(403), "chave do DeepL recusada"),
        ("deepl", _http(500), "HTTP 500"),
        ("deepl", {}, "resposta inesperada"),
        ("deepl", [], "resposta inesperada"),
        ("deepl", http.client.IncompleteRead(b""), "falha de rede"),
        ("google-cloud", _http(403), "chave do Google Cloud recusada"),
        ("google-cloud", _http(500), "HTTP 500"),
        ("google-cloud", {"data": {"translations": []}}, "resposta inesperada"),
        ("google-cloud", http.client.IncompleteRead(b""), "falha de rede"),
    ],
)
def test_every_failure_of_a_keyed_service_is_a_service_error(monkeypatch, name, failure, message):
    _network(monkeypatch, failure)
    with pytest.raises(TranslationServiceError, match=message):
        _keyed(name)("x")


def test_a_connection_cut_mid_answer_is_retried(monkeypatch):
    _network(monkeypatch, http.client.IncompleteRead(b""), [[["Olá", "Hello"]]])
    assert service.GoogleTranslator("en", "pt", log=lambda _line: None)("Hello") == "Olá"


def _ollama():
    return service.OllamaTranslator("en", "pt", model="m", log=lambda _line: None)


def test_ollama_answers_are_trimmed(monkeypatch):
    requests = _network(monkeypatch, {"message": {"content": " Olá "}, "done_reason": "stop"})
    assert _ollama()("Hello") == "Olá"
    assert json.loads(requests[0].data)["messages"][-1]["content"] == "Hello"


@pytest.mark.parametrize(
    ("failure", "message"),
    [
        ({"message": {"content": "Primeira frase. A segu"}, "done_reason": "length"}, "cortada"),
        ([], "resposta inesperada"),
        (http.client.IncompleteRead(b""), "não respondeu"),
        (_http(404), "HTTP 404"),
    ],
)
def test_ollama_failures_are_service_errors(monkeypatch, failure, message):
    _network(monkeypatch, failure)
    with pytest.raises(TranslationServiceError, match=message):
        _ollama()("Hello")
