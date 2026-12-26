import json
import urllib.parse

import pytest

from sigil_chess.core import translation_service as service
from sigil_chess.core.comment_translate import (
    TranslationFailure,
    TranslationReport,
    TranslationServiceError,
)
from sigil_chess.core.translation_service import (
    GoogleTranslator,
    RequestPacer,
    TranslationCancelled,
)


def _quiet(_line):
    """A log nobody reads."""


# How long each pause is and when a run gives up are tested in Rust, against a
# clock that does not wait: chessbook/rust/io/src/translator.rs. Here a real
# server is asked, on this machine.


def test_a_refused_request_is_a_service_error_with_a_reason(replies):
    server = replies(400)
    with pytest.raises(TranslationServiceError, match="HTTP 400"):
        GoogleTranslator("en", "pt", log=_quiet)("x")
    assert len(server.requests) == 1


def test_a_passing_failure_is_logged_and_asked_again(replies):
    replies(503, [[["olá", "hello"]]])
    lines = []
    translator = GoogleTranslator("en", "pt", log=lines.append)
    assert translator("hello") == "olá"
    assert translator.requests == 2
    assert lines == ["  - serviço respondeu HTTP 503; tentativa 1/3"]


def test_cancel_during_a_cooldown_stops_immediately(replies):
    replies((429, {"Retry-After": "90"}))
    waits = []
    translator = GoogleTranslator(
        "en",
        "pt",
        log=_quiet,
        cancelled=lambda: bool(waits),  # the user presses Cancel while the countdown runs
        on_wait=lambda remaining, total, reason: waits.append((remaining, total, reason)),
    )
    with pytest.raises(TranslationCancelled):
        translator("x")
    ((remaining, total, reason),) = waits
    assert 89 < remaining <= total == 90 and reason == "HTTP 429"
    # The plugins read these when the run is over.
    assert (translator.pacer.rate_limited, translator.cooldowns) == (1, 1)
    assert translator.pacer.multiplier == service.PACE_FIRST_MULTIPLIER
    assert translator.cooldown_used == 0


def test_an_error_of_the_dialog_comes_out_untouched(replies):
    replies(429)

    def closed(*_wait):
        raise ZeroDivisionError("dialog")

    with pytest.raises(ZeroDivisionError, match="dialog"):
        GoogleTranslator("en", "pt", log=_quiet, on_wait=closed)("x")


def test_a_dialog_may_look_at_the_translator_while_it_waits(replies):
    replies(503, [[["ok", "x"]]])
    seen = []
    translator = GoogleTranslator("en", "pt", log=lambda _: seen.append(translator.requests))
    assert translator("x") == "ok" and seen == [1]


def test_pacer_rises_fast_and_relaxes_slowly():
    pacer = RequestPacer()
    assert pacer.multiplier == 1.0
    pacer.record_rate_limited()
    assert pacer.multiplier == service.PACE_FIRST_MULTIPLIER
    pacer.record_rate_limited()
    assert pacer.multiplier == service.PACE_FIRST_MULTIPLIER * service.PACE_GROWTH
    for _ in range(service.PACE_CLEAN_STREAK):
        pacer.record_success()
    assert pacer.multiplier == service.PACE_FIRST_MULTIPLIER * service.PACE_GROWTH * service.PACE_DECAY
    assert 0 < pacer.next_delay() <= service.BASE_DELAY[1] * pacer.multiplier


def test_base_pace_stays_under_five_requests_a_second():
    assert service.BASE_DELAY[0] >= 0.2


# --------------------------------------------------------------------------
# Other providers
# --------------------------------------------------------------------------


def test_ollama_placeholders_round_trip_and_retry_then_fallback(replies):
    dropped = {"message": {"content": "Melhor era [[0]] forte."}}
    server = replies(
        dropped, dropped, {"message": {"content": "Melhor era [[0]][[1]] [[2]] forte."}}
    )
    translator = service.OllamaTranslator(
        "en", "pt", url=server.url, model="small", fallback_model="big", log=_quiet
    )

    assert translator.batch_chars == 0
    answer = translator("Better was ⟦0⟧⟦1⟧ ⟦2⟧ strong.")
    assert answer == "Melhor era ⟦0⟧⟦1⟧ ⟦2⟧ forte."
    assert [json.loads(body)["model"] for _, _, body in server.requests] == ["small"] * 2 + ["big"]
    assert (translator.requests, translator.retries) == (3, 2)


def test_ollama_prompt_names_languages_and_seed_terms():
    translator = service.OllamaTranslator("ru", "pt", model="m", log=lambda _: None)
    prompt = translator.system_prompt
    assert "from Russian to Brazilian Portuguese" in prompt
    assert "knight=cavalo" in prompt and "[[0]]" in prompt
    assert prompt.endswith("Output only the translation, nothing else.")


def test_ollama_connection_failure_is_a_service_error(monkeypatch):
    translator = service.OllamaTranslator("en", "pt", url="http://127.0.0.1:1", model="m", timeout=1, log=lambda _: None)
    with pytest.raises(TranslationServiceError, match="Ollama não respondeu"):
        translator("Hello")


def test_available_providers_reflect_config_and_a_running_ollama(monkeypatch):
    config = {"provider": "google", "deepl_key": "", "google_cloud_key": "", "ollama": {"url": "u", "model": "wanted"}}
    monkeypatch.setattr(service, "ollama_models", lambda url, timeout=2.0: None)
    assert [ident for ident, _, _ in service.available_providers(config)] == ["google"]

    monkeypatch.setattr(service, "ollama_models", lambda url, timeout=2.0: ["other", "wanted"])
    config["deepl_key"] = "abc:fx"
    providers = service.available_providers(config)
    assert [ident for ident, _, _ in providers] == ["google", "ollama", "deepl"]
    assert providers[1][2] == "wanted"

    monkeypatch.setattr(service, "ollama_models", lambda url, timeout=2.0: ["other"])
    providers = service.available_providers(config)
    assert providers[1][2] == "other" and "não está instalado" in providers[1][1]


def test_the_models_of_a_running_ollama(replies):
    server = replies({"models": [{"name": "a"}, {"name": ""}, {}, {"name": "b"}]}, 500, [])
    assert service.ollama_models(server.url + "/") == ["a", "b"]
    assert server.requests[0][0] == "/api/tags"
    assert service.ollama_models(server.url) is None
    assert service.ollama_models(server.url) == []
    assert service.ollama_models("http://127.0.0.1:1") is None


def test_a_service_on_this_machine_is_not_asked_through_a_proxy(monkeypatch):
    monkeypatch.setenv("https_proxy", "http://proxy:3128")
    monkeypatch.setenv("http_proxy", "http://proxy:3128")
    monkeypatch.setenv("no_proxy", "localhost")
    assert service._proxy_for("https://api.deepl.com/v2/translate") == "http://proxy:3128"
    assert service._proxy_for("http://localhost:11434") == ""


def test_provider_config_is_written_with_defaults_and_merged(monkeypatch, tmp_path):
    monkeypatch.setattr(service, "data_dir", lambda: tmp_path)
    config = service.load_provider_config(log=lambda _: None)
    assert config["provider"] == "google" and (tmp_path / "translator.json").exists()

    (tmp_path / "translator.json").write_text('{"provider": "ollama", "ollama": {"model": "x"}, "deepl_key": "k:fx"}', encoding="utf-8")
    config = service.load_provider_config(log=lambda _: None)
    assert config["provider"] == "ollama"
    assert config["ollama"]["model"] == "x" and config["ollama"]["url"] == "http://localhost:11434"
    assert config["deepl_key"] == "k:fx"


def test_make_translator_picks_the_class_and_memory_keeps_services_apart(tmp_path):
    config = dict(service.PROVIDER_CONFIG_DEFAULTS)
    assert isinstance(service.make_translator("google", config, "en", "pt"), GoogleTranslator)
    assert isinstance(service.make_translator("ollama", config, "en", "pt", model="m"), service.OllamaTranslator)
    assert isinstance(service.make_translator("deepl", {**config, "deepl_key": "k:fx"}, "en", "pt"), service.DeepLTranslator)
    assert isinstance(service.make_translator("google-cloud", {**config, "google_cloud_key": "k"}, "en", "pt"), service.GoogleCloudTranslator)

    google = service.TranslationMemory(tmp_path / "m.sqlite3", "en", "pt")
    google["Hello"] = "Olá (Google)"
    google.close()
    local = service.TranslationMemory(tmp_path / "m.sqlite3", "en", "pt", provider="ollama")
    assert "Hello" not in local
    local["Hello"] = "Olá (local)"
    assert local.target == "pt@ollama"
    local.close()
    google = service.TranslationMemory(tmp_path / "m.sqlite3", "en", "pt")
    assert google["Hello"] == "Olá (Google)"
    google.close()


def test_a_closed_memory_says_so(tmp_path):
    memory = service.TranslationMemory(tmp_path / "m.sqlite3", "en", "pt")
    memory["Hello"] = "Olá"
    del memory["Hello"]
    assert (len(memory), memory.get("Hello")) == (0, None)
    memory.close()
    with pytest.raises(ValueError, match="closed"):
        len(memory)


def test_a_file_that_is_not_a_memory_is_refused(tmp_path):
    path = tmp_path / "m.sqlite3"
    path.write_text("not a database, and longer than its header" * 9)
    with pytest.raises(OSError, match="not a database"):
        service.TranslationMemory(path, "en", "pt")


def test_deepl_language_codes_and_placeholder_tags():
    assert service.DeepLTranslator._deepl_language("pt", target=True) == "PT-BR"
    assert service.DeepLTranslator._deepl_language("pt-br", target=True) == "PT-BR"
    assert service.DeepLTranslator._deepl_language("en", target=True) == "EN-US"
    assert service.DeepLTranslator._deepl_language("en", target=False) == "EN"
    translator = service.DeepLTranslator("en", "pt", key="k:fx")
    assert translator.url.startswith("https://api-free.deepl.com")
    assert service.DeepLTranslator("en", "pt", key="k").url.startswith("https://api.deepl.com")


def test_the_qa_report_shows_what_to_review(tmp_path):
    report = TranslationReport(
        total=4, translated=2, cached=1, requests=3, misaligned_batches=1, aborted=True,
        failures=[TranslationFailure("Left in English.", "HTTP 503")],
        warnings={"Good move $1": ["NAG perdido"]},
    )
    path = tmp_path / "reports" / "qa.txt"  # the folder is created on the way
    service.write_qa_report(path, report, {"Good move $1": "Bom lance"}, "en", "pt")
    text = path.read_text(encoding="utf-8")
    assert "tradução en -> pt" in text and "Comentários distintos: 4" in text
    assert "falhas:               1" in text and "com aviso de QA:      1" in text
    assert "(lotes desalinhados: 1)" in text and "EXECUÇÃO ABORTADA" in text
    assert "[HTTP 503]\nLeft in English." in text
    assert "ORIGINAL:  Good move $1\nTRADUÇÃO:  Bom lance\n  - NAG perdido" in text


def test_a_clean_run_reports_only_the_totals(tmp_path):
    path = tmp_path / "qa.txt"
    service.write_qa_report(path, TranslationReport(total=1), {}, "ru", "pt", unit_name="Blocos")
    text = path.read_text(encoding="utf-8")
    assert "Blocos distintos: 1" in text
    assert not any(word in text for word in ("ABORTADA", "FALHAS", "AVISOS"))


def _sent(server, translator, text="A ⟦0⟧ < B"):
    """The answer *translator* gives, and the form it sent to get it."""
    result = translator(text)
    ((_, headers, body),) = server.requests
    assert headers["Content-Type"].startswith("application/x-www-form-urlencoded")
    form = {key: value[0] for key, value in urllib.parse.parse_qs(body.decode()).items()}
    return result, headers, form


@pytest.mark.parametrize(("source", "expected"), [("en-US", "EN"), ("auto", None), ("", None)])
def test_what_deepl_is_asked(replies, source, expected):
    answer = {"translations": [{"text": 'Um <x i="0"/> &lt; B'}]}
    server = replies(answer)
    result, headers, form = _sent(server, service.DeepLTranslator(source, "pt-BR", key=" k:fx "))
    assert result == "Um ⟦0⟧ < B"
    assert headers["Authorization"] == "DeepL-Auth-Key k:fx"
    assert form["text"] == 'A <x i="0"/> &lt; B'
    assert form["target_lang"] == "PT-BR"
    assert form.get("source_lang") == expected


@pytest.mark.parametrize(("source", "expected"), [("en-US", "en"), ("auto", None), ("", None)])
def test_what_google_cloud_is_asked(replies, source, expected):
    answer = {"data": {"translations": [{"translatedText": "Um ⟦0⟧ < B"}]}}
    server = replies(answer)
    result, _, form = _sent(server, service.GoogleCloudTranslator(source, "pt-BR", key="k"))
    assert "k" not in server.requests[0][0]  # the key is not in the address
    assert result == "Um ⟦0⟧ < B"
    assert (form["q"], form["target"], form.get("source")) == ("A ⟦0⟧ < B", "pt", expected)


def test_what_the_free_google_service_is_asked(replies):
    answer = [[["Um ", "A "], None, [None, "x"], ["dois", "B"]]]
    result, headers, form = _sent(replies(answer), GoogleTranslator("", "pt"))
    assert headers["User-Agent"].startswith("Mozilla/5.0")
    assert result == "Um dois"
    assert (form["sl"], form["tl"], form["q"]) == ("auto", "pt", "A ⟦0⟧ < B")


@pytest.mark.parametrize(
    ("attempt", "status", "centre"), [(1, 503, "base"), (2, 503, "double"), (1, 429, "429")]
)
def test_each_retry_waits_longer(monkeypatch, attempt, status, centre):
    monkeypatch.setattr(service.random, "uniform", lambda low, high: (low + high) / 2)
    expected = {
        "base": service.RETRY_BASE_SECONDS,
        "double": 2 * service.RETRY_BASE_SECONDS,
        "429": service.RETRY_BASE_429_SECONDS,
    }[centre]
    assert service.retry_delay(attempt, status) == min(expected, service.RETRY_MAX_SECONDS)
    assert service.retry_delay(50, status) == service.RETRY_MAX_SECONDS


def test_a_slower_pace_waits_longer(monkeypatch):
    monkeypatch.setattr(service.random, "uniform", lambda low, _high: low)
    pacer = RequestPacer()
    pacer.multiplier = 4.0
    assert pacer.next_delay() == service.BASE_DELAY[0] * 4


@pytest.mark.parametrize("code, name", [("pt-BR", "pt-br"), ("de-AT", "de"), ("xx", "xx")])
def test_language_names_fall_back_to_the_main_language(code, name):
    assert service.language_name(code) == service.LANGUAGE_NAMES.get(name, "xx")


def test_the_glossary_hint_is_limited():
    assert len(service._glossary_hint("pt", limit=2).split(", ")) == 2
