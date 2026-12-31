# Contratos de manutenção

Este documento é a referência curta para alterações que atravessam mais de uma
camada. O contrato completo da ponte está em
[`contracts/bridge.schema.json`](contracts/bridge.schema.json).

## Programa ⇄ núcleo, Python ⇄ núcleo

- O programa (`chessbook/studio`) usa o núcleo como biblioteca Rust: por
  `sigil_chess::bridge::answer`, com valores JSON, ou pelas funções públicas. Os
  plugins chamam `sigil_chess.bridge`, em Python, que repassa o texto a
  `sigil_chess._native`. As duas entradas levam às mesmas funções.
- Em Python, a entrada e a saída são strings JSON UTF-8. As posições do cursor
  são contadas em UTF-16.
- Toda resposta possui `ok` e `schema`. Falhas possuem ainda `error` e podem
  possuir `detail`.
- As respostas são montadas em Rust, no `bridge.rs` de cada área.
  `diagnostics()` é a única função em Python: ela diz o que os plugins conseguem
  carregar, e *Xadrez > Diagnóstico* mostra a resposta.
- `BRIDGE_SCHEMA` em `src/Resource_Files/python3lib/sigil_chess/__init__.py`
  e `SCHEMA` em `chessbook/rust/core/src/bridge.rs` devem ser incrementados
  juntos quando a forma de um payload existente mudar.
- Uma função nova precisa de teste de sucesso e de falha em Rust. Se os
  plugins a usam, entra em `bridge.__all__`.
- Erros de domínio são dados estruturados; um `panic` não pode escapar para a
  janela.

## Plugins

- Cada plugin tem `plugin.xml`, um `plugin.py` e utilitários locais.
- Plugins comunicam-se com o núcleo pelos endpoints da ponte ou pelos formatos
  documentados em `MARKUP.md`.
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

