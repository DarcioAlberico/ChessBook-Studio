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

## D-004 — Caissa: `cb-move-context` passa a `cb-diagram-context`

- **Status:** aceita (2026-09-30). Registro que o §10 do contrato de marcação
  do Caissa (`Suite_de_Edicao_de_Xadrez/docs/MARKUP_CAISSA.md`, v2) exige ao
  renomear uma classe; aquele contrato absorve este `MARKUP.md` inteiro e o
  estende.
- **Decisão:** a extensão do Caissa para o lugar do diagrama na partida (o
  `move_context` do IR, «após 24…Txf2», um `span` dentro da
  `figcaption.cb-diagram-caption`) passa de `cb-move-context` a
  `cb-diagram-context`, na família das classes `cb-diagram-*` deste contrato.
- **Motivo:** a expressão `_MOVE_OPEN_RE` de `sigil_chess/validate.py`
  (`\bcb-move\b` num `span`) casava com `cb-move-context` — o hífen é
  fronteira de palavra —, e o validador leria o contexto como um lance sem
  `data-fen`, que ele pula em silêncio como anterior ao contrato. Alternativa
  rejeitada: manter o nome e fazer o validador casar a classe inteira, o que
  mudaria o CB para acomodar uma extensão que não é dele.
- **Quem deixa de funcionar:** ninguém. Nenhum livro nem projeto foi escrito
  com a classe antiga (o escritor legível do Caissa nasceu no passo H5 do
  Editor HTML/CSS, e o exportador só o liga no H24), e o CB nunca a leu nem a
  escreveu. A migração é vazia.
- **Compatibilidade:** o contrato do CB não muda — `MARKUP.md`,
  `CONTRACTS.md` e o `validate.py` ficam como estão; não é uma quebra deste
  contrato, e por isso os passos 3 e 4 de «Como registrar uma nova quebra» se
  cumprem do lado do Caissa. A regra nova do contrato Caissa v2 (§10): nenhum
  nome novo casa com as expressões com que o `validate.py` acha as marcações
  dele — `\bcb-move\b` num `span`, `\bcb-line\b` num `p`, `\bcb-game\b` numa
  `section`, `\bcb-diagram\b` numa `figure` —, e os portões do Caissa contam o
  que o validador confunde sem acusar (tem de ser 0).
- **Evidência (no repositório do Caissa):** a fixture de antes,
  `tests/fixtures/editor/contrato_negativas/negativa_classe_confundida.xhtml`
  (a classe antiga: o `validate.py` dá 0 erro, e o portão do H3 reprova pela
  conta do que o CB confunde — a sabotagem `confundida`); a de depois,
  `tests/fixtures/editor/contrato/diagrama.xhtml` (a classe nova: 0 erro e 0
  confundido); e a mutação M-H5-2 do roadmap do Editor HTML/CSS.

## Como registrar uma nova quebra

1. Descreva o motivo e a alternativa rejeitada.
2. Diga qual consumidor antigo deixa de funcionar.
3. Adicione uma fixture antes/depois e teste de migração.
4. Atualize `CONTRACTS.md`, `CHANGELOG.md` e a matriz de release.

