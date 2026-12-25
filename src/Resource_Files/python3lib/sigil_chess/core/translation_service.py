"""What every translation plugin needs besides the pipeline: the service, the
memory, the user's glossary and the QA report.

Nothing here knows about Sigil or Qt.  The plugins add the dialogs; this
module talks to the network and to the data folder.  What is asked, how an
answer is read, how long to wait and when to give up are the core's:
``translate/service.rs`` and ``translate/attempts.rs``.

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
import http.client
import json
import os
import random
import sqlite3
import time
import urllib.error
import urllib.parse
import urllib.request
from collections.abc import Callable, Iterator, MutableMapping
from dataclasses import asdict
from pathlib import Path
from typing import Any

from sigil_chess._core import call
from sigil_chess.core.comment_translate import (
    TranslationReport,
    TranslationServiceError,
)
from sigil_chess.core.glossary import (
    SEED_RULES,
    GlossaryError,
    Rule,
    load_rules,
    merge_rules,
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

REQUEST_TIMEOUT = 30

_LIMITS = call("translate.service_limits")
#: Seconds, before chance spreads them.
RETRY_BASE_SECONDS = _LIMITS["retry_base_seconds"]
RETRY_BASE_429_SECONDS = _LIMITS["retry_base_429_seconds"]
RETRY_MAX_SECONDS = _LIMITS["retry_max_seconds"]
#: Seconds between requests; the pacer multiplies them after a 429 and relaxes
#: only after a clean streak.
BASE_DELAY = tuple(_LIMITS["base_delay"])
PACE_FIRST_MULTIPLIER = _LIMITS["pace_first_multiplier"]
PACE_GROWTH = _LIMITS["pace_growth"]
PACE_MAX_MULTIPLIER = _LIMITS["pace_max_multiplier"]
PACE_DECAY = _LIMITS["pace_decay"]
PACE_CLEAN_STREAK = _LIMITS["pace_clean_streak"]
#: Batches stay under the service's comfortable request size.
MAX_BATCH_CHARS = 4500

# A 429 costs a wait, not an attempt, with a budget for the whole run after which
# the run gives up and says why.
COOLDOWN_BUDGET_SECONDS = _LIMITS["cooldown_budget_seconds"]

#: A connection that failed, also one cut in the middle of the answer.
NETWORK_ERRORS = (OSError, http.client.HTTPException)
#: An answer that is not JSON, or not JSON of the documented shape.
MALFORMED_ANSWER = (
    ValueError,
    KeyError,
    IndexError,
    TypeError,
    AttributeError,
    OverflowError,  # a number no service sends, and the core does not take
)


class TranslationCancelled(Exception):
    """The user pressed Cancel."""


def _request(function: str, **question: Any) -> urllib.request.Request:
    return urllib.request.Request(**call(f"translate.{function}", question))


def _read(service: str, payload: Any) -> str:
    return call("translate.read_answer", {"service": service, "payload": payload})


def _fetch_json(request: urllib.request.Request, timeout: float) -> Any:
    with urllib.request.urlopen(request, timeout=timeout) as response:
        return json.loads(response.read().decode("utf-8"))


def _wait(
    seconds: float,
    reason: str,
    cancelled: Callable[[], bool],
    on_wait: Callable[[float, float, str], object] | None,
) -> None:
    """Sleep in short slices so Cancel and the countdown stay alive."""
    deadline = time.monotonic() + seconds
    while (remaining := deadline - time.monotonic()) > 0:
        if cancelled():
            raise TranslationCancelled()
        if on_wait is not None and seconds >= 2:
            on_wait(remaining, seconds, reason)
        time.sleep(min(0.5, remaining))


class RequestPacer:
    """Interval between requests that reacts to what the service answers."""

    def __init__(self) -> None:
        self.multiplier = 1.0
        self.clean_run = 0
        self.rate_limited = 0

    def record_rate_limited(self) -> None:
        self._record(refused=True)

    def record_success(self) -> None:
        self._record(refused=False)

    def _record(self, *, refused: bool) -> None:
        vars(self).update(call("translate.pace", {**vars(self), "refused": refused}))

    def next_delay(self) -> float:
        return random.uniform(*BASE_DELAY) * self.multiplier


def retry_delay(attempt: int, status: int | None) -> float:
    delay = call("translate.retry_delay", {"attempt": attempt, "status": status})
    return delay * random.uniform(0.5, 1.5)


class _ServiceTranslator:
    """A service on the network: one request text in, its translation out.

    *on_wait* is told about every pause longer than a moment, as
    ``(remaining, total, reason)`` in seconds, so a progress dialog can show
    a countdown instead of looking frozen; *cancelled* is polled during the
    pause, so Cancel works while the service is being waited for.

    The core knows each service by its *name*: how to ask it, where the answer
    is, and what to do when there is none.
    """

    name: str
    batch_chars: int
    key = ""

    def __init__(
        self,
        source: str,
        target: str,
        *,
        log: Callable[[str], object] = print,
        cancelled: Callable[[], bool] = lambda: False,
        on_wait: Callable[[float, float, str], object] | None = None,
    ) -> None:
        self.source = source
        self.target = target
        self.log = log
        self.cancelled = cancelled
        self.on_wait = on_wait
        self.pacer = RequestPacer()
        self.requests = 0
        #: 429s since the last answer, and the seconds all of them have cost.
        self.cooldowns = 0
        self.cooldown_used = 0.0

    def __call__(self, text: str) -> str:
        attempts = 0
        while True:
            if self.cancelled():
                raise TranslationCancelled()
            self._pace()
            self.requests += 1
            status: int | None = None
            try:
                answer = self._post(text)
            except urllib.error.HTTPError as exc:
                status = exc.code
                failure = {"status": status, "retry_after": exc.headers.get("Retry-After")}
                cause: Exception = exc
            except NETWORK_ERRORS as exc:
                failure, cause = {"network": str(exc)}, exc
            except MALFORMED_ANSWER as exc:
                failure, cause = {"malformed": str(exc)}, exc
            else:
                self.pacer.record_success()
                self.cooldowns = 0
                return answer
            if status == 429:
                self.pacer.record_rate_limited()
                self.cooldowns += 1
            else:
                attempts += 1
            self._recover(failure, cause, attempts, status)

    def _recover(
        self, failure: dict[str, Any], cause: Exception, attempts: int, status: int | None
    ) -> None:
        """Wait until the request may be made again, or raise if it may not."""
        plan = call(
            "translate.after_failure",
            {
                "service": self.name,
                **failure,
                "attempts": attempts,
                "cooldowns": self.cooldowns,
                "rate_limited": self.pacer.rate_limited,
                "cooldown_used": self.cooldown_used,
            },
        )
        if plan["log"]:
            self.log(f"  - {plan['log']}")
        if plan["error"]:
            raise TranslationServiceError(plan["error"]) from cause
        reason = f"HTTP {status}" if status else "rede"
        if plan["cooldown"] is None:
            self._sleep(retry_delay(attempts, status), reason)
        else:
            self._sleep(plan["cooldown"], reason)
            self.cooldown_used += plan["cooldown"]

    def _pace(self) -> None:
        """Wait before a request, for a service that asks for it."""

    def _sleep(self, seconds: float, reason: str = "") -> None:
        _wait(seconds, reason, self.cancelled, self.on_wait)

    def _post(self, text: str) -> str:
        request = _request(
            "request",
            service=self.name,
            text=text,
            source=self.source,
            target=self.target,
            key=self.key,
        )
        return _read(self.name, _fetch_json(request, REQUEST_TIMEOUT))


class GoogleTranslator(_ServiceTranslator):
    """The public endpoint; raises on a dead service.

    It is unofficial and needs no key.  ``sl`` is the declared source
    language: ``auto`` makes the service guess from the text, and a short
    chess comment ("Ng5!", "Diagram") is very little text to guess from.
    """

    name = "google"
    #: Many texts per request, joined by the pipeline's separator.
    batch_chars = MAX_BATCH_CHARS

    def __init__(self, source: str, target: str, **options: Any) -> None:
        super().__init__(source or "auto", target, **options)

    def _pace(self) -> None:
        self._sleep(self.pacer.next_delay())


# --------------------------------------------------------------------------
# Other services
# --------------------------------------------------------------------------

LANGUAGE_NAMES: dict[str, str] = call("translate.language_names")


def language_name(code: str) -> str:
    return call("translate.language_name", {"text": code})


def _glossary_hint(target: str, limit: int = 60) -> str:
    """``knight=cavalo, bishop=bispo, ...`` from the seed, for the model's prompt."""
    return call("translate.glossary_hint", {"target": target, "limit": limit})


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
        self.system_prompt = call("translate.system_prompt", {"source": source, "target": target})

    def __call__(self, text: str) -> str:
        if self.cancelled():
            raise TranslationCancelled()
        prompt_text, expected = call("translate.to_model_placeholders", {"text": text})
        answer = ""
        for model in self.models:
            for attempt in (1, 2):
                answer = call(
                    "translate.from_model_placeholders",
                    {"text": self._chat(model, prompt_text, attempt)},
                )
                if call("translate.sentinels_intact", {"text": answer, "expected": expected}):
                    return answer
                self.retries += 1
                self.log(f"  - {model} alterou os marcadores do bloco; tentativa {attempt + 1}")
                if self.cancelled():
                    raise TranslationCancelled()
        return answer  # the pipeline's own check fails this block with a reason

    def _chat(self, model: str, text: str, attempt: int) -> str:
        self.requests += 1
        request = _request(
            "chat_request",
            url=self.url,
            model=model,
            system=self.system_prompt,
            text=text,
            attempt=attempt,
        )
        try:
            payload = _fetch_json(request, self.timeout)
            answer = _read(self.name, payload)
        except urllib.error.HTTPError as exc:
            detail = ""
            with contextlib.suppress(Exception):  # the body is only for the message
                detail = json.loads(exc.read().decode("utf-8")).get("error", "")
            raise TranslationServiceError(
                f"Ollama respondeu HTTP {exc.code} para o modelo {model}: {detail or 'sem detalhe'}"
            ) from exc
        except NETWORK_ERRORS as exc:
            raise TranslationServiceError(f"Ollama não respondeu em {self.url}: {exc}") from exc
        except MALFORMED_ANSWER as exc:
            raise TranslationServiceError(f"resposta inesperada do Ollama: {exc}") from exc
        if payload.get("done_reason") == "length":
            raise TranslationServiceError(
                f"resposta cortada: o parágrafo passou do limite do modelo {model}"
            )
        return answer


class _KeyedTranslator(_ServiceTranslator):
    """What the official APIs share: a key, and a 429 that is a quota."""

    def __init__(self, source: str, target: str, *, key: str, **options: Any) -> None:
        super().__init__(source, target, **options)
        self.key = key.strip()


class DeepLTranslator(_KeyedTranslator):
    """The official DeepL API, free or paid key, one paragraph per request.

    Placeholders travel as XML tags (``<x i="3"/>``), which the API is told
    to leave alone and copies into place; the prose around them is escaped to
    match.  ``pt`` is sent as Brazilian Portuguese.
    """

    name = "deepl"
    batch_chars = 0

    @property
    def url(self) -> str:
        return call("translate.deepl_url", {"key": self.key})

    @staticmethod
    def _deepl_language(code: str, *, target: bool) -> str:
        return call("translate.deepl_language", {"text": code, "is_target": target})


class GoogleCloudTranslator(_KeyedTranslator):
    """The official Cloud Translation API (v2) with an API key.

    Same engine as the free endpoint, no blocking, paid per character.
    Batches like the free one.
    """

    name = "google-cloud"
    batch_chars = MAX_BATCH_CHARS


# --------------------------------------------------------------------------
# Provider configuration
# --------------------------------------------------------------------------

PROVIDER_CONFIG_FILE = "translator.json"
PROVIDER_CONFIG_DEFAULTS: dict[str, Any] = call("translate.default_config")


def load_provider_config(log: Callable[[str], object] = print) -> dict[str, Any]:
    """The service configuration, written with defaults on first use."""
    path = data_dir() / PROVIDER_CONFIG_FILE
    config = call("translate.default_config")
    if not path.exists():
        path.write_text(json.dumps(config, ensure_ascii=False, indent=2), encoding="utf-8")
        return config
    try:
        loaded = json.loads(path.read_text(encoding="utf-8-sig"))
    except (OSError, ValueError) as exc:
        log(f"[AVISO] {path.name} ignorado: {exc}")
        return config
    return call("translate.merge_config", {"loaded": loaded})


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
    url = config.get("ollama", {}).get("url", "http://localhost:11434")
    providers = call(
        "translate.available_providers", {"config": config, "models": ollama_models(url)}
    )
    return [(ident, label, model) for ident, label, model in providers]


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
        # Autocommit: a run spends its time waiting for the network, and a
        # transaction left open meanwhile locks every other plugin out.
        self.connection = sqlite3.connect(path, isolation_level=None, timeout=30)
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
    text = call(
        "translate.qa_report",
        {
            "report": asdict(report),
            "translations": {
                original: translations.get(original, "") for original in report.warnings
            },
            "source": source,
            "target": target,
            "unit_name": unit_name,
        },
    )
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")
