"""What every translation plugin needs besides the pipeline: the service, the
memory, the user's glossary and the QA report.

Nothing here knows about Sigil or Qt.  The plugins add the dialogs; this
module knows the data folder and its files.  The connection, the waiting and
the database are in Rust, in ``chessbook/rust/io``; what is asked and how an
answer is read, in ``chessbook/rust/core/src/translate/service.rs``.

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

import json
import os
import random
import urllib.parse
import urllib.request
from collections.abc import Callable, Iterator, MutableMapping
from dataclasses import asdict
from pathlib import Path
from typing import Any

from sigil_chess import _core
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


class TranslationCancelled(Exception):
    """The user pressed Cancel."""


def _service_url(service: str, key: str) -> str:
    return call("translate.service_url", {"service": service, "key": key})


def _proxy_for(url: str) -> str:
    """The system's proxy for *url*, or "" for a direct connection.

    Asked here because Python knows where every system keeps it, and that a
    service on this machine is not reached through one.
    """
    parts = urllib.parse.urlsplit(url)
    if urllib.request.proxy_bypass(parts.netloc):
        return ""
    return urllib.request.getproxies().get(parts.scheme, "")


class RequestPacer:
    """Interval between requests that reacts to what the service answers."""

    def __init__(
        self, multiplier: float = 1.0, clean_run: int = 0, rate_limited: int = 0
    ) -> None:
        self.multiplier = multiplier
        self.clean_run = clean_run
        self.rate_limited = rate_limited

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

    def __init__(
        self,
        source: str,
        target: str,
        *,
        key: str = "",
        log: Callable[[str], object] = print,
        cancelled: Callable[[], bool] = lambda: False,
        on_wait: Callable[[float, float, str], object] | None = None,
    ) -> None:
        self.source = source
        self.target = target
        self.key = key.strip()
        self.url = _service_url(self.name, self.key)
        self.log = log
        self.cancelled = cancelled
        self.on_wait = on_wait
        self._native = _core.Translator(
            self.name,
            url=self.url,
            source=source,
            target=target,
            key=self.key,
            proxy=_proxy_for(self.url),
            service_error=TranslationServiceError,
            cancelled_error=TranslationCancelled,
        )

    def __call__(self, text: str) -> str:
        return self._native.translate(text, self.log, self.cancelled, self.on_wait)

    @property
    def requests(self) -> int:
        return self._native.tally()["requests"]

    @property
    def cooldowns(self) -> int:
        """429s since the last answer."""
        return self._native.tally()["cooldowns"]

    @property
    def cooldown_used(self) -> float:
        """The seconds all the 429s have cost."""
        return self._native.tally()["cooldown_used"]

    @property
    def pacer(self) -> RequestPacer:
        """The pace the next request will be made at."""
        tally = self._native.tally()
        return RequestPacer(tally["multiplier"], tally["clean_run"], tally["rate_limited"])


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
        self.models = [model]
        if fallback_model and fallback_model != model:
            self.models.append(fallback_model)
        self.log = log
        self.cancelled = cancelled
        self.on_wait = on_wait
        self.timeout = timeout
        self.pacer = RequestPacer()  # unused, kept so the plugins can read .rate_limited
        self.cooldown_used = 0.0
        self._native = _core.Model(
            self.url,
            self.models,
            source=source,
            target=target,
            proxy=_proxy_for(self.url),
            timeout=timeout,
            service_error=TranslationServiceError,
            cancelled_error=TranslationCancelled,
        )

    def __call__(self, text: str) -> str:
        return self._native.translate(text, self.log, self.cancelled)

    @property
    def requests(self) -> int:
        return self._native.requests

    @property
    def retries(self) -> int:
        """Answers that came back with damaged placeholders."""
        return self._native.retries

    @property
    def system_prompt(self) -> str:
        return self._native.system_prompt


class _KeyedTranslator(_ServiceTranslator):
    """What the official APIs share: a key, and a 429 that is a quota."""

    def __init__(self, source: str, target: str, *, key: str, **options: Any) -> None:
        super().__init__(source, target, key=key, **options)


class DeepLTranslator(_KeyedTranslator):
    """The official DeepL API, free or paid key, one paragraph per request.

    Placeholders travel as XML tags (``<x i="3"/>``), which the API is told
    to leave alone and copies into place; the prose around them is escaped to
    match.  ``pt`` is sent as Brazilian Portuguese.
    """

    name = "deepl"
    batch_chars = 0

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
    return _core.ollama_models(url, _proxy_for(url), timeout)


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
        self._native = _core.Memory(path, source, self.target)

    def __getitem__(self, original: str) -> str:
        translated = self._native.get(original)
        if translated is None:
            raise KeyError(original)
        return translated

    def __setitem__(self, original: str, translated: str) -> None:
        self._native.set(original, translated)

    def __delitem__(self, original: str) -> None:
        self._native.delete(original)

    def __iter__(self) -> Iterator[str]:
        return iter(self._native.originals())

    def __len__(self) -> int:
        return self._native.count()

    def close(self) -> None:
        self._native.close()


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
