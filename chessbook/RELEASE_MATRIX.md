# Matriz mínima de release

Uma release só é considerada pronta quando a matriz abaixo tem resultado
registrado no artefato de CI.

| Área | Comando/checagem | Critério |
|---|---|---|
| Contrato | `python chessbook/tools/check_phase8.py` | sem caminhos fora da fronteira |
| Python | `pytest --cov=sigil_chess --cov-fail-under=95` | cobertura ≥ 95% |
| Lint | `ruff check .` | zero erros |
| Manifesto nativo | `python chessbook/tools/check_native_manifest.py` | consistente |
| EPUB | `pytest chessbook/tests/test_phase3_acceptance.py chessbook/tests/test_phase4_editorial.py` | sem erros/warnings |
| Visão | `python chessbook/tools/vision_benchmark.py --positions 60` | metas do SPEC |
| Windows | `release_smoke.py --platform windows --root <staged>` | DLLs e Python presentes |
| Rebase | workflow `upstream-rebase.yml` | merge sem conflito |

O relatório deve incluir sistema operacional, versão Python, commit, hash do
artefato e a versão de `BRIDGE_SCHEMA`.

