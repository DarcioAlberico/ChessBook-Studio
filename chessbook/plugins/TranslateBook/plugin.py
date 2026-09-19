#!/usr/bin/env python3

"""Translate the prose of the open EPUB in place, chess-aware.

This is the translator for a book that already exists as an EPUB -- the
chapters Sigil shows in the Book Browser.  It reads every XHTML file, cuts
it into paragraphs, headings, list items and run-in comments, sends the
prose through a machine-translation service with every tag and every move
hidden behind a sentinel, and writes the answer back into the same markup.
Game headers, movetext, diagrams and code are never touched; the notation
inside the prose is converted to the target language's piece letters when
both languages are known.

What it shares with ``TranslatePGN``: the glossary
(``%APPDATA%\\ChessBook Studio\\glossary.txt``), the translation memory, the
service with its retries and pacing, and the QA report.

Nothing is saved to disk by the plugin: the book is modified in Sigil, and
saving it is the user's decision.
"""

from __future__ import annotations

import faulthandler
import re
import sys
import traceback
from collections import Counter
from datetime import datetime

try:
    from sigil_chess.core.san import PIECE_LETTERS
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
    from sigil_chess.core.xhtml_translate import (
        has_prose,
        prepare_document,
        took_effect,
        translate_documents,
    )
except ImportError as exc:  # pragma: no cover
    print(f"ChessBook core not found: {exc}")
    raise


CRASH_LOG = "TranslateBook-crash.log"
XHTML_SUFFIXES = (".xhtml", ".html", ".htm")
_DC_LANGUAGE_RE = re.compile(r"(<dc:language(?:\s[^>]*)?>)([^<]*)(</dc:language>)", re.I)


def run(bk):
    log_path = data_dir() / CRASH_LOG
    crash_log = open(log_path, "w", encoding="utf-8")  # noqa: SIM115 - must outlive run()
    faulthandler.enable(file=crash_log, all_threads=True)
    try:
        return _run(bk)
    except Exception:
        traceback.print_exc()
        print("TranslateBook falhou; o traceback acima contém a causa completa.")
        return 1
    finally:
        faulthandler.disable()
        crash_log.close()
        if log_path.exists() and log_path.stat().st_size == 0:
            log_path.unlink()


def _run(bk):
    prefs = bk.getPrefs()
    files = _chosen_files(bk)
    if not files:
        print("O livro não tem arquivos XHTML para traduzir.")
        return 0

    book_language = _book_language(bk)
    sniffed = _sniff_script(bk, files)
    if sniffed and sniffed != book_language:
        print(f"O livro declara dc:language='{book_language or '?'}', mas o texto está em alfabeto {sniffed}.")
    source = _ask_text(
        "Idioma de origem",
        "Código ISO do idioma do livro (en, ru, es...). "
        "'auto' deixa o serviço adivinhar, o que erra em textos curtos:",
        sniffed or book_language or prefs.get("source_language") or "en",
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
    source_base = source.split("-", 1)[0]
    target_base = target.split("-", 1)[0]

    convert = False
    if source_base in PIECE_LETTERS and target_base in PIECE_LETTERS and source_base != target_base:
        convert = _ask_yes_no(
            "Notação",
            f"Converter as letras das peças na prosa de {source} para {target} "
            f"(por exemplo {_example_move(source_base)} → {_example_move(target_base)})?\n\n"
            "Os lances marcados pelo construtor do livro (cb-move) não mudam: "
            "o idioma deles é escolhido ao construir o livro.",
        )
    elif source_base == "auto":
        print("Idioma de origem 'auto': a notação na prosa é protegida no alfabeto inglês e não é convertida.")

    documents = []
    total_units = 0
    for ident, href in files:
        text = bk.readfile(ident)
        if isinstance(text, bytes):
            text = text.decode("utf-8", errors="replace")
        document = prepare_document(href, text, source=None if source_base == "auto" else source_base)
        documents.append((ident, document))
        total_units += sum(1 for unit in document.units if has_prose(unit.protected))
    print(f"{len(documents)} arquivo(s) XHTML, {total_units} bloco(s) com prosa.")
    if total_units == 0:
        print("Nada a traduzir.")
        return 0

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

    try:
        results, report = translate_documents(
            [document for _, document in documents],
            translator,
            source=source_base if source_base != "auto" else "en",
            target=target_base,
            convert_notation=convert,
            cache=memory,
            glossary=glossary,
            max_batch_chars=translator.batch_chars,
            progress=progress,
        )
    except TranslationCancelled:
        print(
            "Tradução cancelada pelo usuário. O livro não foi alterado; "
            "a memória guarda o que já foi traduzido."
        )
        return 0
    finally:
        if progress is not None:
            progress.close()
        memory.close()

    if report.aborted:
        # PluginRunner applies nothing when the plugin fails, and that is the
        # right outcome for a run the service cut short: the memory keeps
        # every block that was translated, so the next run picks them up
        # without a request.
        reason = report.failures[-1].reason if report.failures else "o serviço parou de responder"
        print(f"[ABORTADO] {reason}.")
        print(
            f"O livro NÃO foi alterado. {report.translated} bloco(s) traduzidos nesta execução ficaram "
            "na memória e serão reaproveitados quando você rodar de novo."
        )
        return 1

    changed_files = 0
    for ident, document in documents:
        new_text = results[document.name]
        if new_text != document.source_text:
            bk.writefile(ident, new_text)
            changed_files += 1
    if took_effect(report) and _set_book_language(bk, target):
        print(f"dc:language do livro atualizado para {target}.")

    stamp = datetime.now().strftime("%Y%m%d-%H%M%S")
    qa_path = data_dir() / "reports" / f"{_book_stem(bk)}_{target}_{stamp}.qa.txt"
    translations = {
        unit.protected: unit.translated
        for _, document in documents
        for unit in document.units
        if unit.translated is not None
    }
    write_qa_report(qa_path, report, translations, source, target, unit_name="Blocos")

    prefs["source_language"] = source
    prefs["target_language"] = target
    prefs["provider"] = provider
    bk.savePrefs(prefs)

    print(
        f"Blocos distintos: {report.total} — traduzidos {report.translated}, "
        f"da memória {report.cached}, falhas {report.failed}, com aviso de QA {report.flagged}."
    )
    print(f"Arquivos alterados: {changed_files} de {len(documents)}.")
    if report.skipped:
        print(
            f"Blocos deixados como estão por não estarem no alfabeto de '{source}': {report.skipped} "
            "(já traduzidos, ou noutra língua)."
        )
    print(
        f"Requisições: {report.requests} (429 recebidos: {translator.pacer.rate_limited}, "
        f"tempo esperando o serviço: {translator.cooldown_used:.0f} s)."
    )
    if report.failures:
        reason, count = Counter(failure.reason for failure in report.failures).most_common(1)[0]
        print(f"Motivo mais comum das {report.failed} falha(s), {count} vez(es): {reason}")
    print(f"Relatório de QA: {qa_path}")
    if changed_files:
        print("O livro foi alterado em memória: salve-o no Sigil para manter a tradução.")
    else:
        print("Nenhum arquivo precisou mudar.")
    return 0


# --------------------------------------------------------------------------
# Book helpers
# --------------------------------------------------------------------------


def _chosen_files(bk):
    """The XHTML files to translate: the selection, if the user confirms, else all."""
    all_files = [(ident, href) for ident, href in bk.text_iter() if href.lower().endswith(XHTML_SUFFIXES)]
    selected = []
    try:
        for id_type, ident in bk.selected_iter():
            if id_type == "manifest":
                href = bk.id_to_href(ident, ident)
                if href.lower().endswith(XHTML_SUFFIXES):
                    selected.append((ident, href))
    except Exception:  # pragma: no cover - older launchers
        selected = []
    if selected and len(selected) < len(all_files):
        names = ", ".join(href.rsplit("/", 1)[-1] for _, href in selected[:5])
        if len(selected) > 5:
            names += f" (+{len(selected) - 5})"
        if _ask_yes_no(
            "Arquivos selecionados",
            f"Traduzir só os {len(selected)} arquivo(s) selecionado(s) no navegador do livro?\n{names}\n\n"
            f"'Não' traduz o livro inteiro ({len(all_files)} arquivos).",
        ):
            return selected
    return all_files


_TAG_RE = re.compile(r"<[^>]+>")
_SCRIPT_HINTS = (
    ("ru", re.compile(r"[\u0400-\u04ff]")),
    ("el", re.compile(r"[\u0370-\u03ff]")),
    ("he", re.compile(r"[\u0590-\u05ff]")),
    ("ar", re.compile(r"[\u0600-\u06ff]")),
    ("ja", re.compile(r"[\u3040-\u30ff]")),
    ("zh", re.compile(r"[\u4e00-\u9fff]")),
    ("ko", re.compile(r"[\uac00-\ud7af]")),
)


def _sniff_script(bk, files):
    """A language guess from the alphabet of the first files, or ``""``.

    ``dc:language`` is often wrong on an imported book -- a Russian volume
    tagged ``en`` -- and the wrong source language ruins every batch.  Only
    scripts that are unmistakable are guessed; Latin text keeps the metadata.
    """
    letters = {code: 0 for code, _ in _SCRIPT_HINTS}
    latin = 0
    for ident, _ in files[:20]:
        try:
            text = bk.readfile(ident)
        except Exception:  # pragma: no cover
            continue
        if isinstance(text, bytes):
            text = text.decode("utf-8", errors="replace")
        prose = _TAG_RE.sub(" ", text)
        latin += len(re.findall(r"[A-Za-z\u00c0-\u024f]", prose))
        for code, pattern in _SCRIPT_HINTS:
            letters[code] += len(pattern.findall(prose))
    best = max(letters, key=letters.get)
    return best if letters[best] > latin else ""


def _book_language(bk):
    try:
        metadata = bk.getmetadataxml()
    except Exception:  # pragma: no cover
        return ""
    if isinstance(metadata, bytes):
        metadata = metadata.decode("utf-8", errors="replace")
    match = _DC_LANGUAGE_RE.search(metadata or "")
    return match.group(2).strip().lower() if match else ""


def _set_book_language(bk, target):
    try:
        metadata = bk.getmetadataxml()
    except Exception:  # pragma: no cover
        return False
    if isinstance(metadata, bytes):
        metadata = metadata.decode("utf-8", errors="replace")
    if not _DC_LANGUAGE_RE.search(metadata or ""):
        return False
    updated = _DC_LANGUAGE_RE.sub(lambda m: f"{m.group(1)}{target}{m.group(3)}", metadata, count=1)
    if updated == metadata:
        return False
    bk.setmetadataxml(updated)
    return True


def _book_stem(bk):
    try:
        path = bk.get_epub_filepath() or ""
    except Exception:  # pragma: no cover
        path = ""
    stem = path.replace("\\", "/").rsplit("/", 1)[-1].rsplit(".", 1)[0] if path else ""
    return re.sub(r"[^\w.-]+", "_", stem) or "livro"


def _example_move(language):
    knight = PIECE_LETTERS.get(language, {}).get("N", "N")
    return f"{knight}f3"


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
# the process.  The application object is created once and kept alive.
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
    dialog.setWindowTitle("Traduzindo o livro")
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
        dialog.setLabelText(f"Traduzindo bloco {done} de {total} para {target}...")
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


def _ask_text(title, label, default):
    QtWidgets = _qt()
    if QtWidgets is None:  # pragma: no cover - headless
        return input(f"{label} [{default}]: ").strip() or default
    value, accepted = QtWidgets.QInputDialog.getText(None, title, label, text=default)
    return value if accepted else ""


def _ask_yes_no(title, question):
    QtWidgets = _qt()
    if QtWidgets is None:  # pragma: no cover - headless
        return input(f"{question} [s/N]: ").strip().lower().startswith("s")
    buttons = QtWidgets.QMessageBox.StandardButton
    answer = QtWidgets.QMessageBox.question(None, title, question, buttons.Yes | buttons.No, buttons.Yes)
    return answer == buttons.Yes
