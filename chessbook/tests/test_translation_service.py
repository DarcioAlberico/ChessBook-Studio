import io
import urllib.error
import urllib.parse

import pytest

from sigil_chess.core import translation_service as service
from sigil_chess.core.comment_translate import (
    TranslationFailure,
    TranslationReport,
    TranslationServiceError,
)
from sigil_chess.core.translation_service import (
    COOLDOWN_BUDGET_SECONDS,
    GoogleTranslator,
    RequestPacer,
    TranslationCancelled,
)


class FakeClock:
    """``time.monotonic``/``time.sleep`` that advance without waiting."""

    def __init__(self):
        self.now = 0.0

    def monotonic(self):
        return self.now

    def sleep(self, seconds):
        self.now += seconds


def _http_error(code, headers=None):
    return urllib.error.HTTPError("https://x", code, "msg", headers or {}, io.BytesIO(b""))


def _translator(monkeypatch, answers, **kwargs):
    """A translator whose ``_post`` walks through *answers* (str or exception)."""
    clock = FakeClock()
    monkeypatch.setattr(service.time, "monotonic", clock.monotonic)
    monkeypatch.setattr(service.time, "sleep", clock.sleep)
    translator = GoogleTranslator("en", "pt", log=lambda _line: None, **kwargs)
    queue = list(answers)

    def post(_text):
        answer = queue.pop(0)
        if isinstance(answer, BaseException):
            raise answer
        return answer

    translator._post = post
    return translator, clock


def test_429_waits_instead_of_spending_an_attempt(monkeypatch):
    waits = []
    translator, clock = _translator(
        monkeypatch,
        [_http_error(429), _http_error(429), "olá"],
        on_wait=lambda remaining, total, reason: waits.append((total, reason)),
    )

    assert translator("hello") == "olá"
    assert translator.requests == 3
    assert translator.pacer.rate_limited == 2
    # 20 s then 40 s of cooldown, both reported for the countdown (the
    # pacer's own, longer pauses after a 429 are reported too, unlabelled)
    assert {total for total, reason in waits if reason == "HTTP 429"} == {20.0, 40.0}
    assert translator.cooldown_used == 60.0
    assert clock.now >= 60.0
    # a success resets the escalation for the next block
    assert translator.cooldowns == 0


def test_cooldown_budget_ends_the_request_with_a_reason(monkeypatch):
    translator, _ = _translator(monkeypatch, [_http_error(429)] * 20)

    with pytest.raises(TranslationServiceError, match="HTTP 429"):
        translator("hello")
    assert translator.cooldown_used <= COOLDOWN_BUDGET_SECONDS


def test_retry_after_header_is_honoured(monkeypatch):
    waits = []
    translator, _ = _translator(
        monkeypatch,
        [_http_error(429, {"Retry-After": "90"}), "ok"],
        on_wait=lambda remaining, total, reason: waits.append(total),
    )
    assert translator("x") == "ok"
    assert waits and waits[0] == 90.0


def test_cancel_during_a_cooldown_stops_immediately(monkeypatch):
    flag = {"cancelled": False}

    def cancelled():
        return flag["cancelled"]

    def on_wait(remaining, total, reason):
        flag["cancelled"] = True  # the user presses Cancel while the countdown runs

    translator, clock = _translator(monkeypatch, [_http_error(429), "never"], cancelled=cancelled, on_wait=on_wait)
    with pytest.raises(TranslationCancelled):
        translator("x")
    assert clock.now < 5.0


def test_server_errors_still_give_up_after_three_attempts(monkeypatch):
    translator, _ = _translator(monkeypatch, [_http_error(503)] * 3)
    with pytest.raises(TranslationServiceError, match="3 tentativas"):
        translator("x")
    assert translator.requests == 3


def test_non_retryable_status_fails_at_once(monkeypatch):
    translator, _ = _translator(monkeypatch, [_http_error(400)])
    with pytest.raises(TranslationServiceError, match="HTTP 400"):
        translator("x")
    assert translator.requests == 1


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


def test_ollama_placeholders_round_trip_and_retry_then_fallback(monkeypatch):
    calls = []

    def fake_chat(self, model, text, attempt):
        calls.append((model, attempt))
        if model == "small":
            return "Melhor era [[0]] forte."  # dropped a placeholder, twice
        return text.replace("Better was", "Melhor era").replace("strong", "forte")

    monkeypatch.setattr(service.OllamaTranslator, "_chat", fake_chat)
    translator = service.OllamaTranslator("en", "pt", model="small", fallback_model="big", log=lambda _: None)

    assert translator.batch_chars == 0
    answer = translator("Better was ⟦0⟧⟦1⟧ ⟦2⟧ strong.")
    assert answer == "Melhor era ⟦0⟧⟦1⟧ ⟦2⟧ forte."
    assert calls == [("small", 1), ("small", 2), ("big", 1)]
    assert translator.retries == 2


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


def _sent(monkeypatch, translator, answer, text="A ⟦0⟧ < B"):
    """The answer *translator* gives, and the form it sent to get it."""
    sent = []

    def fetch(request, *_args, **_kwargs):
        sent.append(request)
        return answer

    monkeypatch.setattr(service, "_fetch_json", fetch)
    monkeypatch.setattr(service.time, "sleep", lambda _seconds: None)
    result = translator(text)
    (request,) = sent
    form = {key: value[0] for key, value in urllib.parse.parse_qs(request.data.decode()).items()}
    return result, request, form


@pytest.mark.parametrize(("source", "expected"), [("en-US", "EN"), ("auto", None), ("", None)])
def test_what_deepl_is_asked(monkeypatch, source, expected):
    answer = {"translations": [{"text": 'Um <x i="0"/> &lt; B'}]}
    result, request, form = _sent(
        monkeypatch, service.DeepLTranslator(source, "pt-BR", key="k:fx"), answer
    )
    assert result == "Um ⟦0⟧ < B"
    assert request.full_url == "https://api-free.deepl.com/v2/translate"
    assert form["text"] == 'A <x i="0"/> &lt; B'
    assert form["target_lang"] == "PT-BR"
    assert form.get("source_lang") == expected


@pytest.mark.parametrize(("source", "expected"), [("en-US", "en"), ("auto", None), ("", None)])
def test_what_google_cloud_is_asked(monkeypatch, source, expected):
    answer = {"data": {"translations": [{"translatedText": "Um ⟦0⟧ < B"}]}}
    result, _, form = _sent(
        monkeypatch, service.GoogleCloudTranslator(source, "pt-BR", key="k"), answer
    )
    assert result == "Um ⟦0⟧ < B"
    assert (form["q"], form["target"], form.get("source")) == ("A ⟦0⟧ < B", "pt", expected)


def test_what_the_free_google_service_is_asked(monkeypatch):
    answer = [[["Um ", "A "], None, [None, "x"], ["dois", "B"]]]
    result, _, form = _sent(monkeypatch, GoogleTranslator("", "pt"), answer)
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
