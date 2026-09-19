#!/usr/bin/env python3

"""Translate the comments of a PGN file, chess-aware.

For a book that is already an EPUB, use ``TranslateBook`` instead: it
translates the chapters of the open book in place.  This plugin is for the
PGN *before* the book is built.

The chess knowledge lives in ``sigil_chess.core.comment_translate`` (notation
protection, batching, failure isolation, glossary, quality warnings) and the
service, memory and glossary in ``sigil_chess.core.translation_service``.
This file is the part that talks to Sigil: the dialogs, the progress bar and
the file to write.

A comment the service cannot translate stays in the original language and is
listed in the report; the file is written anyway.  Only a run of consecutive
batches with no answer at all stops the run, and even then what was already
translated is written.
"""

from __future__ import annotations

import faulthandler
import os
import sys
import traceback
from pathlib import Path

try:
    from sigil_chess.core.comment_translate import (
        TranslationAborted,
        TranslationReport,
        translate_games,
    )
    from sigil_chess.core.pgn import game_to_pgn, read_pgn_file
    from sigil_chess.core.translation_service import (
        TranslationCancelled,
        TranslationMemory,
        available_providers,
        data_dir,
        load_glossary,
        load_provider_config,
        make_translator,
        write_qa_report,
    )
except ImportError as exc:  # pragma: no cover
    print(f"ChessBook core not found: {exc}")
    raise


CRASH_LOG = "TranslatePGN-crash.log"


def run(bk):
    # A native crash (access violation, Qt abort) kills the interpreter before
    # the launcher can report anything: Sigil shows "Launcher process crashed"
    # and nothing else.  The fault handler writes the Python stack of such a
    # crash to a file in the data folder, so the next report has a location.
    log_path = data_dir() / CRASH_LOG
    crash_log = open(log_path, "w", encoding="utf-8")  # noqa: SIM115 - must outlive run()
    faulthandler.enable(file=crash_log, all_threads=True)
    try:
        return _run(bk)
    except Exception:
        traceback.print_exc()
        print("TranslatePGN falhou; o traceback acima contém a causa completa.")
        return 1
    finally:
        faulthandler.disable()
        crash_log.close()
        if log_path.exists() and log_path.stat().st_size == 0:
            log_path.unlink()


def _run(bk):
    prefs = bk.getPrefs()
    source_file = _choose_file(prefs.get("last_dir") or "")
    if not source_file:
        print("Cancelado.")
        return 0

    source = _ask_text(
        "Idioma de origem",
        "Código ISO do idioma dos comentários (en, ru, es...). "
        "'auto' deixa o serviço adivinhar, o que erra em comentários curtos:",
        prefs.get("source_language") or "en",
    )
    if not source:
        print("Cancelado.")
        return 0
    target = _ask_text(
        "Idioma de destino", "Código ISO, por exemplo pt ou pt-br:", prefs.get("target_language") or "pt"
    )
    if not target:
        print("Cancelado.")
        return 0
    source = source.strip().lower()
    target = target.strip().lower()

    parsed = read_pgn_file(source_file)
    if not parsed.games:
        print("Nenhuma partida lida do PGN.")
        return 1
    print(f"{len(parsed.games)} partida(s) lida(s) de {source_file}")

    config = load_provider_config(print)
    chosen = _choose_provider(prefs, config)
    if chosen is None:
        print("Cancelado.")
        return 0
    provider, provider_label, model = chosen
    print(f"Serviço: {provider_label}")

    glossary = load_glossary(print)
    memory = TranslationMemory(
        data_dir() / "translation_cache.sqlite3", source, target, provider=provider
    )
    print(f"Memória de tradução: {len(memory)} texto(s) já conhecidos para {source} -> {memory.target}.")

    progress = _make_progress(target)
    cancelled = progress.cancelled if progress is not None else (lambda: False)
    on_wait = progress.wait if progress is not None else None
    translator = make_translator(
        provider, config, source, target, model=model, log=print, cancelled=cancelled, on_wait=on_wait
    )

    report: TranslationReport | None = None
    translations: dict = {}
    try:
        translations, report = translate_games(
            parsed.games,
            translator,
            cache=memory,
            glossary=glossary,
            source=source,
            target=target,
            max_batch_chars=translator.batch_chars,
            progress=progress,
        )
    except TranslationAborted as exc:
        report = exc.report
        translations = exc.translations
        print(f"[ABORTADO] {exc}. O que já foi traduzido será gravado.")
    except TranslationCancelled:
        print(
            "Tradução cancelada pelo usuário. Nenhum arquivo foi gravado; "
            "a memória guarda o que já foi traduzido."
        )
        return 0
    finally:
        if progress is not None:
            progress.close()
        memory.close()

    destination = _choose_output(source_file, target)
    if not destination:
        print("Cancelado. A memória guarda o que já foi traduzido.")
        return 0
    payload = "\n".join(game_to_pgn(game) for game in parsed.games)
    Path(destination).write_text(payload, encoding="utf-8", newline="")

    qa_path = Path(destination).with_suffix(".qa.txt")
    write_qa_report(qa_path, report, translations, source, target)

    prefs["last_dir"] = os.path.dirname(source_file)
    prefs["source_language"] = source
    prefs["target_language"] = target
    prefs["provider"] = provider
    bk.savePrefs(prefs)

    print(
        f"Comentários distintos: {report.total} — traduzidos {report.translated}, "
        f"da memória {report.cached}, falhas {report.failed}, com aviso de QA {report.flagged}."
    )
    print(f"Requisições: {report.requests} (429 recebidos: {translator.pacer.rate_limited}).")
    print("Notação preservada em inglês; o construtor do livro aplica o idioma da notação.")
    print(f"Arquivo salvo: {destination}")
    print(f"Relatório de QA: {qa_path}")
    return 0 if not report.aborted else 1


def _choose_provider(prefs, config):
    """Which service to use, from the ones usable right now."""
    providers = available_providers(config)
    if len(providers) == 1:
        return providers[0]
    preferred = prefs.get("provider") or config.get("provider") or "google"
    labels = [label for _, label, _ in providers]
    current = next((index for index, (ident, _, _) in enumerate(providers) if ident == preferred), 0)
    QtWidgets = _qt()
    if QtWidgets is None:  # pragma: no cover - headless
        return providers[current]
    label, accepted = QtWidgets.QInputDialog.getItem(
        None, "Serviço de tradução", "Traduzir com:", labels, current, False
    )
    if not accepted:
        return None
    return providers[labels.index(label)]


# --------------------------------------------------------------------------
# Qt glue
# --------------------------------------------------------------------------

# The plugin runs in its own Python process, where nobody has created a
# QApplication.  A widget constructed without one does not raise: Qt aborts
# the process, and Sigil reports "Launcher process crashed".  The application
# object is created once, on first use, and kept alive for the whole run.
_QT_APP = None


def _qt():
    """``QtWidgets`` with a live QApplication, or ``None`` when Qt is absent."""
    global _QT_APP
    try:
        from plugin_utils import QtWidgets
    except ImportError:  # pragma: no cover - headless
        return None
    if _QT_APP is None:
        _QT_APP = QtWidgets.QApplication.instance() or QtWidgets.QApplication(sys.argv)
    return QtWidgets


def _make_progress(target):
    """A progress callback that keeps Sigil's Qt UI responsive."""
    QtWidgets = _qt()
    if QtWidgets is None:
        return None

    dialog = QtWidgets.QProgressDialog("Preparando tradução...", "Cancelar", 0, 1)
    dialog.setWindowTitle("Traduzindo comentários de xadrez")
    dialog.setAutoClose(False)
    dialog.setAutoReset(False)
    dialog.setMinimumDuration(0)
    dialog.show()
    QtWidgets.QApplication.processEvents()

    def update(done, total, _value):
        if dialog.wasCanceled():
            raise TranslationCancelled()
        dialog.setMaximum(max(total, 1))
        dialog.setValue(done)
        dialog.setLabelText(f"Traduzindo comentário {done} de {total} para {target}...")
        QtWidgets.QApplication.processEvents()

    def cancelled():
        QtWidgets.QApplication.processEvents()
        return dialog.wasCanceled()

    def wait(remaining, total, reason):
        if dialog.wasCanceled():
            raise TranslationCancelled()
        why = "o serviço pediu para esperar" if reason == "HTTP 429" else f"falha ({reason})"
        dialog.setLabelText(
            f"{why}: nova tentativa em {remaining:.0f} s (de {total:.0f} s). Cancelar interrompe."
        )
        QtWidgets.QApplication.processEvents()

    update.cancelled = cancelled
    update.wait = wait
    update.close = dialog.close
    return update


def _choose_file(start_dir):
    QtWidgets = _qt()
    if QtWidgets is None:  # pragma: no cover - headless
        return input("Caminho do PGN: ").strip()
    path, _ = QtWidgets.QFileDialog.getOpenFileName(
        None, "Escolher PGN", start_dir, "PGN (*.pgn);;Todos os arquivos (*)"
    )
    return path


def _choose_output(source_file, target):
    default = str(Path(source_file).with_name(f"{Path(source_file).stem}_{target}.pgn"))
    QtWidgets = _qt()
    if QtWidgets is None:  # pragma: no cover - headless
        return input(f"Salvar como [{default}]: ").strip() or default
    return QtWidgets.QFileDialog.getSaveFileName(
        None, "Salvar PGN traduzido", default, "PGN (*.pgn);;Todos os arquivos (*)"
    )[0]


def _ask_text(title, label, default):
    QtWidgets = _qt()
    if QtWidgets is None:  # pragma: no cover - headless
        return input(f"{label} [{default}]: ").strip() or default
    value, accepted = QtWidgets.QInputDialog.getText(None, title, label, text=default)
    return value if accepted else ""
