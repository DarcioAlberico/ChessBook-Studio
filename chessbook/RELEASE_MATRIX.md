# Matriz mínima de release

Uma release só é considerada pronta quando a matriz abaixo tem resultado
registrado no artefato de CI.

| Área | Comando/checagem | Critério |
|---|---|---|
| Núcleo | em `chessbook/rust`: `cargo test --package sigil-chess --package sigil-chess-io` | zero falhas |
| Python | `pytest --cov=sigil_chess --cov-fail-under=95` | cobertura ≥ 95% |
| Lint | `ruff check .` | zero erros |
| EPUB | `pytest chessbook/tests/test_phase3_acceptance.py chessbook/tests/test_phase4_editorial.py` | sem erros/warnings |
| Visão | `python chessbook/tools/vision_benchmark.py --positions 60` | metas do SPEC |
| Programa | em `chessbook/studio`: `cargo test`, `cargo clippy --all-targets -- -D warnings` e `STUDIO_REAL_WINDOW=1 cargo test --test page` | zero falhas e avisos |
| Pacotes | workflow `chessbook-studio.yml` | os quatro instalam, abrem um livro e passam em `check.py` |

O relatório deve incluir sistema operacional, versão Python, commit, hash do
artefato e a versão de `BRIDGE_SCHEMA`.

