# Contratos de manutenção

Este documento é a referência curta para alterações que atravessam mais de uma
camada. O contrato completo da ponte está em
[`contracts/bridge.schema.json`](contracts/bridge.schema.json).

## C++ ⇄ Python

- O C++ chama somente `sigil_chess.bridge` por `ChessRoutines`.
- A entrada e a saída são strings JSON UTF-8; nenhum objeto Python atravessa a
  fronteira.
- Toda resposta possui `ok` e `schema`. Falhas possuem ainda `error` e podem
  possuir `detail`.
- `BRIDGE_SCHEMA` em `src/Resource_Files/python3lib/sigil_chess/__init__.py`
  deve ser incrementado quando a forma de um payload existente mudar.
- Uma função nova deve entrar em `bridge.__all__`, ter teste de sucesso e
  falha, e ser declarada no cabeçalho `ChessRoutines.h` antes de ser usada pela
  interface.
- Erros de domínio são dados estruturados; exceções não podem escapar para a
  camada Qt.

## Plugins

- Cada plugin tem `plugin.xml`, um `plugin.py` e utilitários locais.
- Plugins comunicam-se com o núcleo pelos endpoints da ponte ou pelos formatos
  documentados em `MARKUP.md`; não importam módulos C++.
- Um plugin incompatível deve falhar com relatório legível e não deixar um EPUB
  parcialmente salvo.

## Templates e EPUB

- Templates recebem o modelo de livro serializado e devolvem XHTML/CSS
  autocontido conforme `MARKUP.md`.
- Recursos referenciados precisam estar no manifest e no spine/NAV quando
  aplicável.
- Alterações em `data-*`, classes CSS ou IDs são incompatíveis até serem
  registradas em `DECISIONS.md` e cobertas por um novo caso de aceitação.

## Compatibilidade

| Camada | Identificador | Regra de mudança |
|---|---|---|
| Ponte | `BRIDGE_SCHEMA` | incrementar ao mudar payload existente |
| Núcleo | `sigil_chess.__version__` | registrar no changelog |
| Marcação | classes/atributos de `MARKUP.md` | decisão explícita + migração |
| EPUB | versão e perfil de exportação | manter leitor anterior ou documentar quebra |

