"""The dialogs and the crash log the ChessBook plugins share.

The domain has no Qt dependency and this module keeps it that way: Qt is
imported when a dialog is needed, through the ``plugin_utils`` that ships
beside the calling plugin and pins the Qt runtime.  Without Qt every question
falls back to the console.
"""

from __future__ import annotations

import faulthandler
import sys
import traceback
from collections.abc import Callable
from pathlib import Path
from typing import Any

from sigil_chess.core.translation_service import TranslationCancelled, available_providers

__all__ = [
    "ask_for_pgn",
    "ask_text",
    "ask_yes_no",
    "choose_provider",
    "make_progress",
    "qt_widgets",
    "run_logged",
]


def run_logged(name: str, log_dir: Path, action: Callable[[], int]) -> int:
    """Run a plugin's *action*, leaving a trace however it dies.

    A native crash (access violation, Qt abort) kills the interpreter before
    the launcher can report anything: Sigil shows "Launcher process crashed"
    and nothing else.  The fault handler writes the Python stack of such a
    crash to ``<name>-crash.log``, so the next report has a location.
    """
    log_path = log_dir / f"{name}-crash.log"
    with open(log_path, "w", encoding="utf-8") as crash_log:
        faulthandler.enable(file=crash_log, all_threads=True)
        try:
            return action()
        except Exception:
            traceback.print_exc()
            print(f"{name} falhou; o traceback acima contém a causa completa.")
            return 1
        finally:
            faulthandler.disable()
            if crash_log.tell() == 0:
                crash_log.close()
                log_path.unlink(missing_ok=True)


# The plugin runs in its own Python process, where nobody has created a
# QApplication.  A widget constructed without one does not raise: Qt aborts
# the process, and Sigil reports "Launcher process crashed".  The application
# object is created once, on first use, and kept alive for the whole run.
_APPLICATION = None


def qt_widgets() -> Any:
    """``QtWidgets`` with a live QApplication, or ``None`` when Qt is absent."""
    global _APPLICATION
    try:
        from plugin_utils import QtWidgets
    except ImportError:
        return None
    if _APPLICATION is None:
        _APPLICATION = QtWidgets.QApplication.instance() or QtWidgets.QApplication(sys.argv)
    return QtWidgets


def ask_for_pgn(title: str, start_dir: str) -> str:
    """The PGN file the user picks, or "" when they cancel."""
    QtWidgets = qt_widgets()
    if QtWidgets is None:
        return input(f"{title}: ").strip()
    path, _ = QtWidgets.QFileDialog.getOpenFileName(
        None, title, start_dir, "PGN (*.pgn);;* (*)"
    )
    return path


def ask_text(title: str, label: str, default: str) -> str:
    """The answer, or an empty string when the user cancels."""
    widgets = qt_widgets()
    if widgets is None:
        return input(f"{label} [{default}]: ").strip() or default
    value, accepted = widgets.QInputDialog.getText(None, title, label, text=default)
    return value if accepted else ""


def ask_yes_no(title: str, question: str, *, default: bool = True) -> bool:
    widgets = qt_widgets()
    if widgets is None:
        return input(f"{question} [s/N]: ").strip().lower().startswith("s")
    buttons = widgets.QMessageBox.StandardButton
    answer = widgets.QMessageBox.question(
        None, title, question, buttons.Yes | buttons.No, buttons.Yes if default else buttons.No
    )
    return answer == buttons.Yes


def choose_provider(prefs: dict, config: dict) -> tuple[str, str, str] | None:
    """Which service to use, from the ones usable right now; ``None`` on cancel."""
    providers = available_providers(config)
    preferred = prefs.get("provider") or config.get("provider") or "google"
    identifiers = [identifier for identifier, _, _ in providers]
    current = identifiers.index(preferred) if preferred in identifiers else 0
    widgets = qt_widgets() if len(providers) > 1 else None
    if widgets is None:
        return providers[current]
    labels = [label for _, label, _ in providers]
    label, accepted = widgets.QInputDialog.getItem(
        None, "Serviço de tradução", "Traduzir com:", labels, current, False
    )
    return providers[labels.index(label)] if accepted else None


def make_progress(title: str, unit: str, target: str) -> Any:
    """A progress callback that keeps the dialog responsive; ``None`` without Qt.

    It carries what the translator needs besides: ``cancelled()``, ``wait()``
    for the countdown and ``close()``.
    """
    widgets = qt_widgets()
    if widgets is None:
        return None

    dialog = widgets.QProgressDialog("Preparando tradução...", "Cancelar", 0, 1)
    dialog.setWindowTitle(title)
    dialog.setAutoClose(False)
    dialog.setAutoReset(False)
    dialog.setMinimumDuration(0)
    dialog.show()
    widgets.QApplication.processEvents()

    def update(done: int, total: int, _value: str) -> None:
        if dialog.wasCanceled():
            raise TranslationCancelled()
        dialog.setMaximum(max(total, 1))
        dialog.setValue(done)
        dialog.setLabelText(f"Traduzindo {unit} {done} de {total} para {target}...")
        widgets.QApplication.processEvents()

    def cancelled() -> bool:
        widgets.QApplication.processEvents()
        return dialog.wasCanceled()

    def wait(remaining: float, total: float, reason: str) -> None:
        if dialog.wasCanceled():
            raise TranslationCancelled()
        why = "o serviço pediu para esperar" if reason == "HTTP 429" else f"falha ({reason})"
        dialog.setLabelText(
            f"{why}: nova tentativa em {remaining:.0f} s (de {total:.0f} s). Cancelar interrompe."
        )
        widgets.QApplication.processEvents()

    update.cancelled = cancelled
    update.wait = wait
    update.close = dialog.close
    return update
