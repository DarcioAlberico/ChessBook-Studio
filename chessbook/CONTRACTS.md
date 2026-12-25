# Contratos de manutenção

Este documento é a referência curta para alterações que atravessam mais de uma
camada. O contrato completo da ponte está em
[`contracts/bridge.schema.json`](contracts/bridge.schema.json).

## C++ ⇄ Rust, Python ⇄ Rust

- O C++ chama o núcleo por `ChessRoutines`, que usa a biblioteca C de
  `chessbook/rust/capi`. Os plugins chamam `sigil_chess.bridge`, que repassa o
  texto a `sigil_chess._native`. As duas entradas levam às mesmas funções.
- A entrada e a saída são strings JSON UTF-8. As exceções são `GameAt`,
  `HighlightPgn`, `FenAt` e `FindFen`, que leem o texto do editor em UTF-16, sem
  cópia: as três primeiras rodam a cada tecla.
- Toda resposta possui `ok` e `schema`. Falhas possuem ainda `error` e podem
  possuir `detail`.
- As respostas são montadas em Rust, no `bridge.rs` de cada área.
  `diagnostics()` é a única função em Python, e a única que o C++ chama pelo
  interpretador: ela diz o que os plugins conseguem carregar.
- Mudou uma função de `capi/src/lib.rs`? Mude `capi/include/sigil_chess.h`
  junto; nada confere um contra o outro na compilação.
- `BRIDGE_SCHEMA` em `src/Resource_Files/python3lib/sigil_chess/__init__.py`
  e `SCHEMA` em `chessbook/rust/core/src/bridge.rs` devem ser incrementados
  juntos quando a forma de um payload existente mudar.
- Uma função nova precisa de teste de sucesso e de falha em Rust. Se a interface
  a usa, é declarada em `ChessRoutines.h`; se os plugins a usam, entra em
  `bridge.__all__`.
- Erros de domínio são dados estruturados; um `panic` não pode escapar para a
  camada Qt.

## Plugins

- Cada plugin tem `plugin.xml`, um `plugin.py` e utilitários locais.
- Plugins comunicam-se com o núcleo pelos endpoints da ponte ou pelos formatos
  documentados em `MARKUP.md`; não importam módulos C++.
- Um plugin só pergunta ao usuário e lê e grava pelo `bk`. O que ele faz com o
  texto de um capítulo fica em `layout/chapters.py`, e as regras sobre os
  arquivos do livro em `layout/package.py`; os dois repassam ao Rust.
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
| Ponte | `BRIDGE_SCHEMA`, `SCHEMA` | incrementar ao mudar payload existente |
| Núcleo | `sigil_chess.__version__` | registrar no changelog |
| Marcação | classes/atributos de `MARKUP.md` | decisão explícita + migração |
| EPUB | versão e perfil de exportação | manter leitor anterior ou documentar quebra |

