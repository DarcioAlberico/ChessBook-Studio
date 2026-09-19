"""What every translation plugin needs besides the pipeline: the service, the
memory, the user's glossary and the QA report.

Nothing here knows about Sigil or Qt.  The plugins add the dialogs; this
module talks to the network and to the data folder.

* :class:`GoogleTranslator` -- the public ``gtx`` endpoint (no API key, no
  extra package) with retries, exponential back-off and a pacer that slows
  every following request down when the service answers 429;
* :class:`OllamaTranslator` -- a local model served by Ollama: no quota, no
  network, one paragraph per request, placeholders checked and retried;
* :class:`DeepLTranslator` and :class:`GoogleCloudTranslator` -- the official
  APIs, for whoever has a key; configured in ``translator.json``;
* :func:`load_provider_config` / :func:`available_providers` -- what the
  plugins offer in their "service" dialog;
* :class:`TranslationMemory` -- a persistent memory in SQLite, keyed by
  (text, source, target), so a rerun costs no requests and a corrected book
  keeps its translations;
* :func:`load_glossary` -- the user's glossary, a text file next to the
  memory, merged with the seed terminology the program ships with;
* :func:`write_qa_report` -- the failures and warnings of a run, as a file.
"""

from __future__ import annotations

import contextlib
import json
import os
import random
import re
import sqlite3
import time
import urllib.error
import urllib.parse
import urllib.request
from collections.abc import Callable, Iterator, MutableMapping
from pathlib import Path
from typing import Any

from sigil_chess.core.comment_translate import TranslationReport, TranslationServiceError
from sigil_chess.core.glossary import (
    SEED_RULES,
    GlossaryError,
    Rule,
    load_rules,
    merge_rules,
    rules_for,
)

__all__ = [
    "COOLDOWN_BUDGET_SECONDS",
    "GLOSSARY_TEMPLATE",
    "PROVIDER_CONFIG_DEFAULTS",
    "DeepLTranslator",
    "GoogleCloudTranslator",
    "GoogleTranslator",
    "OllamaTranslator",
    "RequestPacer",
    "TranslationCancelled",
    "TranslationMemory",
    "available_providers",
    "data_dir",
    "language_name",
    "load_glossary",
    "load_provider_config",
    "make_translator",
    "retry_delay",
    "write_qa_report",
]

# --------------------------------------------------------------------------
# Service
# --------------------------------------------------------------------------

GTX_URL = "https://translate.googleapis.com/translate_a/single"
REQUEST_TIMEOUT = 30
MAX_ATTEMPTS = 3
RETRYABLE_STATUS = {429, 500, 502, 503, 504}
# 429 is the service asking for a slower pace; 5xx is its own passing trouble.
RETRY_BASE_SECONDS = 0.6
RETRY_BASE_429_SECONDS = 2.0
RETRY_MAX_SECONDS = 20.0
# One request per batch, and a batch carries dozens of texts, so the pace
# can be brisk -- but the endpoint allows about five requests a second, and
# a run that starts above that earns a 429 straight away.  The pacer
# multiplies the interval after a 429 and relaxes only after a clean streak.
BASE_DELAY = (0.25, 0.45)
PACE_FIRST_MULTIPLIER = 6.0
PACE_GROWTH = 5.0
PACE_MAX_MULTIPLIER = 60.0
PACE_DECAY = 0.5
PACE_CLEAN_STREAK = 25
#: Batches stay under the service's comfortable request size.
MAX_BATCH_CHARS = 4500

# A 429 that greets the very first request is not throttling but a block on
# this address -- the endpoint does it for minutes after heavy use -- and no
# number of quick retries gets through it.  So a 429 costs a wait, not an
# attempt: doubling from twenty seconds, capped, with a budget for the whole
# run after which the run gives up and says why.  ``Retry-After`` is honoured
# when the service sends it (it usually does not).
COOLDOWN_FIRST_SECONDS = 20.0
COOLDOWN_MAX_SECONDS = 300.0
COOLDOWN_BUDGET_SECONDS = 15 * 60.0


class TranslationCancelled(Exception):
    """The user pressed Cancel."""


class RequestPacer:
    """Interval between requests that reacts to what the service answers."""

    def __init__(self) -> None:
        self.multiplier = 1.0
        self.clean_run = 0
        self.rate_limited = 0

    def record_rate_limited(self) -> None:
        self.rate_limited += 1
        self.clean_run = 0
        self.multiplier = min(
            max(self.multiplier * PACE_GROWTH, PACE_FIRST_MULTIPLIER), PACE_MAX_MULTIPLIER
        )

    def record_success(self) -> None:
        if self.multiplier <= 1.0:
            return
        self.clean_run += 1
        if self.clean_run >= PACE_CLEAN_STREAK:
            self.clean_run = 0
            self.multiplier = max(1.0, self.multiplier * PACE_DECAY)

    def next_delay(self) -> float:
        return random.uniform(*BASE_DELAY) * self.multiplier


def retry_delay(attempt: int, status: int | None) -> float:
    base = RETRY_BASE_429_SECONDS if status == 429 else RETRY_BASE_SECONDS
    return min(base * (2 ** (attempt - 1)), RETRY_MAX_SECONDS) * random.uniform(0.5, 1.5)


class GoogleTranslator:
    """One request text in, its translation out; raises on a dead service.

    The endpoint is public and unofficial.  ``sl`` is the declared source
    language: ``auto`` makes the service guess from the text, and a short
    chess comment ("Ng5!", "Diagram") is very little text to guess from.

    *on_wait* is told about every pause longer than a moment, as
    ``(remaining, total, reason)`` in seconds, so a progress dialog can show
    a countdown instead of looking frozen; *cancelled* is polled during the
    pause, so Cancel works while the service is being waited for.
    """

    name = "google"
    #: Many texts per request, joined by the pipeline's separator.
    batch_chars = MAX_BATCH_CHARS

    def __init__(
        self,
        source: str,
        target: str,
        *,
        log: Callable[[str], object] = print,
        cancelled: Callable[[], bool] = lambda: False,
        on_wait: Callable[[float, float, str], object] | None = None,
    ) -> None:
        self.source = source or "auto"
        self.target = target
        self.log = log
        self.cancelled = cancelled
        self.on_wait = on_wait
        self.pacer = RequestPacer()
        self.requests = 0
        self.cooldowns = 0
        self.cooldown_used = 0.0

    def __call__(self, text: str) -> str:
        attempt = 0
        status: int | None = None
        while True:
            if self.cancelled():
                raise TranslationCancelled()
            self._sleep(self.pacer.next_delay())
            self.requests += 1
            try:
                answer = self._post(text)
            except urllib.error.HTTPError as exc:
                status = exc.code
                if status == 429:
                    # Not an attempt: the text is fine, the address is not.
                    self.pacer.record_rate_limited()
                    self._cooldown(exc.headers.get("Retry-After"))
                    continue
                if status not in RETRYABLE_STATUS:
                    raise TranslationServiceError(f"HTTP {status}") from exc
                attempt += 1
                self.log(f"  - serviço respondeu HTTP {status}; tentativa {attempt}/{MAX_ATTEMPTS}")
            except (urllib.error.URLError, TimeoutError, OSError) as exc:
                status = None
                attempt += 1
                self.log(f"  - falha de rede ({exc}); tentativa {attempt}/{MAX_ATTEMPTS}")
            except (ValueError, KeyError, IndexError, TypeError) as exc:
                raise TranslationServiceError(f"resposta inesperada do serviço: {exc}") from exc
            else:
                self.pacer.record_success()
                self.cooldowns = 0
                return answer
            if attempt >= MAX_ATTEMPTS:
                raise TranslationServiceError(
                    f"sem resposta após {MAX_ATTEMPTS} tentativas"
                    + (f" (HTTP {status})" if status else "")
                )
            self._sleep(retry_delay(attempt, status), reason=f"HTTP {status}" if status else "rede")

    def _cooldown(self, retry_after: str | None) -> None:
        self.cooldowns += 1
        wait = min(COOLDOWN_FIRST_SECONDS * 2 ** (self.cooldowns - 1), COOLDOWN_MAX_SECONDS)
        if retry_after and retry_after.strip().isdigit():
            wait = max(wait, float(retry_after))
        if self.cooldown_used + wait > COOLDOWN_BUDGET_SECONDS:
            raise TranslationServiceError(
                "o serviço limitou o ritmo (HTTP 429) por mais de "
                f"{COOLDOWN_BUDGET_SECONDS / 60:.0f} minutos seguidos; tente mais tarde"
            )
        self.log(f"  - serviço pediu para esperar (HTTP 429): nova tentativa em {wait:.0f} s")
        self._sleep(wait, reason="HTTP 429")
        self.cooldown_used += wait

    def _sleep(self, seconds: float, reason: str = "") -> None:
        """Sleep in short slices so Cancel and the countdown stay alive."""
        if seconds <= 0:
            return
        deadline = time.monotonic() + seconds
        while True:
            remaining = deadline - time.monotonic()
            if remaining <= 0:
                return
            if self.cancelled():
                raise TranslationCancelled()
            if self.on_wait is not None and seconds >= 2:
                self.on_wait(remaining, seconds, reason)
            time.sleep(min(0.5, remaining))

    def _post(self, text: str) -> str:
        # POST keeps a 4500-character batch out of the URL, where Cyrillic
        # would triple in size once percent-encoded.
        body = urllib.parse.urlencode(
            {"client": "gtx", "sl": self.source, "tl": self.target, "dt": "t", "q": text}
        ).encode("utf-8")
        request = urllib.request.Request(
            GTX_URL,
            data=body,
            headers={
                "User-Agent": "Mozilla/5.0 (ChessBook Studio)",
                "Content-Type": "application/x-www-form-urlencoded;charset=utf-8",
            },
        )
        with urllib.request.urlopen(request, timeout=REQUEST_TIMEOUT) as response:
            payload = json.loads(response.read().decode("utf-8"))
        return "".join(segment[0] for segment in payload[0] if segment and segment[0])


# --------------------------------------------------------------------------
# Other services
# --------------------------------------------------------------------------

LANGUAGE_NAMES = {
    "en": "English",
    "pt": "Brazilian Portuguese",
    "pt-br": "Brazilian Portuguese",
    "pt-pt": "European Portuguese",
    "es": "Spanish",
    "fr": "French",
    "de": "German",
    "it": "Italian",
    "ru": "Russian",
    "nl": "Dutch",
    "pl": "Polish",
    "cs": "Czech",
    "hu": "Hungarian",
    "ro": "Romanian",
    "tr": "Turkish",
    "uk": "Ukrainian",
    "el": "Greek",
    "sv": "Swedish",
    "da": "Danish",
    "fi": "Finnish",
    "nb": "Norwegian",
    "no": "Norwegian",
    "ja": "Japanese",
    "zh": "Chinese",
    "ko": "Korean",
    "ar": "Arabic",
    "he": "Hebrew",
    "ca": "Catalan",
    "auto": "the source language (detect it)",
}


def language_name(code: str) -> str:
    code = (code or "").strip().lower()
    return LANGUAGE_NAMES.get(code) or LANGUAGE_NAMES.get(code.split("-", 1)[0], code)


_SENTINEL_RE = re.compile(r"\u27e6\s*(\d+)\s*\u27e7")
_LLM_PLACEHOLDER_RE = re.compile(r"\[\[\s*(\d+)\s*\]\]")


def _to_llm_placeholders(text: str) -> tuple[str, int]:
    """``⟦n⟧`` becomes ``[[n]]``: measured on two local models, the double
    brackets are what they copy most reliably."""
    return _SENTINEL_RE.sub(lambda m: f"[[{m.group(1)}]]", text), len(_SENTINEL_RE.findall(text))


def _from_llm_placeholders(text: str) -> str:
    return _LLM_PLACEHOLDER_RE.sub(lambda m: f"\u27e6{m.group(1)}\u27e7", text)


def _placeholders_intact(text: str, expected: int) -> bool:
    found = sorted(int(index) for index in _SENTINEL_RE.findall(text))
    return found == list(range(expected))


def _glossary_hint(target: str, limit: int = 60) -> str:
    """``knight=cavalo, bishop=bispo, ...`` from the seed, for the model's prompt."""
    pairs = []
    for rule in rules_for(SEED_RULES, kind="suggestion", target=target):
        if rule.pattern.lower() != rule.replacement.lower():
            pairs.append(f"{rule.pattern}={rule.replacement}")
        if len(pairs) >= limit:
            break
    return ", ".join(pairs)


class OllamaTranslator:
    """A model served by a local Ollama, one paragraph per request.

    No quota and no network, which is what makes it the answer when the
    public endpoint has blocked the address.  What a language model does not
    do reliably is copy placeholders: every answer is checked, a damaged one
    is asked again, then asked of the fallback model, and only then handed
    to the pipeline, which fails that paragraph alone.  Thinking is switched
    off -- it cost 500 tokens and five seconds per paragraph for no better
    translation.
    """

    name = "ollama"
    #: One paragraph per request: no separator for the model to lose.
    batch_chars = 0

    def __init__(
        self,
        source: str,
        target: str,
        *,
        url: str = "http://localhost:11434",
        model: str = "gemma4:e4b",
        fallback_model: str = "",
        log: Callable[[str], object] = print,
        cancelled: Callable[[], bool] = lambda: False,
        on_wait: Callable[[float, float, str], object] | None = None,
        timeout: float = 300.0,
    ) -> None:
        self.source = source
        self.target = target
        self.url = url.rstrip("/")
        self.models = [model] + ([fallback_model] if fallback_model and fallback_model != model else [])
        self.log = log
        self.cancelled = cancelled
        self.on_wait = on_wait
        self.timeout = timeout
        self.requests = 0
        self.retries = 0
        self.pacer = RequestPacer()  # unused, kept so the plugins can read .rate_limited
        self.cooldown_used = 0.0
        self.system_prompt = self._system_prompt()

    def _system_prompt(self) -> str:
        source = language_name(self.source)
        target = language_name(self.target)
        hint = _glossary_hint(self.target)
        prompt = (
            f"You are a professional translator of chess books. Translate the user's text from "
            f"{source} to {target}. The text may contain placeholders such as [[0]] or [[12]] standing "
            "for chess moves or formatting: keep every placeholder exactly as written, in its place, "
            "with the same count and numbers; never translate, drop, add or renumber them. "
            "Translate everything else faithfully and idiomatically, keeping chess terminology."
        )
        if hint:
            prompt += f" Preferred terms: {hint}."
        return prompt + " Output only the translation, nothing else."

    def __call__(self, text: str) -> str:
        if self.cancelled():
            raise TranslationCancelled()
        prompt_text, expected = _to_llm_placeholders(text)
        answer = ""
        for model in self.models:
            for attempt in (1, 2):
                answer = _from_llm_placeholders(self._chat(model, prompt_text, attempt))
                if _placeholders_intact(answer, expected):
                    return answer
                self.retries += 1
                self.log(f"  - {model} alterou os marcadores do bloco; tentativa {attempt + 1}")
                if self.cancelled():
                    raise TranslationCancelled()
        return answer  # the pipeline's own check fails this block with a reason

    def _chat(self, model: str, text: str, attempt: int) -> str:
        self.requests += 1
        user = text
        if attempt > 1:
            user = (
                "Translate the text below. Copy each [[n]] placeholder unchanged and in place; "
                "there must be exactly the same placeholders in your answer.\n\n" + text
            )
        body = json.dumps(
            {
                "model": model,
                "stream": False,
                "think": False,
                "keep_alive": "15m",
                "options": {"temperature": 0.0, "num_ctx": 4096, "num_predict": 2048},
                "messages": [
                    {"role": "system", "content": self.system_prompt},
                    {"role": "user", "content": user},
                ],
            }
        ).encode("utf-8")
        request = urllib.request.Request(
            self.url + "/api/chat", data=body, headers={"Content-Type": "application/json"}
        )
        try:
            with urllib.request.urlopen(request, timeout=self.timeout) as response:
                payload = json.loads(response.read().decode("utf-8"))
        except urllib.error.HTTPError as exc:
            detail = ""
            with contextlib.suppress(Exception):  # the body is only for the message
                detail = json.loads(exc.read().decode("utf-8")).get("error", "")
            raise TranslationServiceError(
                f"Ollama respondeu HTTP {exc.code} para o modelo {model}: {detail or 'sem detalhe'}"
            ) from exc
        except (urllib.error.URLError, TimeoutError, OSError) as exc:
            raise TranslationServiceError(f"Ollama não respondeu em {self.url}: {exc}") from exc
        except (ValueError, KeyError, TypeError) as exc:
            raise TranslationServiceError(f"resposta inesperada do Ollama: {exc}") from exc
        message = payload.get("message") or {}
        return str(message.get("content") or "").strip()


class DeepLTranslator:
    """The official DeepL API, free or paid key, one paragraph per request.

    Placeholders travel as XML tags (``<x i="3"/>``), which the API is told
    to leave alone and copies into place.  ``pt`` is sent as Brazilian
    Portuguese.  A 456 is the monthly quota running out; that ends the run
    with a message rather than failing paragraph by paragraph.
    """

    name = "deepl"
    batch_chars = 0

    def __init__(
        self,
        source: str,
        target: str,
        *,
        key: str,
        log: Callable[[str], object] = print,
        cancelled: Callable[[], bool] = lambda: False,
        on_wait: Callable[[float, float, str], object] | None = None,
    ) -> None:
        self.source = source
        self.target = target
        self.key = key.strip()
        self.log = log
        self.cancelled = cancelled
        self.on_wait = on_wait
        self.requests = 0
        self.pacer = RequestPacer()
        self.cooldown_used = 0.0
        host = "api-free.deepl.com" if self.key.endswith(":fx") else "api.deepl.com"
        self.url = f"https://{host}/v2/translate"

    @staticmethod
    def _deepl_language(code: str, *, target: bool) -> str:
        code = (code or "").strip().lower()
        if target and code in ("pt", "pt-br"):
            return "PT-BR"
        if target and code == "en":
            return "EN-US"
        return code.split("-", 1)[0].upper()

    def __call__(self, text: str) -> str:
        if self.cancelled():
            raise TranslationCancelled()
        tagged = _SENTINEL_RE.sub(lambda m: f'<x i="{m.group(1)}"/>', text)
        params = {
            "text": tagged,
            "target_lang": self._deepl_language(self.target, target=True),
            "tag_handling": "xml",
            "ignore_tags": "x",
            "preserve_formatting": "1",
        }
        if self.source and self.source != "auto":
            params["source_lang"] = self._deepl_language(self.source, target=False)
        request = urllib.request.Request(
            self.url,
            data=urllib.parse.urlencode(params).encode("utf-8"),
            headers={
                "Authorization": f"DeepL-Auth-Key {self.key}",
                "Content-Type": "application/x-www-form-urlencoded;charset=utf-8",
            },
        )
        self.requests += 1
        try:
            with urllib.request.urlopen(request, timeout=REQUEST_TIMEOUT) as response:
                payload = json.loads(response.read().decode("utf-8"))
        except urllib.error.HTTPError as exc:
            if exc.code == 456:
                raise TranslationServiceError("cota mensal do DeepL esgotada (HTTP 456)") from exc
            if exc.code in (401, 403):
                raise TranslationServiceError(f"chave do DeepL recusada (HTTP {exc.code})") from exc
            if exc.code == 429:
                self.pacer.record_rate_limited()
                _wait_for_429(self, "DeepL")
                return self(text)
            raise TranslationServiceError(f"DeepL respondeu HTTP {exc.code}") from exc
        except (urllib.error.URLError, TimeoutError, OSError) as exc:
            raise TranslationServiceError(f"falha de rede ao chamar o DeepL: {exc}") from exc
        except (ValueError, KeyError, TypeError) as exc:
            raise TranslationServiceError(f"resposta inesperada do DeepL: {exc}") from exc
        answer = payload["translations"][0]["text"]
        return re.sub(r'<x\s+i="(\d+)"\s*/?>', lambda m: f"\u27e6{m.group(1)}\u27e7", answer)


class GoogleCloudTranslator:
    """The official Cloud Translation API (v2) with an API key.

    Same engine as the free endpoint, no blocking, paid per character.
    Batches like the free one.
    """

    name = "google-cloud"
    batch_chars = MAX_BATCH_CHARS

    def __init__(
        self,
        source: str,
        target: str,
        *,
        key: str,
        log: Callable[[str], object] = print,
        cancelled: Callable[[], bool] = lambda: False,
        on_wait: Callable[[float, float, str], object] | None = None,
    ) -> None:
        self.source = source
        self.target = target
        self.key = key.strip()
        self.log = log
        self.cancelled = cancelled
        self.on_wait = on_wait
        self.requests = 0
        self.pacer = RequestPacer()
        self.cooldown_used = 0.0

    def __call__(self, text: str) -> str:
        if self.cancelled():
            raise TranslationCancelled()
        params = {"q": text, "target": self.target.split("-", 1)[0], "format": "text", "key": self.key}
        if self.source and self.source != "auto":
            params["source"] = self.source.split("-", 1)[0]
        request = urllib.request.Request(
            "https://translation.googleapis.com/language/translate/v2",
            data=urllib.parse.urlencode(params).encode("utf-8"),
            headers={"Content-Type": "application/x-www-form-urlencoded;charset=utf-8"},
        )
        self.requests += 1
        try:
            with urllib.request.urlopen(request, timeout=REQUEST_TIMEOUT) as response:
                payload = json.loads(response.read().decode("utf-8"))
        except urllib.error.HTTPError as exc:
            if exc.code in (400, 401, 403):
                raise TranslationServiceError(f"chave do Google Cloud recusada (HTTP {exc.code})") from exc
            if exc.code == 429:
                self.pacer.record_rate_limited()
                _wait_for_429(self, "Google Cloud")
                return self(text)
            raise TranslationServiceError(f"Google Cloud respondeu HTTP {exc.code}") from exc
        except (urllib.error.URLError, TimeoutError, OSError) as exc:
            raise TranslationServiceError(f"falha de rede ao chamar o Google Cloud: {exc}") from exc
        except (ValueError, KeyError, TypeError) as exc:
            raise TranslationServiceError(f"resposta inesperada do Google Cloud: {exc}") from exc
        return payload["data"]["translations"][0]["translatedText"]


def _wait_for_429(translator: Any, service: str) -> None:
    """A bounded, cancel-aware pause for a keyed service that answered 429.

    Five seconds, ten, twenty... and after the budget the run stops with a
    reason: a paid service that keeps refusing is a quota, not a hiccup.
    """
    waited = translator.pacer.rate_limited
    seconds = min(5.0 * 2 ** max(waited - 1, 0), 60.0)
    if translator.cooldown_used + seconds > COOLDOWN_BUDGET_SECONDS:
        raise TranslationServiceError(f"{service} limitou o ritmo (HTTP 429) por tempo demais; tente mais tarde")
    translator.log(f"  - {service} pediu para esperar (HTTP 429): nova tentativa em {seconds:.0f} s")
    deadline = time.monotonic() + seconds
    while True:
        remaining = deadline - time.monotonic()
        if remaining <= 0:
            break
        if translator.cancelled():
            raise TranslationCancelled()
        if translator.on_wait is not None:
            translator.on_wait(remaining, seconds, "HTTP 429")
        time.sleep(min(0.5, remaining))
    translator.cooldown_used += seconds


# --------------------------------------------------------------------------
# Provider configuration
# --------------------------------------------------------------------------

PROVIDER_CONFIG_FILE = "translator.json"
PROVIDER_CONFIG_DEFAULTS: dict[str, Any] = {
    "_help": (
        "Serviços do tradutor do ChessBook Studio. 'provider' é o padrão do diálogo: "
        "google (gratuito, sem chave, sujeito a bloqueio por excesso de uso), ollama (modelo local, "
        "sem cota), deepl (chave em deepl_key; termina em ':fx' na conta gratuita) ou "
        "google-cloud (chave de API em google_cloud_key)."
    ),
    "provider": "google",
    "deepl_key": "",
    "google_cloud_key": "",
    "ollama": {
        "url": "http://localhost:11434",
        "model": "gemma4:e4b",
        "fallback_model": "translategemma:4b",
    },
}


def load_provider_config(log: Callable[[str], object] = print) -> dict[str, Any]:
    """The service configuration, written with defaults on first use."""
    path = data_dir() / PROVIDER_CONFIG_FILE
    config = json.loads(json.dumps(PROVIDER_CONFIG_DEFAULTS))
    if not path.exists():
        path.write_text(json.dumps(config, ensure_ascii=False, indent=2), encoding="utf-8")
        return config
    try:
        loaded = json.loads(path.read_text(encoding="utf-8-sig"))
    except (OSError, ValueError) as exc:
        log(f"[AVISO] {path.name} ignorado: {exc}")
        return config
    if isinstance(loaded, dict):
        for key, value in loaded.items():
            if key == "ollama" and isinstance(value, dict):
                config["ollama"].update({k: v for k, v in value.items() if isinstance(v, str)})
            elif isinstance(value, str):
                config[key] = value
    return config


def ollama_models(url: str, timeout: float = 2.0) -> list[str] | None:
    """The models a local Ollama serves, or ``None`` when it is not running."""
    try:
        with urllib.request.urlopen(url.rstrip("/") + "/api/tags", timeout=timeout) as response:
            payload = json.loads(response.read().decode("utf-8"))
    except Exception:  # any failure means "not available"
        return None
    return [str(model.get("name", "")) for model in payload.get("models", []) if model.get("name")]


def available_providers(config: dict[str, Any]) -> list[tuple[str, str, str]]:
    """``(id, label, model)`` for every service usable right now, Google first."""
    providers = [("google", "Google Translate (gratuito, sem chave)", "")]
    ollama = config.get("ollama", {})
    models = ollama_models(ollama.get("url", "http://localhost:11434"))
    if models:
        wanted = ollama.get("model", "")
        model = wanted if wanted in models else models[0]
        note = "" if wanted in models else f" — '{wanted}' não está instalado; usando o primeiro disponível"
        providers.append(("ollama", f"Ollama local — {model}{note}", model))
    if config.get("deepl_key"):
        providers.append(("deepl", "DeepL (chave configurada)", ""))
    if config.get("google_cloud_key"):
        providers.append(("google-cloud", "Google Cloud Translation (chave configurada)", ""))
    return providers


def make_translator(
    provider: str,
    config: dict[str, Any],
    source: str,
    target: str,
    *,
    model: str = "",
    log: Callable[[str], object] = print,
    cancelled: Callable[[], bool] = lambda: False,
    on_wait: Callable[[float, float, str], object] | None = None,
) -> Any:
    """The translator object for *provider*, ready for the pipeline."""
    common = {"log": log, "cancelled": cancelled, "on_wait": on_wait}
    if provider == "ollama":
        ollama = config.get("ollama", {})
        return OllamaTranslator(
            source,
            target,
            url=ollama.get("url", "http://localhost:11434"),
            model=model or ollama.get("model", "gemma4:e4b"),
            fallback_model=ollama.get("fallback_model", ""),
            **common,
        )
    if provider == "deepl":
        return DeepLTranslator(source, target, key=config.get("deepl_key", ""), **common)
    if provider == "google-cloud":
        return GoogleCloudTranslator(source, target, key=config.get("google_cloud_key", ""), **common)
    return GoogleTranslator(source, target, **common)


# --------------------------------------------------------------------------
# Memory and glossary
# --------------------------------------------------------------------------


def data_dir() -> Path:
    root = Path(os.environ.get("APPDATA", Path.home())) / "ChessBook Studio"
    root.mkdir(parents=True, exist_ok=True)
    return root


class TranslationMemory(MutableMapping):
    """``original -> translation`` for one language pair, in SQLite.

    The table is the one the first TranslatePGN created; a memory built up
    with it keeps working, and the book translator shares it.  Translations
    from a service other than Google are kept apart (``pt@ollama``), so a
    later run with Google does not inherit a local model's sentences.
    """

    def __init__(self, path: Path, source: str, target: str, *, provider: str = "google") -> None:
        self.source = source
        self.target = target if provider in ("", "google") else f"{target}@{provider}"
        self.connection = sqlite3.connect(path)
        self.connection.execute(
            """
            CREATE TABLE IF NOT EXISTS translations (
                original TEXT NOT NULL,
                source TEXT NOT NULL,
                target TEXT NOT NULL,
                translated TEXT NOT NULL,
                PRIMARY KEY (original, source, target)
            )
            """
        )
        self.written = 0

    def __getitem__(self, original: str) -> str:
        row = self.connection.execute(
            "SELECT translated FROM translations WHERE original=? AND source=? AND target=?",
            (original, self.source, self.target),
        ).fetchone()
        if row is None:
            raise KeyError(original)
        return row[0]

    def __setitem__(self, original: str, translated: str) -> None:
        self.connection.execute(
            "INSERT OR REPLACE INTO translations(original, source, target, translated) "
            "VALUES (?, ?, ?, ?)",
            (original, self.source, self.target, translated),
        )
        self.written += 1
        if self.written % 50 == 0:
            self.connection.commit()

    def __delitem__(self, original: str) -> None:
        self.connection.execute(
            "DELETE FROM translations WHERE original=? AND source=? AND target=?",
            (original, self.source, self.target),
        )

    def __iter__(self) -> Iterator[str]:
        rows = self.connection.execute(
            "SELECT original FROM translations WHERE source=? AND target=?",
            (self.source, self.target),
        )
        return (row[0] for row in rows)

    def __len__(self) -> int:
        return self.connection.execute(
            "SELECT COUNT(*) FROM translations WHERE source=? AND target=?",
            (self.source, self.target),
        ).fetchone()[0]

    def close(self) -> None:
        self.connection.commit()
        self.connection.close()


GLOSSARY_TEMPLATE = """# -*- coding: utf-8 -*-
# Glossário dos tradutores do ChessBook Studio (TranslateBook e TranslatePGN).
#
# Cada regra é uma tupla de 2 a 5 campos: (padrão, substituição, tipo,
# prioridade, escopo). Só escreva os campos que precisar.
#
#   tipo:       'cleanup'    aplicada ao ORIGINAL antes de enviar ao serviço
#               'automatic'  aplicada à TRADUÇÃO ao voltar, sem revisão
#               'suggestion' nunca aplicada; vira aviso no relatório de QA
#                            quando o padrão ainda aparece na tradução
#   prioridade: inteiro, maior roda antes (padrão 0); entre iguais, o padrão
#               mais longo roda antes
#   escopo:     idioma de destino ('pt'), par ('en>pt') ou '*' para todos
#
# Um padrão todo em minúsculas casa sem distinguir maiúsculas; qualquer
# maiúscula torna a regra sensível a caixa. '@casa@' no padrão vale pelas 64
# casas do tabuleiro. O texto substituído por uma regra fica congelado para as
# seguintes, então a ordem em que você escreve as regras não muda o resultado.
#
# O programa já vem com terminologia de xadrez (inglês -> pt, es, fr, de, it,
# ru) como sugestão; uma regra sua com o mesmo padrão e escopo substitui a dele.

escopo = 'pt'

substituicoes = [
    ('(D)', '', 'cleanup', 0, '*'),
    ('×', 'x', 'automatic', 0, '*'),
]
"""


def load_glossary(log: Callable[[str], object] = print) -> list[Rule]:
    """The user's rules merged with the seed; a first run writes the template."""
    path = data_dir() / "glossary.txt"
    if not path.exists():
        path.write_text(GLOSSARY_TEMPLATE, encoding="utf-8")
        log(f"Glossário criado em {path} (edite-o para acrescentar regras).")
    try:
        user_rules = load_rules(str(path))
    except GlossaryError as exc:
        log(f"[AVISO] Glossário ignorado: {exc}")
        user_rules = []
    else:
        log(f"Glossário: {len(user_rules)} regra(s) sua(s) + {len(SEED_RULES)} da semente.")
    return merge_rules(user_rules, SEED_RULES)


# --------------------------------------------------------------------------
# Report
# --------------------------------------------------------------------------


def write_qa_report(
    path: Path,
    report: TranslationReport,
    translations: MutableMapping[str, str] | dict[str, str],
    source: str,
    target: str,
    *,
    unit_name: str = "Comentários",
) -> None:
    lines = [
        f"Relatório de QA — tradução {source} -> {target}",
        "",
        f"{unit_name} distintos: {report.total}",
        f"  traduzidos agora:     {report.translated}",
        f"  da memória:           {report.cached}",
        f"  esvaziados (cleanup): {report.cleaned_empty}",
        f"  falhas:               {report.failed}",
        f"  com aviso de QA:      {report.flagged}",
        f"Requisições ao serviço: {report.requests} "
        f"(lotes desalinhados: {report.misaligned_batches})",
    ]
    if report.aborted:
        lines.append("EXECUÇÃO ABORTADA pelo disjuntor: o serviço parou de responder.")
    if report.failures:
        lines += ["", "=" * 72, "FALHAS (o texto ficou no idioma original)", "=" * 72]
        for failure in report.failures:
            lines += ["", f"[{failure.reason}]", failure.text]
    if report.warnings:
        lines += ["", "=" * 72, "AVISOS DE QA (revisar)", "=" * 72]
        for original, warnings in report.warnings.items():
            lines += ["", "ORIGINAL:  " + original, "TRADUÇÃO:  " + translations.get(original, "")]
            lines += ["  - " + warning for warning in warnings]
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text("\n".join(lines) + "\n", encoding="utf-8")
