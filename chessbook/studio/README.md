# ChessBook Studio em Rust

O editor de EPUB que vai substituir a interface em C++. O que ele já faz e o que
falta está em [ROADMAP.md](ROADMAP.md).

- `book/`: o livro aberto, sem interface: arquivos, documento OPF, ler e salvar.
- `app/`: a janela, com [egui](https://github.com/emilk/egui). A página do
  capítulo é desenhada pelo navegador do sistema (WebView2 no Windows).

- `installer/`: o que junta o programa, o Python e o lançador das extensões numa
  pasta e faz o instalador para Windows.

É um workspace separado de `../rust` porque precisa de um Rust mais novo (1.95) e
de bibliotecas de janela que o módulo dos plugins não usa.

```bash
cd chessbook/studio
cargo run --release -- livro.epub
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```

## Instalador para Windows

Precisa do Python 3.14 de 64 bits de python.org, que é o que vai dentro do
instalador, do compilador de C++ do Visual Studio e do
[Inno Setup 6](https://jrsoftware.org/isdl.php).

```bash
python -m pip install -r chessbook/studio/installer/requirements.txt
python chessbook/studio/installer/package.py
```

O resultado fica em `chessbook/studio/dist`: a pasta `ChessBook Studio`, que roda
de qualquer lugar, e o instalador com ela dentro. Antes de fazer o instalador, o
Python da pasta confere tudo de que as extensões precisam (`installer/check.py`).
O GitHub faz o mesmo a cada mudança, instala, confere, desinstala e guarda o
instalador por 14 dias.
