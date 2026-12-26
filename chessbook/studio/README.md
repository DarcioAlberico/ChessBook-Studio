# ChessBook Studio em Rust

O editor de EPUB que vai substituir a interface em C++. O que ele já faz e o que
falta está em [ROADMAP.md](ROADMAP.md).

- `book/`: o livro aberto, sem interface: arquivos, documento OPF, ler e salvar.
- `app/`: a janela, com [egui](https://github.com/emilk/egui). A página do
  capítulo é desenhada pelo navegador do sistema (WebView2 no Windows).

É um workspace separado de `../rust` porque precisa de um Rust mais novo (1.95) e
de bibliotecas de janela que o módulo dos plugins não usa.

```bash
cd chessbook/studio
cargo run --release -- livro.epub
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt --check
```
