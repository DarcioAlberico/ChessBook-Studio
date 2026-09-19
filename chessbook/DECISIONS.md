# Registro de decisões incompatíveis

Decisões desta lista alteram um contrato público. Não devem ser feitas apenas
como refatoração local: primeiro acrescente uma entrada, um teste de migração
e uma nota no changelog.

## D-001 — Ponte JSON versionada

- **Status:** aceita
- **Versão:** `BRIDGE_SCHEMA = 1`
- **Decisão:** toda resposta contém `ok` e `schema`; falhas não lançam exceção
  através do Python embutido.
- **Compatibilidade:** novas chaves são aditivas; mudança ou remoção de chave
  exige incremento do schema.

## D-002 — XHTML de diagramas

- **Status:** aceita
- **Decisão:** SVG é o fallback autoritativo; o modo de fonte não pode ocultar
  o SVG quando a fonte não foi realmente embutida.
- **Compatibilidade:** classes e atributos `data-*` documentados em
  `MARKUP.md` são estáveis dentro da série major.

## D-003 — Formato de projeto e EPUB

- **Status:** aceita
- **Decisão:** a exportação continua produzindo EPUB 3 válido e não altera
  silenciosamente o significado de FEN, SAN, capítulos ou índices.
- **Compatibilidade:** uma alteração de formato requer versão de migração,
  fixture anterior e caminho de rollback descrito em `ROLLBACK.md`.

## Como registrar uma nova quebra

1. Descreva o motivo e a alternativa rejeitada.
2. Diga qual consumidor antigo deixa de funcionar.
3. Adicione uma fixture antes/depois e teste de migração.
4. Atualize `CONTRACTS.md`, `CHANGELOG.md` e a matriz de release.

