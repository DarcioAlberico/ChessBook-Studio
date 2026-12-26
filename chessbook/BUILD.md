# ChessBook Studio — Build and development

Three things build separately, on purpose.

The **chess core** is a Rust library, `chessbook/rust/`, with no Qt dependency.
You can develop and test all of it without a C++ build. This is where nearly all
the domain work happens — see chessbook/SPEC.md §2.1 for why. The Python package
`sigil_chess` is a thin layer over it: the plugins and scripts call that, and
it calls the compiled `sigil_chess/_native`. The program's own windows do not go
through Python: the executable links the same core as a C library, `rust/capi`.

The **new interface**, `chessbook/studio/`, is a separate Rust program that will
replace the C++ one; its [README](studio/README.md) says how to build it.

The **application** is the Sigil C++/Qt6 build, which needs the full toolchain.
You only need it when touching `src/` C++ code.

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

Python 3.14 matches the interpreter Sigil embeds. 3.11 is the floor and is also
covered in CI, so the core stays runnable on older embedded builds.

### Test and lint

```bash
chessbook/.venv/Scripts/python -m pytest
chessbook/.venv/Scripts/python -m pytest --cov=sigil_chess --cov-report=term-missing
chessbook/.venv/Scripts/python -m ruff check .

cd chessbook/rust
cargo test --package sigil-chess --package sigil-chess-io --package sigil-chess-capi
cargo clippy --workspace --all-targets
cargo fmt --check
```

`pyproject.toml` puts `src/Resource_Files/python3lib` on the path, so
`import sigil_chess` works from the repository root without installing anything
into the tree.

Ruff is scoped to code this project owns. Everything else under `src/`,
`3rdparty/`, `internal/` and `.github/` is upstream Sigil and is excluded — do
not lint or reformat it, or rebases stop being cheap.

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

The Python side of the bridge answers the same calls as the C library, which is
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

Note that Sigil pins Pillow 11.1.0 in
[winreqs.txt](../src/Resource_Files/python_pkg/winreqs.txt). The development
venv floats ahead; nothing in the core depends on the difference yet, but the
raster backend (Phase 2) must be tested against the pinned version.

---

## Application

Follow the upstream Sigil documentation, which is unchanged:

* Windows — [docs/Building_Sigil_on_Windows_with_Qt6.md](../docs/Building_Sigil_on_Windows_with_Qt6.md)
* Linux — [docs/Building_on_Linux.md](../docs/Building_on_Linux.md)
* macOS — [docs/Building_Sigil_On_MacOSX_With_Qt6.txt](../docs/Building_Sigil_On_MacOSX_With_Qt6.txt)

### Configuração nativa reproduzível

Para o primeiro build local, use uma pasta fora da árvore de fontes. No
Windows, com CMake, MSVC e Qt6 disponíveis:

```powershell
pwsh -File chessbook/tools/native_build.ps1 `
  -BuildDirectory build-native `
  -Generator 'Visual Studio 18 2026' `
  -Architecture x64 `
  -Build `
  -Deploy
```

O script detecta automaticamente o CMake instalado pelo Visual Studio e uma
instalação Qt6 em `C:\Qt`. Para outros caminhos, use `-CMakePath` e `-Qt6Dir`,
ou defina `Qt6_DIR`/`CMAKE_PREFIX_PATH`. O script configura o projeto com
`PKG_SYSTEM_PYTHON=1`, que é o modo usado para validar a integração com o
Python empacotado. Ninja continua disponível com `-Generator Ninja` quando o
ambiente já tiver um compilador configurado no `PATH`.

`-Deploy` copia as DLLs Qt detectadas pelo `windeployqt`, o processo
`QtWebEngineProcess`, recursos Chromium, `python314.dll` e as pastas `Lib`/`DLLs`
do Python para `build-native/bin`. Essas últimas são necessárias porque o
interpretador embutido usa configuração isolada e não enxerga a instalação
externa do Python.

> **PySide6 ≥ 6.11.2 no Python de origem.** Com Python 3.14, o PySide6 6.11.0
> derruba o processo de qualquer plugin que deixe um diálogo aberto por alguns
> segundos (*access violation* em `PyObject_Malloc`). O `-Deploy` copia o
> `site-packages` do Python do sistema e avisa se encontrar uma versão anterior;
> corrija com `python -m pip install --upgrade "PySide6>=6.11.2"` e repita.
Sem essa etapa, `Sigil.exe` compila mas não é executável diretamente a partir da
pasta de build.

Critérios do smoke test nativo:

1. CMake encontra Qt6, Python3 e todas as bibliotecas internas.
2. O alvo `Sigil` compila sem erros de MOC/UIC ou link.
3. O executável inicia e carrega `sigil_chess.bridge`.
4. Um PGN abre, uma posição FEN é validada e um diagrama SVG é renderizado.
5. O processo termina sem traceback Python ou recurso ausente.

O diretório de build não deve ser commitado. Para ambientes CI, mantenha o
build em um diretório temporário e publique apenas logs e o artefato final.

Antes de um build nativo, a integração dos arquivos novos pode ser verificada
sem Qt ou compilador:

```bash
python chessbook/tools/check_native_manifest.py
```

### How the chess core gets packaged

It rides along automatically. The build copies
`src/Resource_Files/python3lib/` wholesale — see
[src/qt6sigil.cmake:469](../src/qt6sigil.cmake#L469) for the desktop copy and
[:671](../src/qt6sigil.cmake#L671) for the install rule — so `sigil_chess/`
needs no CMake entry of its own. Only C++ files do.

The compiled core has to be in that directory before it is copied, so the
`chesscore` target runs `chessbook/tools/build_core.py` before the executable is
linked. The same step makes the C library the executable links. This needs
`cargo` on the `PATH`. If you compiled the core yourself, with
`build_core.py --with-library`, configure with `-DCHESSBOOK_BUILD_CORE=OFF` and
`-DCHESSBOOK_CORE_LIBRARY=<path>`; the path is `sigil_chess_capi.lib`, or
`libsigil_chess_capi.a`, in cargo's target directory.

### Runtime dependencies

`chess`, `numpy` and `fonttools` were added to
[winreqs.txt](../src/Resource_Files/python_pkg/winreqs.txt). The macOS and Linux
packaging paths need the same addition before a release build; `numpy` on the
relocatable macOS framework is the known-awkward one (native extensions plus
signing) and is called out as a Phase 0 risk in the roadmap.

---

## Working against upstream

```bash
git fetch upstream
git log --oneline upstream-tracking..upstream/master
```

`upstream-tracking` holds the pristine snapshot; `main` holds our work. Rebase
monthly. The C++ files we modify are listed in chessbook/ROADMAP.md under
"Arquivos existentes que serão modificados" — keeping that list short is the
whole strategy.

## Traduções

O ChessBook mantém um catálogo **próprio**, separado dos dezoito `sigil_*.ts` do
upstream. Mesclar as strings de xadrez no `base.ts` reescreveria todos eles a
cada extração, que é exatamente o conflito que a estratégia de rebase evita. Um
segundo `QTranslator` em [main.cpp](../src/main.cpp) custa doze linhas; o Qt
consulta os catálogos instalados em ordem, então uma string encontrada aqui e
uma encontrada no catálogo do Sigil se comportam igual.

Extrair as strings depois de mexer na interface de xadrez:

```bash
cd src/Resource_Files/ts
lupdate -locations none \
    ../../Chess \
    ../../EmbedPython/ChessRoutines.cpp ../../EmbedPython/ChessRoutines.h \
    ../../Tabs/PgnTab.cpp ../../Tabs/PgnTab.h \
    ../../Importers/ImportPGN.cpp ../../Importers/ImportPGN.h \
    ../../Misc/PgnHighlighter.cpp ../../ResourceObjects/PgnResource.cpp \
    ../../Dialogs/ReportsWidgets/ChessReportWidget.cpp \
    -ts chessbook_base.ts chessbook_pt_BR.ts
```

`-locations none` é deliberado: sem números de linha, o arquivo só muda quando
uma string muda, e não a cada edição em volta dela.

`chessbook_base.ts` é o catálogo de origem, sem traduções — é dele que um
tradutor parte. Cada `chessbook_<lang>.ts` é editado no **Qt Linguist**. O
CMake compila todos os `chessbook_*.ts` menos o `base` e os copia junto com os
do Sigil; uma linguagem sem catálogo simplesmente não carrega nenhum e as
strings aparecem em inglês, uma a uma.

> **No build de desenvolvimento no Windows** os `.qm` ficam em
> `build/src/` e **não** são copiados para junto do executável — isso só
> acontece ao montar o pacote. Para testar a tradução rodando, copie-os à mão
> para `build/bin/translations/`.
