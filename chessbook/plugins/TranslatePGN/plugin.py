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

import os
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
        data_dir,
        load_glossary,
        load_provider_config,
        make_translator,
        write_qa_report,
    )
    from sigil_chess.plugin_ui import (
        ask_text,
        ask_yes_no,
        choose_provider,
        make_progress,
        qt_widgets,
        run_logged,
    )
except ImportError as exc:  # pragma: no cover
    print(f"ChessBook core not found: {exc}")
    raise


MAX_REPORTED_LOSSES = 20


def run(bk):
    return run_logged("TranslatePGN", data_dir(), lambda: _run(bk))


def _run(bk):
    prefs = bk.getPrefs()
    source_file = _choose_file(prefs.get("last_dir") or "")
    if not source_file:
        print("Cancelado.")
        return 0

    source = ask_text(
        "Idioma de origem",
        "Código ISO do idioma dos comentários (en, ru, es...). "
        "'auto' deixa o serviço adivinhar, o que erra em comentários curtos:",
        prefs.get("source_language") or "en",
    )
    if not source:
        print("Cancelado.")
        return 0
    target = ask_text(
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

    lost = [issue for issue in parsed.issues if issue.is_error or issue.code == "pgn.unparsed_token"]
    if lost and not _accept_losses(lost):
        print("Cancelado. Corrija o PGN e rode de novo; nada foi gravado.")
        return 0

    config = load_provider_config(print)
    chosen = choose_provider(prefs, config)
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

    progress = make_progress("Traduzindo comentários de xadrez", "comentário", target)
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


def _accept_losses(lost):
    """The file is rewritten from what was read; what was not read is lost."""
    print(f"{len(lost)} trecho(s) do PGN não puderam ser lidos:")
    for issue in lost[:MAX_REPORTED_LOSSES]:
        print(f"  partida {issue.game_index + 1}: {issue.message}")
    if len(lost) > MAX_REPORTED_LOSSES:
        print(f"  ... e mais {len(lost) - MAX_REPORTED_LOSSES}.")
    return ask_yes_no(
        "PGN com erros",
        f"{len(lost)} trecho(s) do PGN não puderam ser lidos. O primeiro: {lost[0].message}\n\n"
        "Eles NÃO estarão no arquivo traduzido (o original não muda). Traduzir assim mesmo?",
        default=False,
    )


def _choose_file(start_dir):
    QtWidgets = qt_widgets()
    if QtWidgets is None:  # pragma: no cover - headless
        return input("Caminho do PGN: ").strip()
    path, _ = QtWidgets.QFileDialog.getOpenFileName(
        None, "Escolher PGN", start_dir, "PGN (*.pgn);;Todos os arquivos (*)"
    )
    return path


def _choose_output(source_file, target):
    default = str(Path(source_file).with_name(f"{Path(source_file).stem}_{target}.pgn"))
    QtWidgets = qt_widgets()
    if QtWidgets is None:  # pragma: no cover - headless
        return input(f"Salvar como [{default}]: ").strip() or default
    return QtWidgets.QFileDialog.getSaveFileName(
        None, "Salvar PGN traduzido", default, "PGN (*.pgn);;Todos os arquivos (*)"
    )[0]


def ask_text(title, label, default):
    QtWidgets = qt_widgets()
    if QtWidgets is None:  # pragma: no cover - headless
        return input(f"{label} [{default}]: ").strip() or default
    value, accepted = QtWidgets.QInputDialog.getText(None, title, label, text=default)
    return value if accepted else ""
