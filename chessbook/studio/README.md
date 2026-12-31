# ChessBook Studio em Rust

O programa: um editor de EPUB com xadrez. O que ele faz diferente do Sigil está em
[ROADMAP.md](ROADMAP.md).

- `book/`: o livro aberto, sem interface: arquivos, documento OPF, ler e salvar.
- `app/`: a janela, com [egui](https://github.com/emilk/egui). A página do
  capítulo é desenhada pelo navegador do sistema: WebView2 no Windows, WebKit no
  Mac e WebKitGTK no Linux.
- `installer/`: o que junta o programa, o Python e o lançador das extensões numa
  pasta e faz o pacote de cada sistema.

É um workspace separado de `../rust` porque precisa de um Rust mais novo (1.95) e
de bibliotecas de janela que o módulo dos plugins não usa.

```bash
cd chessbook/studio
cargo run --release -- livro.epub
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

No Linux é preciso ter `libwebkit2gtk-4.1-dev` (ou o nome que a distribuição dá a ele).

A página do capítulo tem um teste que abre uma janela de verdade, e por isso só roda
quando é pedido: `STUDIO_REAL_WINDOW=1 cargo test --test page`. No Windows, rode-o
por `chessbook/tools/hidden_run.py`, que o mantém fora da tela.

## Instalador para Windows

Precisa do Python 3.14 de 64 bits de python.org, que é o que vai dentro do
instalador, do Rust com as ferramentas de C++ do Visual Studio, que ele usa para
juntar o que compila, e do [Inno Setup 6](https://jrsoftware.org/isdl.php).

```bash
python -m pip install -r chessbook/studio/installer/requirements.txt
python chessbook/studio/installer/package.py
```

O resultado fica em `chessbook/studio/dist`: a pasta `ChessBook Studio`, que roda
de qualquer lugar, e o instalador com ela dentro. Antes de fazer o instalador, o
Python da pasta confere tudo de que as extensões precisam (`installer/check.py`).
O GitHub faz o mesmo a cada mudança, instala, confere, desinstala e guarda o
instalador por 14 dias.

## Pacotes para Linux e Mac

O Python que vai junto é o que o [uv](https://docs.astral.sh/uv/) instala, porque ele
roda de qualquer pasta:

```bash
uv python install 3.14
python=$(uv python find --managed-python 3.14)
uv pip install --python "$python" --break-system-packages \
  -r chessbook/studio/installer/requirements.txt
"$python" chessbook/studio/installer/package.py
```

No Linux saem um `.deb` e um `.tar.xz`; no Mac, um `.dmg` para o processador em que ele
foi feito. O GitHub faz os quatro a cada mudança, instala, abre um livro, confere e
guarda por 14 dias (`installer/try_linux.sh` e `installer/try_mac.sh`).
