# ChessBook Studio — Build and development

Two things build separately, on purpose.

The **program**, `chessbook/studio/`, is the editor, in Rust. Its
[README](studio/README.md) (in Portuguese) says how to run it and how to make the
installers.

The **chess core** is a Rust library, `chessbook/rust/`, with no window in it. The
program links it. The Python package `sigil_chess` is a thin layer over it: the
plugins and scripts call that, and it calls the compiled `sigil_chess/_native`.
This is where nearly all the chess work happens — see chessbook/SPEC.md §2.1 for why.

---

## Chess core

### Setup

```bash
py -3.14 -m venv chessbook/.venv          # Windows
python3.14 -m venv chessbook/.venv        # Linux / macOS

chessbook/.venv/Scripts/python -m pip install -e ".[dev]"    # Windows
chessbook/.venv/bin/python -m pip install -e ".[dev]"        # Linux / macOS
```

Then compile the core, here and again after every change in `chessbook/rust/`.
It needs [Rust](https://rustup.rs) and a C compiler, which on Windows is the MSVC
build tools:

```bash
chessbook/.venv/Scripts/python chessbook/tools/build_core.py
```

The module goes to `src/Resource_Files/python3lib/sigil_chess/` and is not
committed. One build serves every Python from 3.11 on. Library versions are
locked in `chessbook/rust/Cargo.lock`.

Python 3.14 is the one the installers carry. 3.11 is the floor and is also covered
in CI.

### Test and lint

```bash
chessbook/.venv/Scripts/python -m pytest
chessbook/.venv/Scripts/python -m pytest --cov=sigil_chess --cov-report=term-missing
chessbook/.venv/Scripts/python -m ruff check .

cd chessbook/rust
cargo test --package sigil-chess --package sigil-chess-io
cargo clippy --workspace --all-targets
cargo fmt --check
```

`pyproject.toml` puts `src/Resource_Files/python3lib` on the path, so
`import sigil_chess` works from the repository root without installing anything
into the tree.

Ruff is scoped to code this project owns. Everything else under `src/`
came from Sigil and is excluded.

### Validating the books

The test suite proves each document is well-formed and that nothing dangles.
That is not the same as being a valid EPUB — the OPF, the NAV, the spine and the
packaging rules are outside what an XML parser sees, and a book can be perfectly
well-formed and refuse to open. epubcheck is the arbiter:

```bash
mkdir -p ~/tools && cd ~/tools
curl -sSLO https://github.com/w3c/epubcheck/releases/download/v4.2.6/epubcheck-4.2.6.zip
unzip -q epubcheck-4.2.6.zip

export EPUBCHECK_JAR=~/tools/epubcheck-4.2.6/epubcheck.jar
python chessbook/tools/validate_matrix.py
```

That builds 30 combinations — every template, every diagram mode, localized
notation, each index on its own, chapter grouping and clean export — and checks each. It fails on a
**warning** as well as an error, because the Phase 3 criterion is zero of both.

**Use 4.2.6 unless you have Java 11.** It is the last release that runs on
Java 8; 5.x needs 11. Check with `java -version` before downloading.

Without `EPUBCHECK_JAR` the tool still writes the books and says it did not
validate them, which is enough to check one by hand.

### Exercising the bridge by hand

The Python side of the bridge answers the same calls the program makes, which is
the fastest way to check one:

```bash
PYTHONPATH=src/Resource_Files/python3lib chessbook/.venv/Scripts/python -m sigil_chess.bridge
```

It prints the diagnostics payload: core version, interpreter version, and which
chess dependencies actually loaded.

### Verified environment

Confirmed working on 2026-07-31, Windows 11:

| Component | Version |
|---|---|
| Python | 3.14.5 |
| python-chess | 1.11.2 |
| NumPy | 2.5.1 |
| fontTools | 4.63.0 |
| Pillow | 12.3.0 |

The installers carry the versions in
[requirements.txt](studio/installer/requirements.txt), without NumPy and fontTools,
which only the tests and tools use.

---

## The program

```bash
cd chessbook/studio
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

On Windows, a test that opens windows should run on a hidden desktop, with
`chessbook/tools/hidden_run.py`.

### The launcher of the plugins

The plugins of Sigil run in Python, through Sigil's own launcher:
`src/Resource_Files/plugin_launchers` and `src/Resource_Files/python3lib`. It loads
two libraries by the names of the ones in C that Sigil has, `sigilgumbo` and `hunspell`.
They are in `chessbook/studio/launcher`, in Rust, and export the functions that the
launcher calls. `chessbook/studio/installer/package.py` builds them with the program. The
tree that the first one makes has to stay the same as the one of the library in C: the
last commit with that library is `83e22d76b`, in `internal/gumbo`. A program run from
the source finds the launcher in the package that was made from it, in
`chessbook/studio/dist`, or in an installed Sigil.

### Translations

A text of the program is written in English and looked up as it is written:

* in Portuguese, in `MORE_PORTUGUESE` of `chessbook/studio/app/src/lang.rs`, then in
  `src/Resource_Files/ts/chessbook_pt_BR.ts` and `sigil_pt_BR.ts`;
* in the other languages, in `chessbook/studio/app/src/more_words.txt`, then in the
  `sigil_*.ts` of that language.

The `.ts` files are the ones Sigil and the program before this one had. They are read
when the program is compiled, and no tool writes them any more: a new text goes to
`lang.rs`. A text without a translation shows in English.
