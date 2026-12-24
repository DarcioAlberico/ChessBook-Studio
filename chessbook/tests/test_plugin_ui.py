"""The shared plugin dialogs, against a stand-in for ``QtWidgets``."""

import sys
from types import SimpleNamespace

import pytest

from sigil_chess import plugin_ui
from sigil_chess.core.translation_service import TranslationCancelled


class FakeProgress:
    last = None

    def __init__(self, *_args):
        FakeProgress.last = self
        self.cancel = False
        self.closed = False

    def wasCanceled(self):
        return self.cancel

    def setLabelText(self, text):
        self.label = text

    def setValue(self, value):
        self.value = value

    def setMaximum(self, value):
        self.maximum = value

    def close(self):
        self.closed = True

    def __getattr__(self, name):
        if name.startswith("__"):
            raise AttributeError(name)
        return lambda *_args: None


class FakeApplication:
    created = 0

    def __init__(self, _argv):
        FakeApplication.created += 1

    @staticmethod
    def instance():
        return None

    @staticmethod
    def processEvents():
        pass


@pytest.fixture
def qt(monkeypatch):
    """A ``plugin_utils`` whose dialogs answer what the test sets on it."""
    answers = SimpleNamespace(text=("pt", True), item=("Ollama", True), button="yes", file="games.pgn")
    widgets = SimpleNamespace(
        QApplication=FakeApplication,
        QProgressDialog=FakeProgress,
        QInputDialog=SimpleNamespace(
            getText=lambda *_a, **_k: answers.text, getItem=lambda *a: answers.item or (a[3][a[4]], True)
        ),
        QFileDialog=SimpleNamespace(getOpenFileName=lambda *_a: (answers.file, "")),
        QMessageBox=SimpleNamespace(
            StandardButton=SimpleNamespace(Yes=1, No=2),
            question=lambda *a: a[-1] if answers.button == "enter" else 1 if answers.button == "yes" else 2,
        ),
    )
    monkeypatch.setitem(sys.modules, "plugin_utils", SimpleNamespace(QtWidgets=widgets))
    monkeypatch.setattr(plugin_ui, "_APPLICATION", None)
    FakeApplication.created = 0
    return answers


@pytest.fixture
def console(monkeypatch):
    """No Qt; ``input`` answers from a list."""
    monkeypatch.setitem(sys.modules, "plugin_utils", None)
    replies = []
    monkeypatch.setattr("builtins.input", lambda _prompt: replies.pop(0))
    return replies


PROVIDERS = [("google", "Google", ""), ("ollama", "Ollama", "gemma")]


def test_an_application_exists_before_the_first_dialog_and_only_once(qt):
    plugin_ui.ask_text("t", "l", "d")
    plugin_ui.ask_text("t", "l", "d")
    assert FakeApplication.created == 1


def test_cancelling_a_question_is_an_empty_answer(qt):
    assert plugin_ui.ask_text("t", "l", "en") == "pt"
    qt.text = ("pt", False)
    assert plugin_ui.ask_text("t", "l", "en") == ""


def test_the_chosen_pgn_and_a_cancelled_chooser(qt):
    assert plugin_ui.ask_for_pgn("Choose", "") == "games.pgn"
    qt.file = ""
    assert plugin_ui.ask_for_pgn("Choose", "") == ""


def test_yes_and_no(qt):
    assert plugin_ui.ask_yes_no("t", "q") is True
    qt.button = "no"
    assert plugin_ui.ask_yes_no("t", "q") is False


def test_enter_takes_the_default_answer(qt):
    qt.button = "enter"
    assert plugin_ui.ask_yes_no("t", "q") is True
    assert plugin_ui.ask_yes_no("t", "q", default=False) is False


def test_the_last_used_service_is_offered_first(qt, monkeypatch):
    monkeypatch.setattr(plugin_ui, "available_providers", lambda _config: PROVIDERS)
    qt.item = None  # Enter, without touching the list
    assert plugin_ui.choose_provider({"provider": "ollama"}, {"provider": "google"}) == PROVIDERS[1]
    assert plugin_ui.choose_provider({}, {"provider": "ollama"}) == PROVIDERS[1]
    assert plugin_ui.choose_provider({}, {}) == PROVIDERS[0]


def test_the_provider_is_the_chosen_one_and_cancel_is_none(qt, monkeypatch):
    monkeypatch.setattr(plugin_ui, "available_providers", lambda _config: PROVIDERS)
    assert plugin_ui.choose_provider({}, {}) == PROVIDERS[1]
    qt.item = ("Ollama", False)
    assert plugin_ui.choose_provider({}, {}) is None


def test_a_single_provider_is_not_a_question(qt, monkeypatch):
    monkeypatch.setattr(plugin_ui, "available_providers", lambda _config: PROVIDERS[:1])
    qt.item = ("", False)
    assert plugin_ui.choose_provider({"provider": "deepl"}, {}) == PROVIDERS[0]


def test_progress_reports_and_cancel_reaches_the_translator(qt):
    progress = plugin_ui.make_progress("Título", "bloco", "pt")
    dialog = FakeProgress.last
    progress(3, 10, "text")
    assert (dialog.value, dialog.maximum) == (3, 10)
    assert dialog.label == "Traduzindo bloco 3 de 10 para pt..."
    progress.wait(12.4, 20, "HTTP 429")
    assert "esperar" in dialog.label and "12 s" in dialog.label
    assert progress.cancelled() is False
    progress(0, 0, "")  # a (0, 0) range would show an endless busy bar
    assert dialog.maximum == 1

    dialog.cancel = True
    assert progress.cancelled() is True
    with pytest.raises(TranslationCancelled):
        progress(4, 10, "text")
    with pytest.raises(TranslationCancelled):
        progress.wait(1, 2, "rede")
    progress.close()
    assert dialog.closed


def test_without_qt_the_console_answers(console, monkeypatch):
    console.extend(["", "ru", "s", "n"])
    assert plugin_ui.ask_text("t", "l", "en") == "en"
    assert plugin_ui.ask_text("t", "l", "en") == "ru"
    assert plugin_ui.ask_yes_no("t", "q") is True
    assert plugin_ui.ask_yes_no("t", "q") is False
    assert plugin_ui.make_progress("t", "u", "pt") is None
    monkeypatch.setattr(plugin_ui, "available_providers", lambda _config: PROVIDERS)
    assert plugin_ui.choose_provider({"provider": "ollama"}, {}) == PROVIDERS[1]


def test_without_qt_the_pgn_path_is_typed(console):
    console.append(" C:/games.pgn ")
    assert plugin_ui.ask_for_pgn("Choose", "") == "C:/games.pgn"


def test_a_clean_run_leaves_no_crash_log(tmp_path):
    assert plugin_ui.run_logged("Demo", tmp_path, lambda: 0) == 0
    assert list(tmp_path.iterdir()) == []


def test_a_failed_run_is_reported_and_leaves_no_crash_log(tmp_path, capsys):
    assert plugin_ui.run_logged("Demo", tmp_path, lambda: 1 // 0) == 1
    assert "ZeroDivisionError" in capsys.readouterr().err
    assert list(tmp_path.iterdir()) == []
