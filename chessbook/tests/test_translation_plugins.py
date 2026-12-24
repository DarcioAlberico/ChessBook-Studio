"""The two translation plugins, run the way Sigil runs them, without a network."""

import importlib.util
from pathlib import Path

import pytest

from sigil_chess.core.pgn import read_pgn_file

PLUGINS = Path(__file__).resolve().parents[1] / "plugins"


class FakeTranslator:
    batch_chars = 0
    cooldown_used = 0.0

    class pacer:
        rate_limited = 0

    def __call__(self, text):
        return text.replace("good move", "bom lance").replace("Hello", "Olá")


@pytest.fixture
def load(monkeypatch, tmp_path):
    """Load a plugin whose dialogs answer from a dict and whose data folder is temporary."""

    def loader(name, **answers):
        spec = importlib.util.spec_from_file_location(name, PLUGINS / name / "plugin.py")
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        data = tmp_path / "data"
        data.mkdir(exist_ok=True)
        texts = {"Idioma de origem": "en", "Idioma de destino": "pt"}
        replacements = {
            "data_dir": lambda: data,
            "ask_text": lambda title, _label, _default: texts[title],
            "ask_yes_no": lambda title, _question, **_: answers.get(title, True),
            "choose_provider": lambda _prefs, _config: ("google", "Google", ""),
            "load_provider_config": lambda _log: {},
            "load_glossary": lambda _log: [],
            "make_progress": lambda *_args: None,
            "make_translator": lambda *_args, **_kwargs: FakeTranslator(),
        }
        for attribute, value in replacements.items():
            monkeypatch.setattr(module, attribute, value)
        return module

    return loader


# -- TranslatePGN -------------------------------------------------------------


class PgnBook:
    def getPrefs(self):
        return {}

    def savePrefs(self, prefs):
        self.prefs = prefs


def _translate_pgn(load, monkeypatch, tmp_path, movetext, **answers):
    source, output = tmp_path / "in.pgn", tmp_path / "out.pgn"
    source.write_text(f'[White "A"]\n[Black "B"]\n[Result "*"]\n\n{movetext} *\n', encoding="utf-8")
    plugin = load("TranslatePGN", **answers)
    monkeypatch.setattr(plugin, "ask_for_pgn", lambda _title, _dir: str(source))
    monkeypatch.setattr(plugin, "_choose_output", lambda _source, _target: str(output))
    return plugin.run(PgnBook()), output


def test_a_pgn_is_translated(load, monkeypatch, tmp_path):
    code, output = _translate_pgn(load, monkeypatch, tmp_path, "1. e4 {good move} e5")
    assert code == 0
    assert read_pgn_file(str(output)).games[0].moves[0].comment_after == "bom lance"


@pytest.mark.parametrize(
    ("movetext", "lost"),
    [("1. e4 e5 2. Ke3 {lost text} Nc6", "Ke3"), ("1. e4 e5 2. Zz9 Nf3", "Zz9")],
)
def test_a_pgn_that_would_lose_moves_is_not_written_unless_the_user_insists(
    load, monkeypatch, tmp_path, capsys, movetext, lost
):
    code, output = _translate_pgn(
        load, monkeypatch, tmp_path, movetext, **{"PGN com erros": False}
    )
    assert code == 0 and not output.exists()
    assert lost in capsys.readouterr().out

    code, output = _translate_pgn(load, monkeypatch, tmp_path, movetext, **{"PGN com erros": True})
    assert code == 0 and output.exists()


def test_an_unexpected_error_is_a_failed_run_with_a_traceback(load, monkeypatch, capsys):
    plugin = load("TranslatePGN")
    monkeypatch.setattr(plugin, "ask_for_pgn", lambda _title, _dir: 1 / 0)
    assert plugin.run(PgnBook()) == 1
    captured = capsys.readouterr()
    assert "ZeroDivisionError" in captured.err and "TranslatePGN falhou" in captured.out


# -- TranslateBook -------------------------------------------------------------


class EpubBook(PgnBook):
    def __init__(self, selected):
        page = '<html lang="en"><body><p>Hello</p></body></html>'
        self.files = {"a": page, "b": page}
        self.selected = selected
        self.metadata = "<metadata><dc:language>en</dc:language></metadata>"

    def text_iter(self):
        return [(ident, f"Text/{ident}.xhtml") for ident in self.files]

    def selected_iter(self):
        return [("manifest", ident) for ident in self.selected]

    def id_to_href(self, ident, _default):
        return f"Text/{ident}.xhtml"

    def readfile(self, ident):
        return self.files[ident]

    def writefile(self, ident, text):
        self.files[ident] = text

    def getmetadataxml(self):
        return self.metadata

    def setmetadataxml(self, text):
        self.metadata = text

    def get_epub_filepath(self):
        return "book.epub"


def test_a_whole_book_changes_language(load):
    book = EpubBook(selected=[])
    assert load("TranslateBook").run(book) == 0
    assert all("<p>Olá</p>" in text for text in book.files.values())
    assert "<dc:language>pt<" in book.metadata


def test_translating_one_chapter_does_not_relabel_the_book(load):
    book = EpubBook(selected=["a"])
    assert load("TranslateBook").run(book) == 0
    assert "Olá" in book.files["a"] and 'lang="pt"' in book.files["a"]
    assert "Hello" in book.files["b"]
    assert "<dc:language>en<" in book.metadata
