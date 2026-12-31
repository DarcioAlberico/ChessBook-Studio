# ChessBook Studio — Roadmap de Implementação

> **Histórico.** Este documento acompanhou o programa em C++, que saiu do projeto na
> parte 10.6 da [interface em Rust](studio/ROADMAP.md). Os caminhos em `src/` que ele
> cita são os do último commit com aquele código,
> [`f52b3a29b`](https://github.com/DarcioAlberico/ChessBook-Studio/tree/f52b3a29b).

> Companion de [SPEC.md](SPEC.md) · Versão 1.0 — 2026-07-31
> Estimativas para **1 desenvolvedor em tempo integral**. Multiplique por
> ~0,6 para 2 devs (a paralelização é limitada pelas dependências entre fases).

---

## Visão geral

| Fase | Nome | Duração | Acumulado | Entregável utilizável |
|---|---|---|---|---|
| **0** ✅ | Fundação e fork | 2–3 sem | 3 sem | Build reproduzível com Python de xadrez |
| **1** ✅ | Núcleo PGN/FEN + SVG | 3–4 sem | 7 sem | **Plugin: inserir diagrama** (sem recompilar) |
| **2** ✅ | Tipografia e fontes | 2–3 sem | 10 sem | Notação figurina, diagramas por fonte |
| **3** ✅ | Motor de layout editorial | 4–5 sem | 15 sem | **PGN → EPUB completo** |
| **4** ✅ | UI nativa | 4–5 sem | 20 sem | Produto com cara de editor de xadrez |
| **5** ✅ | Visão imagem → FEN | 4–6 sem | 26 sem | Digitalização de diagramas |
| **6** ✅ | Engine (Stockfish) | 3 sem | 29 sem | Análise e validação assistida |
| **7** | Polimento, QA, distribuição | 3–4 sem | 33 sem | **1.0** |

**Total: ~7,5 meses.** Primeira coisa demonstrável ao fim da Fase 1
(semana 7). Primeiro livro real produzível ao fim da Fase 3 (semana 15).

```
Fase 0 ██
Fase 1   ███
Fase 2      ██        ← pode sobrepor parcialmente com Fase 3
Fase 3        ████
Fase 4            ████
Fase 5                ████      ← independente da 4; pode paralelizar com 2 devs
Fase 6                    ███
Fase 7                       ███
```

---

## Fase 0 — Fundação e fork · 2–3 semanas

**Objetivo:** ter um build que compila, roda e já carrega o núcleo Python
de xadrez — sem nenhuma funcionalidade ainda.

### Tarefas

1. **Repositório e git**
   - `git init` no diretório atual (hoje não é repo — confirmado)
   - Adicionar upstream `Sigil-Ebook/Sigil` como remote, branch `upstream-tracking`
   - Branch de trabalho `main`, política de rebase mensal contra upstream
2. **Build reproduzível nas 3 plataformas**
   - Windows: seguir [Building_Sigil_on_Windows_with_Qt6.md](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/docs/Building_Sigil_on_Windows_with_Qt6.md); registrar toolchain exata
   - Linux e macOS conforme docs existentes
   - Documentar em `chessbook/BUILD.md`
3. **Empacotamento das dependências Python**
   - Adicionar `chess>=1.11`, `numpy>=2.1`, `fonttools>=4.55` a [winreqs.txt](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/Resource_Files/python_pkg/winreqs.txt) e equivalentes
   - Validar que `import chess` funciona no interpretador embutido
   - Medir impacto no tamanho do instalador (baseline vs. novo)
4. **Esqueleto do núcleo**
   - Criar `src/Resource_Files/python3lib/sigil_chess/` com submódulos vazios
   - `pyproject.toml` + `pytest` + `ruff` rodando **fora** do Qt
   - CI (GitHub Actions) rodando os testes Python em cada push — a base já tem `.github/`
5. **Ponte mínima C++ ⇄ Python**
   - `src/EmbedPython/ChessRoutines.{h,cpp}` com uma única função `PingChessInPython()` → devolve a versão do `python-chess`
   - Item de menu temporário "Xadrez → Diagnóstico" mostrando o resultado
6. **Media types**
   - Registrar `pgn`/`fen`/`epd` em [MediaTypes.cpp](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/Misc/MediaTypes.cpp)
   - Os arquivos são tratados como `MiscTextResource` e aparecem sob **Misc**.
     A pasta `Chess` própria no `BookBrowser` foi movida para a Fase 4: as
     pastas são despachadas por `Resource::ResourceType` em
     [OPFModel.cpp:135](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/MainUI/OPFModel.cpp#L135), não pelo grupo do
     `MediaTypes`, então ela depende de `PgnResource` existir
7. **Branding**
   - Nome, ícone, `SIGIL_FULL_VERSION` → versionamento próprio
   - Diálogo `About` com créditos GPLv3 de Sigil + python-chess

### Critério de aceite

- `cmake --build` limpo nas 3 plataformas
- `pytest` verde no CI
- "Xadrez → Diagnóstico" mostra `python-chess 1.11.x` dentro do app
- Instalador Windows gerado e instalável

**Este último foi dado por cumprido sem nunca ter sido verdade** — ver
[O instalador não levava o xadrez](#o-instalador-não-levava-o-xadrez), 2026-08-05.
O instalador existe agora, mede-se o que ele custa, e o `import chess` foi
conferido no interpretador **empacotado**, que é onde o critério sempre falhou.

### Riscos

Empacotar `numpy` no Python relocatável do macOS é a parte espinhosa
(extensões nativas + assinatura). Reservar tempo; se travar, adiar
`numpy` para a Fase 5 e manter Fases 1–4 com Pillow puro.

---

## Fase 1 — Núcleo PGN/FEN + renderização SVG · 3–4 semanas

**Objetivo:** o domínio funcionando e a primeira funcionalidade real na
mão do usuário — entregue como **plugin**, sem exigir recompilação.

### Tarefas

1. **`core/fen.py`** — parse, validação estruturada (§4.1 da spec), FEN parcial, X-FEN, EPD
2. **`core/pgn.py`** — parser sobre `python-chess` com as extensões da §3.1: recuperação de erro, marcadores `{[%...]}`, `{[#]}`, detecção de encoding, streaming para arquivos grandes
3. **`core/game.py`** — modelo `Game`/`Move`, serialização JSON estável
4. **`core/san.py`** — SAN ⇄ UCI, tradução de idioma de peças, figurina
5. **`core/nag.py`** — tabela `$0`–`$255` com 3 representações por símbolo
6. **`render/svg.py`** — backend SVG com `RenderOptions` completo, `<defs>`/`<use>`, otimização, alvo < 6 KB
7. **Conjunto de peças vetoriais** — desenhar/derivar 1 conjunto próprio (estilo Merida) como `<path>`, licenciado abertamente. **Não** derivar de fonte proprietária
8. **Plugin `InsertDiagram`** (tipo `edit`, PySide6)
   - Campo FEN + preview + opções de tamanho/orientação/coordenadas
   - Insere `<figure class="cb-diagram">` + adiciona o SVG ao manifest via `bookcontainer.addfile()`
9. **Plugin `ImportPGN`** (tipo `input`) — versão mínima: PGN → XHTML sem estilo, um arquivo por jogo. Prova o caminho fim-a-fim

### Critério de aceite — verificado em 2026-07-31

| Critério | Resultado |
|---|---|
| ≥ 95% de cobertura em `core/` | ✅ 98% (349 testes) |
| Parser processa o corpus patológico sem crash | ✅ 16 arquivos; só o deliberadamente quebrado reporta erro |
| 1.000 diagramas SVG em < 20 s | ✅ 0,31 s |
| Renderização determinística (bytes idênticos) | ✅ |
| Resultado passa no epubcheck | ✅ **0 erros, 0 avisos** (epubcheck 4.2.6, EPUB 3.2) |
| Diagrama visível em Calibre, Apple Books e Thorium | 🔵 **Calibre ✅ conferido na tela** (2026-08-05); Apple Books é infactível nesta máquina e Thorium não foi instalado — ver [Rodada de fechamento](#rodada-de-fechamento-das-fases-06--2026-08-05) |

**Achado da fase:** o `python-chess` descarta silenciosamente tokens de
movetext que não consegue interpretar — `1. e4 Qz9 Nf6` vira `e4, Nf6` **sem
erro algum**, com Nf6 promovido a lance das pretas. Para uma base de dados é
irrelevante; para um livro significa publicar a análise de um autor com um
lance a menos. O parser agora varre o movetext bruto e reporta
`pgn.unparsed_token`.

### Marco demonstrável

**Alcançado.** `chessbook/tools/build_sample_epub.py` converte PGN em EPUB
validado; o plugin `InsertDiagram` substitui `[[FEN: ...]]` por diagramas
vetoriais num livro existente.

---

## Fase 2 — Tipografia e fontes de xadrez · 2–3 semanas

**Objetivo:** o livro parecer um livro de xadrez — notação figurina,
símbolos corretos, diagramas por fonte.

### Tarefas

1. **Sistema de perfis de fonte** — schema JSON da §5.3, carregador, validador
2. **Perfis iniciais** — `merida`, `alpha`, `cases`, `leipzig`, `utrecht`, `fritz`, `informator`, `motif`. Validar cada mapa contra a `cmap` real da fonte
3. **`render/fontdiag.py`** — FEN → linhas de glifos + markup + CSS
4. **Cascata de fallback** (§5.6) — `@supports`, SVG oculto, testar em cada leitor da matriz
5. **Subsetting de fonte** com `fontTools` — só os glifos usados; reduz uma TTF de 60 KB para ~8 KB
6. **Auditoria de licenças**
   - Confirmar por escrito a redistribuição de Merida e Alpha 2 com os autores
   - Se não confirmado, **não empacotar** — só perfil + fonte do sistema
   - Selecionar e empacotar fonte de texto OFL (Source Serif 4 ou Charis SIL)
7. **Assistente de perfil de fonte** — rasterizar glifos + casar contra templates → proposta de mapa + grade de confirmação. (Reaproveita o casador da Fase 5; implementar aqui a versão simples de NCC)
8. **Notação figurina no texto** — `<span class="cb-piece" data-piece="N">♘</span>`, com fonte configurável (Unicode ou glifo de fonte de xadrez)
9. **Plugin `ChessTypography`** (tipo `edit`) — converter notação da seleção: idioma, figurina, símbolos

### Critério de aceite — verificado em 2026-07-31

| Critério | Resultado |
|---|---|
| Perfis derivados do arquivo da fonte, não de memória | ✅ 17 de 42 fontes instaladas, validados |
| Diagrama por fonte renderiza a posição correta | ✅ conferido visualmente em 6 famílias |
| Moldura emenda em todas as espessuras | ✅ pareamento por continuidade de traço |
| Subsetting reduz o peso das fontes | ✅ 32–67% (52% típico) — **a meta de 70% era inatingível e foi retirada com a medida que prova isso**; ver abaixo |
| Fonte subset endereçável por caracteres simples | ✅ cmap reconstruído após o subset |
| Os três modos passam no epubcheck | ✅ **0 erros, 0 avisos** cada |
| `chessbook/FONTS.md` documentando cada fonte | ✅ |
| Fallback aciona em leitor sem `@font-face` | ⏳ pendente — exige Kindle Previewer, que não foi instalado |
| Diagrama por fonte idêntico ao SVG em Apple Books e Kobo | 🔵 **Calibre ✅**, e o "idêntico" passou a ser verdade em tamanho também: o tabuleiro por fonte era dimensionado em `em` enquanto o SVG era em mm. Apple Books e Kobo seguem indisponíveis |
| Figurina por glifo de fonte no corpo do texto | ✅ **entregue** (2026-08-05) — era o item fora do escopo da fase |

**Achados da fase:**

1. **Fontes de xadrez antigas usam cmap de símbolo** (glifos em U+F020, não
   U+0020). Carregá-las normalmente renderiza **nada, em silêncio**. Pior: o
   subsetter do fontTools poda o cmap inteiro quando populado por nome de
   glifo, então a fonte embutida saía com 43 glifos e nenhuma forma de
   endereçá-los. O cmap agora é reconstruído após o subset.

2. **Correlação de glifos entre fontes não funciona** para identificar peças —
   uma peça branca de contorno e uma preta preenchida quase não compartilham
   tinta. Substituído por um teste das quatro propriedades que a convenção
   Marroquín garante, que não precisa de fonte de referência.

3. **Ranquear molduras por peso de tinta pareia errado.** Cantos e arestas têm
   contagens de candidatos diferentes, então a aresta fina saía com o canto
   médio e a moldura ficava com um degrau. Resolvido testando se os traços
   emendam na costura entre as duas células.

4. **O ganho de tamanho do modo fonte depende de as posições serem únicas.**
   Com 200 posições distintas: 220 KB contra 1000 KB do SVG (4,5× menor). Mas
   diagramas SVG são deduplicados por conteúdo e os de fonte são inline — um
   livro de aberturas que repete a mesma tabiya pode ser menor em SVG.

**Fora do escopo entregue:** figurina por glifo de fonte no corpo do texto. A
figurina Unicode (♘f3) já funciona desde a Fase 1 e é o que a maioria dos
livros modernos usa; a variante por fonte (estilo Informator) fica pendente.

---

## Fase 3 — Motor de layout editorial · 4–5 semanas

**Objetivo:** PGN entra, livro completo sai. É aqui que o produto passa
a existir.

### Tarefas

1. **Contrato de marcação** (§7.2) — congelar as classes CSS e `data-*`; documentar em `chessbook/MARKUP.md`. Mudar isso depois quebra livros existentes
2. **Motor de templates** — Jinja2 (bundlar) ou templating próprio mínimo; `template.json` com opções expostas
3. **Template `nic-classic`** completo — o de referência, com todo o cuidado tipográfico da §7.1
4. **Templates adicionais** — `informator`, `everyman`, `puzzle-book`, `nic-yearbook`, `tournament-bulletin`
5. **`layout/nic.py`** — Game → XHTML: linha principal, variações aninhadas com alternância de delimitadores, comentários, NAGs, diagramas
6. **Resolução de pontos de diagrama** — `{[#]}`, manual, automático a cada N lances, heurística (fim de comentário longo, posição crítica)
7. **`core/eco.py`** — base ECO A00–E99, classificação por Zobrist com transposições, nomes PT/EN
8. **Normalização de nomes de jogadores** — algoritmo + tabela de aliases editável
9. **`layout/indexes.py`** — 6 índices da §7.4, com âncoras e integração ao NAV
10. **Agrupamento em capítulos** — por header do PGN, por arquivo, por quantidade, manual
11. **Geração de NAV/NCX** — reaproveitar [NavProcessor.cpp](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/ResourceObjects/NavProcessor.cpp) e o gerador Python já existente em `python3lib/ncxgenerator.py`
12. **Preservação do PGN** — `OEBPS/chess/games/*.pgn` + `project.json`; opção "exportação limpa"
13. **Rebuild incremental** — cache por hash de partida
14. **Plugin `BuildBook`** (tipo `output`/`edit`) — pipeline completo acionável

### Critério de aceite — verificado em 2026-07-31

| Critério | Resultado |
|---|---|
| Contrato de marcação congelado e documentado | ✅ [MARKUP.md](MARKUP.md) |
| Tipografia editorial (números, delimitadores, figurina, símbolos) | ✅ 616 testes no total |
| Saída passa no epubcheck sem erros nem avisos | ✅ **24 combinações, 0 erros e 0 avisos** (epubcheck 4.2.6, Java 8) — ver [validate_matrix.py](tools/validate_matrix.py) |
| Todo template usa o mesmo vocabulário de classes | ✅ verificado por teste, nos 7 templates |
| Índice de jogadores colapsa variantes de nome | ✅ `Carlsen, M.` funde com `Carlsen, Magnus` |
| PGN de origem viaja dentro do livro | ✅ `chess/games/*.pgn` + `chess/project.json` |
| `project.json` faz round-trip para um `BookSpec` | ✅ |
| Livro de 100 partidas em < 30 s | ✅ **0,94 s** (250 diagramas, 250 posições distintas) |
| Rebuild incremental < 2 s | ✅ **0,06 s** com 100 partidas; **0,86 s** com 1.000 |
| Livro de 1.000 partidas < 5 min | ✅ **11 s**, 40 MB |
| Os 7 templates na matriz de leitores | 🔵 os **9** templates × 3 modos de diagrama montados e passados pelo Calibre (2026-08-05); os demais leitores seguem indisponíveis |

**Entregue:** [MARKUP.md](MARKUP.md) com o contrato congelado;
`layout/typeset.py` com a tipografia (número de lance só onde é preciso,
delimitadores alternando por profundidade, símbolos colados ao lance por word
joiner, figurina marcada e não substituída); `layout/templates.py` com **7**
templates e 3 regras de capítulo; `core/players.py`; `layout/indexes.py` com os
**6** índices; `layout/book.py` reunindo tudo; `layout/cache.py` com o rebuild
incremental; o plugin `BuildBook`.

**`core/eco.py` — entregue depois.** Base de **151 linhas** cobrindo os cinco
volumes, com classificação **por posição** e não por sequência de lances, de
modo que transposições são reconhecidas: um Nimzo-Índia alcançado por 1.Nf3
classifica como E21 igual ao alcançado por 1.d4. Toda a tabela é reproduzida no
lance a lance pela suíte de testes — uma sequência ilegal falha alto em vez de
classificar livros errado em silêncio.

Três decisões que valem registro:

- a tag `ECO` do PGN é preferida por padrão (`classify_eco="missing"`), porque
  uma fonte publicada costuma conhecer suas próprias aberturas melhor que uma
  tabela de 151 entradas; `"always"` força a derivação para uniformizar um PGN
  vindo de várias fontes;
- um jogo que começa de posição montada **nunca** é classificado — um estudo de
  final não tem abertura, e chutar uma seria pior que omitir;
- a tabela é um subconjunto curado, não os 500 códigos. Uma abertura fora dela
  recebe o ancestral mais próximo que estiver, ou código nenhum.

**Completada em 2026-07-31.** Os cinco pendentes fecharam:

- **Os 3 templates restantes** — `nic-yearbook` (teoria: o código ECO lidera e
  os jogadores viram linha de crédito), `quality-chess` (didático, diagramas
  grandes) e `tournament-bulletin` (compacto, sem ornamento).
- **`core/endgame.py`** — classificação de finais por material. O limiar é o de
  Speelman (≤ 13 pontos de material sem peões, por lado), o lado mais forte é
  nomeado primeiro (`R+P vs R`, nunca `R vs R+P`) e as famílias seguem os
  capítulos de um manual de finais.
- **`core/themes.py`** — temas por marcação do autor (tag `Theme`, marcador
  `{[%theme ...]}`), por NAG, e por derivação estrutural.
- **Os 3 índices restantes** — finais, temas e posições. O de posições é
  chaveado por Zobrist, não por FEN, de modo que a mesma posição alcançada por
  duas ordens de lances em duas partidas é **uma** entrada.
- **`layout/cache.py` + plugin `BuildBook`** — rebuild incremental por hash de
  partida, e o pipeline acionável a partir do livro.

**Corrigido depois:** a tabela ECO foi completada — **500 códigos**, A00–E99,
cem por volume. Esta linha dizia "151 das ~500" e ficou desatualizada; a
contagem foi conferida no código em 2026-08-04.

**Validação.** `chessbook/tools/validate_matrix.py` monta 24 combinações —
7 templates, 3 modos de diagrama, 3 idiomas de notação, cada um dos 6 índices
isolado, agrupamento por capítulo, exportação limpa — e passa cada uma pelo
epubcheck. **0 erros e 0 avisos** em todas. A ferramenta falha com aviso, não só
com erro: o critério da fase é zero dos dois, e um aviso que ninguém olha é um
critério que ninguém está cobrando. Requer `EPUBCHECK_JAR` apontando para o jar;
o 4.2.6 é a última versão que roda em Java 8.

**Quatro achados da fase:**

1. **Os índices numeravam a ordem de entrada, os capítulos a ordem do livro.**
   Com `ChapterRule(mode="header")` o agrupamento reordena as partidas, e cada
   entrada de índice apontava para o jogo errado. O livro validava como XHTML e
   estava quebrado para ler. Corrigido numerando pela ordem do livro; há teste.

2. **"Sacrifício" não é derivável e não foi derivado.** Material entregue e
   devolvido seis lances depois é uma combinação; entregue e perdido é um erro;
   separar os dois exige engine ou anotador. O tema só entra no índice quando um
   humano o marcou — por marcador ou pelos NAGs de compensação ($44–$47), que é
   como um anotador já escreve isso. Cada tema registra sua `origin`, então o
   índice distingue o que o autor disse do que a posição prova.

3. **O rebuild incremental cacheava o trabalho errado.** Cachear só o XHTML por
   partida levou o rebuild de 1.000 partidas de 11 s para 4,3 s e parou aí: os
   índices redescobriam a cada build o ECO, o final e os temas de cada jogo —
   dois terços do tempo. Com os fatos por partida no cache, 0,86 s.

4. **O classificador ECO replayava a partida inteira.** A tabela mais profunda
   tem 17 plies; ele repetia os 70. Agora para em 25 (17 + margem para
   transposições tardias), documentado como o trade-off que é.

### Marco demonstrável

**Alcançado.** `layout.book.build()` produz um livro completo — capítulos, 6
índices, ECO por posição, tipografia editorial — em 7 templates, e o plugin
`BuildBook` o reconstrói de dentro do próprio livro reaproveitando as partidas
que não mudaram.

---

## Fase 4 — UI nativa · 4–5 semanas

**Objetivo:** deixar de ser "Sigil com plugins" e virar um editor de
xadrez.

### Tarefas

1. **`BoardWidget`** — QWidget de tabuleiro: pintura, drag&drop, modo setup, girar, copiar/colar FEN, casas realçadas, setas
2. **`MoveListWidget`** — árvore de lances com variações recolhíveis, navegação por teclado, promoção/demoção de variação, exclusão de sublinha
3. **`ChessDock`** — dock reunindo tabuleiro + lances + navegação, no padrão dos docks existentes
4. **Sincronização bidirecional** — cursor no `CodeViewEditor` sobre `.cb-move` → tabuleiro; clique no tabuleiro → cursor. Ponte via `data-fen`; usar [TagLister.cpp](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/Parsers/TagLister.cpp) para localizar o span sob o cursor
5. **`InsertDiagram` nativo** — substitui o plugin da Fase 1, com preview ao vivo
6. **`PgnResource` + `PgnTab`** — abrir `.pgn` no livro, com highlighter próprio (modelo: [CSSHighlighter.cpp](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/Misc/CSSHighlighter.cpp)) e tabuleiro sincronizado
7. **`ImportPGN` nativo** — registrar em [ImporterFactory.cpp:55](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/Importers/ImporterFactory.cpp#L55); "Abrir…" aceita `.pgn` diretamente
8. **`PgnImportWizard`** — seleção de jogos, filtros (ELO, ano, jogador, ECO), mapeamento de capítulos, escolha de template
9. **`ChessFontManager`** e **`BookStyleDesigner`** com preview ao vivo
10. **Menu Xadrez** completo (§9.5) + atalhos configuráveis via `KeyboardShortcutManager`
11. **Injeção no Preview** — CSS de resolução de fonte + JS de clique em lance
12. **Validador de xadrez** (§8.1) como plugin `validation` + relatórios (§8.2)
13. **Integração com Automate** — expor "reconstruir livro", "regerar diagramas" como passos de pipeline

### Critério de aceite — verificado em 2026-08-01

| Critério | Resultado |
|---|---|
| Editar um lance no XHTML e ver o tabuleiro seguir | ✅ nas duas direções |
| Navegar uma partida de 60 lances sem lag (< 16 ms/lance) | ✅ busca para trás, não varredura |
| Abrir um PGN de 5.000 jogos sem congelar a UI | ✅ cabeçalhos apenas, em thread de trabalho |
| Todos os diálogos funcionam em modo claro e escuro | 🔵 **janela principal ✅ nos dois temas** (2026-08-05); os diálogos individuais continuam sem inspeção — a automação que os abriria derrubou o programa, ver abaixo |
| Strings novas extraídas para `.ts` | ✅ **466 strings em 20 contextos** (2026-08-05); `lrelease` gera o `.qm` com 146 traduções |

**Entregue.** Os treze itens, com uma exceção nomeada abaixo.

- **`ChessFollowCursor` ligado.** Existia e nunca era chamado — a sincronização
  bidirecional da Fase 4 estava metade escrita e zero por cento ativa. Ligada
  ao sinal de cursor de cada aba, com guarda de reentrância nos dois sentidos.
- **`PgnResource` + `PgnTab` + `PgnHighlighter`** — `.pgn` abre em aba própria,
  com realce de sintaxe e tabuleiro que **segue o cursor**. Traz junto a pasta
  `Chess` no `BookBrowser`, adiada desde a Fase 0 porque dependia do tipo de
  recurso existir.
- **`ImportPGN` nativo** — `.pgn` em Arquivo > Abrir. Não monta livro: gera um
  onde o descompactador poria um e deixa o `ImportEPUB` lê-lo de volta, então
  manifesto, spine, NAV e verificação de boa-formação continuam sendo os do
  upstream e continuam certos quando mudarem.
- **`InsertDiagram` nativo** com preview ao vivo. A diferença que importa: o
  preview **é** o diagrama — mesmos bytes, mesmo renderizador — e não um
  segundo desenho que concorda por construção e pode parar de concordar.
- **`PgnImportWizard`** — filtros (jogador, evento, ECO, ELO, ano), seleção,
  e as configurações do livro. Lê `headers_only` numa thread de trabalho.
- **`BookSettingsWidget`, `BookStyleDesigner`, `ChessFontManager`** — as listas
  de templates, índices, modos e perfis são **perguntadas ao núcleo**, nunca
  reescritas em C++.
- **Menu Xadrez** da §9.5, com `Ctrl+Shift+D` e todas as ações rebindáveis.
- **Injeção no Preview** — clicar num lance põe a posição no tabuleiro; uma
  fonte de xadrez que o livro nomeia e não carrega é denunciada na tela.
- **Validador de xadrez** (§8.1) — plugin `validation` + ação nativa, os dois
  sobre `sigil_chess.validate`, com **31 testes**.
- **Relatório de xadrez** (§8.2) — partidas, diagramas, notação e fontes.
- **Integração com Automate** — `ChessValidate`, `ChessRegenerateDiagrams` e
  `ChessRebuildBook` como passos de pipeline.

**Três achados da fase:**

1. **Um `<span>` aninhado quebrava o leitor de lances.** A regex de `cb-move`
   era não-gulosa e parava no `</span>` interno do `cb-piece`, lendo `♘f3`
   como `♘`. O validador reportaria **todo lance de peça de todo template
   figurino** como ilegal — que é exatamente como um validador é desligado.
   Agora o fechamento é achado contando, não casando.

2. **Detectar idioma de notação lance a lance não funciona.** `C` é o cavalo
   em português, espanhol e francês; perguntar a cada lance "de que idioma é
   você" responde "não dá para saber" na maior parte de um livro e nunca vê a
   mistura. O teste certo é **interseção**: se nenhum idioma explica todos os
   lances, o livro mistura. `N` só é inglês e `C` nunca é, e os dois juntos
   não deixam nada.

3. **Mandar o arquivo inteiro pela ponte a cada tecla não escala.** O
   tabuleiro do `PgnTab` reconsulta o núcleo a cada movimento do cursor; com
   um PGN de vários megabytes, serializar tudo em JSON a cada 120 ms é a
   diferença entre os "5.000 jogos sem congelar" do critério e uma aba que
   para de responder. Só a partida onde está o cursor atravessa.

**Não entregue nesta fase:** `DiagramOCR` e o modo lote, que dependiam da Fase 5
e foram entregues com ela em 2026-08-03; `NotationSettings` como diálogo
próprio — as mesmas opções existem no `BookSettingsWidget`; a conversão de
notação da seleção e a regeração de diagramas são ações de menu que apontam
para os plugins que já fazem o trabalho, em vez de duplicá-lo em C++.

**Uma dívida nomeada:** reconstruir o livro roda por minutos e a ponte é
síncrona, então `Reconstruir Livro` aponta para o plugin em vez de fingir que
é instantâneo. Mover o build para uma thread de trabalho com progresso
cancelável é trabalho da Fase 7 (desempenho), não desta.

### Marco demonstrável

**Alcançado.** Um `.pgn` arrastado para a janela vira livro pelo assistente;
o `.pgn` dentro do livro abre com tabuleiro que segue o cursor; clicar num
lance no Preview põe a posição no painel; e `Xadrez > Validar` reporta o que
está errado no xadrez, não no XML.

---

## Fase 5 — Visão imagem → FEN · 4–6 semanas

**Objetivo:** digitalizar diagramas de livros existentes.
*Independente da Fase 4 — paralelizável com 2 devs.*

### Tarefas

1. **Corpus rotulado** — ≥ 500 diagramas com FEN verdadeira, estratificado por cenário. **Fazer isto primeiro**; sem corpus não há como saber se o pipeline funciona
2. **`vision/templates.py`** — gerador da biblioteca: rasterizar cada perfil de fonte e cada conjunto SVG em 64×64, 3 pesos de traço → `.npz`
3. **`vision/grid.py`** — pré-processamento, deskew, localização do tabuleiro por contorno + autocorrelação, validação de 9 linhas
4. **`vision/segment.py`** — homografia, corte em 64 células, detecção de cor da casa
5. **`vision/classify.py`** — NCC + IoU + momentos de Hu, auto-seleção de perfil, confiança por casa
6. **`vision/repair.py`** — validação de legalidade + busca em feixe para corrigir casas de baixa confiança
7. **Orientação** — OCR de coordenadas nas margens (dígitos/letras: template matching simples, sem Tesseract), heurística de fallback
8. **Inferência de campos não-visuais** — lado a jogar por OCR de legenda/marcador; roque por heurística. Sempre marcado como inferido (§6.3)
9. **`DiagramOCR`** — diálogo de revisão (§6.4): retângulo ajustável, casas incertas em âmbar, correção por clique
10. **Modo lote** — varrer todas as imagens do livro, ordenar por confiança crescente, substituição em massa raster → SVG
11. **Harness de avaliação** — script que roda o corpus e reporta acerto por casa/diagrama por cenário; **falha o CI** se regredir abaixo das metas da §6.6
12. **Execução assíncrona** — `QtConcurrent` + progresso cancelável

### Critério de aceite — verificado em 2026-08-03

Medido por `chessbook/tools/vision_benchmark.py` sobre 60 posições por cenário:

| Cenário | Por casa | Meta | Por diagrama | Meta | |
|---|---|---|---|---|---|
| Screenshot digital | **100%** | 99,9% | **100%** | 99% | ✅ |
| PDF vetorial | **100%** | 99,5% | **100%** | 97% | ✅ |
| Scan 300 dpi | **100%** | 99% | **100%** | 92% | ✅ |
| Scan 150 dpi degradado | **99,6%** | 96% | **86,7%** | 70% | ✅ |
| Fonte Merida / Leipzig | **100%** | — | **100%** | — | ✅ |
| Fonte Chess Cases | **100%** | — | **100%** | — | ✅ |

E, novo nesta rodada, o diagrama como um livro de verdade o imprime — os sete
casos abaixo liam **zero** diagramas inteiros antes:

| Impresso como | Por diagrama | Meta | |
|---|---|---|---|
| Sem ornamento | **100%** | 95% | ✅ |
| Moldura fina | **100%** | 95% | ✅ |
| Moldura dupla | 97,5% | 95% | ✅ |
| Com coordenadas | **100%** | 95% | ✅ |
| Coordenadas + moldura | **100%** | 95% | ✅ |
| Marcador de lance | **100%** | 95% | ✅ |
| Pretas embaixo | **100%** | 95% | ✅ |

**Quatro bugs encontrados medindo, não revisando (2026-07-31):**

1. **Templates sem o mesmo recorte dos candidatos.** `_cut` apara 6% da borda
   de cada casa para excluir linhas de grade; os templates eram renderizados
   sem isso, deixando a peça ~13% maior no candidato. Suficiente para confundir
   torre com rei.
2. **`_corner_shade` usava mediana.** Uma casa hachurada é majoritariamente
   branca com linhas finas — a mediana dá 255, igual à casa clara. O padrão do
   tabuleiro ficava invisível e diagramas de fonte simbólica não eram achados.
3. **A classe "vazia" correlacionava zero com tudo.** Um campo uniforme, após
   subtrair a média, vira o vetor nulo. Em imagem limpa vencia por ser checada
   primeiro; com ruído perdia para qualquer peça. Um scan virava um tabuleiro
   coberto de peças imaginárias. Ocupação agora é decidida por contraste, e
   **por tom de casa** — senão a hachura das casas escuras conta como tinta.
4. **O limiar de ocupação no maior vão descartava as peças brancas em casas
   claras.** Um contorno branco sobre fundo claro é apenas um pouco mais alto
   que o vazio, então o maior vão cai entre peça branca e peça preta. A fileira
   de trás saía como `R1B1K1N1`. O limiar agora ancora no piso do grupo.

**Completada em 2026-08-03.** As duas metas vermelhas fecharam e os quatro itens
que faltavam foram entregues.

- **`DiagramOCR`** — o diálogo de revisão da §6.4. Casas incertas em âmbar sobre
  o tabuleiro, corrigíveis por clique; retângulo ajustável sobre a imagem de
  origem; e cada campo rotulado como **lido** ou **inferido**, que é a §6.3
  escrita na tela em vez de num comentário.
- **Modo lote** — `vision/batch.py` + `DiagramBatchDialog`, do pior para o
  melhor. Roda em thread de trabalho com progresso e um Cancelar que cancela.
- **Orientação por coordenadas** — `vision/orient.py`, sem Tesseract e sem
  precisar acertar cada glifo (abaixo).
- **Lado a jogar por legenda** — `vision/caption.py`, em onze idiomas.

**Cinco achados desta rodada:**

1. **O benchmark media o caso mais fácil que existe.** Todo cenário renderizava
   sem moldura, sem coordenadas e sem marcador — e um livro de verdade não
   imprime nenhum diagrama assim. Medido com ornamento, o reconhecedor lia
   **zero** diagramas inteiros nos seis casos: a busca por recorte achava o
   tabuleiro perto o bastante para parecer certo e errado por uma fração de
   casa, e o erro acumula pelas oito colunas até a leitura vir embaralhada. A
   §6.1 pedia detecção do período da grade desde o começo; não estava lá.
2. **O perfil de aresta somado ouve as peças, não a grade.** Toda peça tem base
   plana, toda base é uma aresta horizontal forte, e as bases de uma fileira se
   alinham — então a régua se ajustava à mobília. Um quantil baixo faz a
   pergunta certa: esta linha muda *de ponta a ponta*? Uma fronteira entre
   fileiras muda, porque casas verticalmente vizinhas são sempre de tons
   opostos; a base de uma peça muda uma casa e nada dos lados.
3. **Ajustar os dois eixos junto elimina o meio-passo.** Sozinho, um eixo
   prendia em metade do espaçamento verdadeiro — nove linhas a meio passo ainda
   caem sobre quatro fronteiras reais, e com o marcador de lance somando arestas
   isso bastava para vencer. Os dois eixos nunca erram igual ao mesmo tempo, e
   um tabuleiro tem casas quadradas: uma medida só para os dois remove a falha
   em vez de detectá-la depois.
4. **A IoU da máscara, que a §6.1 especifica, piora a leitura.** Foi construída
   e medida: monotonicamente pior em todo peso testado, de 98,5% das casas com
   peso zero a 95,5% com peso 0,5. Ela perde pela razão pela qual foi querida —
   descarta quão escuro é cada pixel e guarda só onde a tinta caiu, e nos scans
   degradados, que são o caso difícil, onde a tinta caiu é exatamente o que o
   desfoque e o JPEG destroem. Removida, com o achado registrado. Os momentos
   de Hu saem da mesma silhueta limiarizada e herdam a falha, então não foram
   construídos.
5. **Um número servia a duas perguntas diferentes.** A escolha do conjunto de
   templates ("quão bem este estilo explica o tabuleiro") e a marcação de casa
   incerta ("quão decidida foi esta casa") usavam o mesmo valor. Separá-las em
   `fit` e `confidence` levou o cenário de 150 dpi de 93,8% para 98,5% das casas
   sozinha. E a peça que faltava para 99,6% foi um piso de `fit`: a ocupação é
   decidida antes de haver um estilo escolhido, então ela é cega a um borrão de
   JPEG que carrega tanta tinta quanto uma peça. Depois de escolhido, não é —
   a pior peça genuína marca 0,72 e o melhor fantasma 0,66, sem sobreposição.

**Sobre a leitura das coordenadas.** Ela não precisa acertar glifo nenhum. O que
se testa é se os oito rótulos da lateral encaixam melhor como `1..8` para cima
ou `8..1`, **como sequência inteira** — metade pode ser lida errado e a resposta
ainda sai certa, porque a hipótese errada tem que explicar oito rótulos fora de
ordem. É o que torna casamento de template contra a tipografia desconhecida de
um livro qualquer viável. Quando não há coordenadas, a orientação é deduzida de
onde estão as peças e **se declara um palpite**.

**Uma nota de honestidade sobre o parâmetro.** O piso de `fit` em 0,70 cai dentro
de uma lacuna real e medida, mas é uma lacuna estreita: subi-lo para 0,80 leva o
acerto por diagrama a 150 dpi de 87% a zero. O benchmark documenta isso e o CI
o cobra.

**Verificado rodando o app** (2026-08-03). `Xadrez > Diagramas > Ler Todos os
Diagramas` sobre um EPUB de teste com três diagramas raster: lê os três pela
ponte, ordena do pior para o melhor (51%, 63%, 66% — o de 51% é o que foi
borrado de propósito), conta as casas incertas de cada um e não marca nenhum
para substituição. `DiagramOCR` compila e compartilha o caminho de leitura já
verificado, mas **não foi conferido na tela**; a inspeção visual em tema claro e
escuro segue pendente desde a Fase 4.

**Um achado que só aparece rodando.** O build normal nunca implantava o núcleo
Python ao lado do executável — a cópia estava presa ao alvo `copyfiles`, que só
roda ao montar o instalador. O app subia com o núcleo de dias antes: menus todos
presentes, ações chamando um domínio que ainda não as tinha. Não dá erro, dá
silêncio, e uma função de ponte que não existe é indistinguível de um
travamento. `src/qt6sigil.cmake` agora copia a cada link.

**Não entregue:** os serviços externos de OCR seguem descritos e não chamados,
pela razão registrada abaixo.

### Sobre serviços externos de OCR

`vision/backends.py` descreve serviços web mas **não os chama**. O
[Chess OCR de Viktoras Paliulionis](https://helpman.komtera.lt/chessocr/) não
publica API nem termos de uso, e dirigi-lo programaticamente jogaria carga não
solicitada no servidor gratuito de alguém. O que existe é um *handoff*: abrir
no navegador, colar o FEN de volta. `HttpRecognizer` é a costura pronta para
quando houver uma API autorizada.

### Nota de calibração — como saiu

A previsão era que screenshot digital e PDF vetorial seriam atingidos com folga
(foram, 100%) e que 150 dpi era o risco. Foi mesmo o único que exigiu trabalho,
e o que o fechou não foi perseguir pontos: foram três bugs — um número servindo
a duas perguntas, um piso de `fit` que não existia, e uma métrica especificada
que atrapalhava. Nenhum apareceu numa revisão de código.

### Portão de regressão

A §6.6 diz que regressão nas metas quebra o build, e agora quebra:
`.github/workflows/chessbook-core.yml` roda `vision_benchmark.py` a cada push e
sai diferente de zero se qualquer cenário cair abaixo da meta.

Para isso ser um portão e não um sorteio, o corpus precisou virar determinístico.
O ruído vinha de `np.random.normal` sem semente, e a mesma revisão do código
media 61,7% ou 48,3% conforme o dia — um portão assim reprova por azar e aprova
uma regressão real por sorte. Agora cada posição de cada cenário é degradada pela
mesma semente sempre.

---

## Fase 6 — Engine (Stockfish) · 3 semanas

**Objetivo:** validação assistida e enriquecimento de anotações.

### Tarefas

1. **`engine/uci.py`** — cliente UCI (`chess.engine` do python-chess), gerenciamento de processo, timeout, cancelamento
2. **Descoberta e configuração** — detectar Stockfish instalado; **não empacotar** (Stockfish é GPLv3, empacotável, mas o binário multiplataforma pesa; oferecer download opcional na primeira execução)
3. **Análise sob demanda** — posição atual no `ChessDock`, com faixa de avaliação e melhores linhas
4. **Análise de partida completa** — em segundo plano, com progresso; detectar erros graves
5. **Enriquecimento automático** — sugerir NAGs de avaliação ($14–$19) e marcar lances duvidosos. **Sempre como sugestão revisável**, nunca aplicado direto
6. **Validação assistida** — apontar variações que perdem material, linhas que não checam, mates anunciados incorretamente
7. **Sugestão de diagramas** — marcar posições críticas (grande oscilação de avaliação) como candidatas a diagrama

### Critério de aceite — verificado em 2026-08-04

| Critério | Resultado |
|---|---|
| Analisar 40 lances a 0,5 s/lance sem travar a UI, cancelável | ✅ **41,0 s, pior passo 503 ms** — medido contra Stockfish 18 |
| Sugestões de NAG revisáveis individualmente antes de aplicar | ✅ nada é aplicado sem tique; nenhuma linha vem ticada |
| Ausência de Stockfish degrada com elegância (recurso oculto, sem erro) | ✅ **conferido rodando o app** |
| Cobertura de `engine/` | ✅ 90% no pacote, 95% na camada de julgamento |

**A medida, em detalhe** (`chessbook/tools/engine_benchmark.py`, Kasparov–Topalov
Wijk aan Zee 1999, 80 plies, Stockfish 18, 500 ms/posição, MultiPV 2):

| | |
|---|---|
| Buscas | 81 (não 160 — ver o achado 4) |
| Total | 41,0 s |
| Primeiro passo | 824 ms (partida do processo e hash fria) |
| Mediana | 502 ms |
| **Pior passo** | **503 ms** |

O número que importa não é o total: é o **pior passo**. A execução é dirigida
uma posição por turno do event loop, então a janela fica sem responder por
exatamente um passo de cada vez e não mais. Quarenta segundos com pior passo de
meio segundo são uma barra de progresso; os mesmos quarenta segundos numa
chamada só são um travamento.

**Entregue.** Os sete itens.

- **`engine/discovery.py`** — acha o motor: o configurado, o do `PATH`, os
  lugares que os instaladores usam em cada plataforma, e `~/.chessbook/engines/`
  para quem baixou um binário. Um candidato só entra na lista **depois de
  responder ao handshake UCI**, então a lista nunca tem um arquivo que apenas
  tem o nome certo.
- **`engine/uci.py`** — a sessão. O processo sobrevive à chamada: analisar uma
  partida de 40 lances um passo por turno do event loop pagaria a partida do
  Stockfish 81 vezes. Toda pontuação sai do ponto de vista das **brancas** —
  ver o achado 1.
- **`engine/analysis.py`** — puro. Recebe avaliações e devolve julgamentos,
  NAGs sugeridos, achados e candidatos a diagrama. É o que torna cada limiar
  testável sem processo nenhum.
- **Seis funções de ponte** — `status`, `analyse`, `plan`, `step`, `review`,
  `close`. Quatro em vez de uma porque a análise é a única coisa aqui que é
  lenta **e** aberta: pergunte que trabalho há, faça uma unidade dele, repita,
  depois julgue. O `GameAnalysisDialog` roda esse laço a partir do event loop,
  que é o que faz a barra de progresso andar e o Cancelar cancelar.
- **`EnginePanel`** — a faixa de avaliação da §9.1, mais as linhas por trás do
  número. Análise **desligada** até o usuário ligar, e desligada de novo quando
  o painel some: um editor que roda um motor a todo vapor porque uma doca ficou
  aberta é um laptop que descarrega sem motivo visível.
- **`GameAnalysisDialog`** — a passagem sobre a partida inteira, as sugestões
  de NAG, a validação assistida e os candidatos a diagrama, numa passagem só.
  Aplicar é do chamador; o diálogo devolve listas.
- **`EngineSetupDialog`** — escolher o motor, threads, hash, tempo por posição.

**Sete achados da fase:**

1. **Centipeões medem a coisa errada nas duas pontas.** A regra óbvia —
   "perder mais de três peões de avaliação é um erro grave" — erra em cima e
   embaixo. Medido: na igualdade, três peões jogados fora valem **25 pontos**
   de porcentagem de vitória; a partir de +9 valem **6,4**. O mesmo número de
   centipeões, dois julgamentos editoriais opostos, e nenhum limiar em
   centipeões consegue separá-los. Os limiares passaram a ser em porcentagem de
   vitória, que comprime a ponta decidida e expande o meio crítico — que é o
   que o julgamento de um anotador faz sem pensar. O mate escapa dessa medida
   por construção (mate em 3 e +9 são ambos 100%) e por isso é um achado
   separado, não uma categoria.

2. **O tabuleiro nunca emitiu a posição inicial.** O painel escutava
   `positionChanged`, que dispara numa *mudança* — e o tabuleiro começa a vida
   *mostrando* a posição inicial sem nunca ter mudado para ela. Ligar a análise
   antes de tocar em qualquer coisa analisava **nada, em silêncio**: barra
   cinza, lista vazia, nenhum erro. Só aparece rodando. Agora o painel é
   alimentado por `refreshReadout`, que é o único lugar que sabe o que o
   tabuleiro está mostrando, seja quem for que pôs a posição lá.

3. **A descoberta ignorava argumentos, e a checagem discordava do recurso que
   ela liberava.** Um motor que precisa de linha de comando — o Lc0 e seu
   arquivo de pesos — era sondado pelado, respondia coisa nenhuma e era
   reportado como "não é um motor UCI que funcione", enquanto o caminho da
   análise, que passa os argumentos, o rodava perfeitamente. O menu ficava
   escondido para um motor instalado e operante.

4. **A lista é de posições, não de lances.** Dois lances consecutivos da linha
   principal compartilham a posição entre eles: 80 plies são **81 buscas**, não
   160. Medido numa partida real de 40 lances.

5. **Um símbolo de posição em todo lance é ruído.** Uma abertura em que o motor
   diz ⩲ por quarenta lances tem uma coisa a dizer, não quarenta. A avaliação
   da posição é sempre *reportada* — o revisor quer vê-la — mas só entra no
   conjunto proposto quando a faixa **mudou** ou quando o lance em si está
   sendo marcado.

6. **Uma camada que fala protocolo de linha com um subprocesso não se testa com
   mock** — um mock de `chess.engine` testaria que o mock foi chamado. A suíte
   embarca um motor: `chessbook/tests/fake_engine.py` fala UCI de verdade
   (handshake, opções, `go`, `bestmove`, MultiPV) e busca um ply, pontuando por
   material. Um ply basta para ser útil: ele vê uma dama pendurada, então
   "entregar a dama é um erro grave" testa os limiares e não uma tabela de
   números inventados. Onde há um motor de verdade (variável de ambiente
   `CHESSBOOK_TEST_ENGINE`), dois testes a mais rodam contra ele — inclusive um
   mate a seis lances, que é a conversão de `Mate(n)` que o motor falso, vendo
   um ply, **nunca exercita**.

7. **`Analisar Partida…` não tinha partida nenhuma para analisar.** A doca de
   xadrez tem uma árvore de lances, e nada no programa a preenchia: a aba de
   PGN da Fase 4 carrega um tabuleiro e uma FEN, não um jogo, e o menu ia
   responder "não há partida no tabuleiro" para sempre. Agora a partida vem de
   onde ela existe — **o jogo em que o cursor está**, na aba `.pgn` — e as
   anotações aceitas são **escritas de volta no arquivo**, como uma edição só,
   desfazível com um Ctrl+Z. Sem isso, "aplicar" queria dizer "mostrar num
   painel até a janela fechar". O caminho de volta é `game_to_pgn_json`, e há
   teste de ida e volta: um comentário e uma variação que se perdessem na
   escrita transformariam aplicar numa anotação em apagar a análise do autor.

**Verificado rodando o app com Stockfish 18** (2026-08-04). Um `.pgn` de 44
lances aberto pelo `Arquivo > Abrir` vira livro; o `.pgn` que o livro carrega
abre em aba própria; com o cursor dentro da partida, `Xadrez > Análise >
Analisar Partida…` abre com **88 posições** para olhar, roda com barra de
progresso e um **Parar** que para, e ao fim mostra 37 lances com algo a dizer,
0 achados e 8 candidatos a diagrama, assinados **Stockfish 18**. Marcadas duas
sugestões e aplicadas, o `.pgn` na aba passou a ler `9.Qxh6 $1 $14 Bb7` e
`17.g3 $10 Kb8`, com o resto da partida intacto e um Ctrl+Z desfazendo tudo.

**Dois defeitos que só a tela mostrou:**

- **A lista de lances trazia 62 linhas de 87.** O filtro deixava passar
  qualquer lance com um julgamento, e `best` é um julgamento — só que ele é o
  motor concordando com o autor, que é o caso comum numa partida que vale
  publicar. Um revisor procurando dois erros recebia sessenta e duas linhas.
  Agora uma linha precisa de algo a fazer (uma sugestão), algo errado, ou um
  mate perdido; a mesma partida dá **37**.
- **Ordenar candidatos a diagrama por oscilação punha a ordem ao contrário.**
  Um lance único tem, por definição, oscilação quase nula — o jogador o achou.
  Ranqueando por oscilação, cada recaptura forçada do final ficava acima do
  lance em que a partida virou. Agora ordena por motivo primeiro.

**Sem motor instalado**, o menu
**Xadrez** não tem submenu **Análise** e a doca não tem faixa de avaliação —
só a entrada **Motor de Xadrez…**, que é como se aponta para o motor recém
instalado (esconder *essa* tornaria o recurso inalcançável justamente nas
máquinas que precisam dele). Apontando o ajuste para um motor UCI, o submenu
**Análise** aparece com **Analisar Posição** e **Analisar Partida…**, o painel
surge na doca, e `Analisar Posição` produz a barra, `depth` e as três linhas do
MultiPV na ordem certa.

**Sobre reproduzir a medida.** Uma busca limitada por relógio **não é
reproduzível**: o mesmo motor na mesma posição chega a uma profundidade
diferente numa máquina mais ocupada, então os veredictos mudam entre execuções
enquanto os tempos não mudam. Medido: duas execuções a 500 ms deram 1 e 0 erros
graves para as brancas; duas execuções a 300.000 nós deram contagens idênticas.
O `engine_benchmark.py` aceita `--nodes` por isso, e a distinção está escrita
nele: o critério da fase é sobre **quanto tempo**, e comparar **o que o motor
disse** é outra pergunta, que precisa de outro limite.

**O que ainda não foi conferido na tela.** A inspeção visual em tema claro e
escuro continua pendente desde a Fase 4.

**Sobre onde o motor mora.** A descoberta olha o `PATH`, os diretórios que os
instaladores usam em cada plataforma e `~/.chessbook/engines/`. Ela
deliberadamente **não** olha o diretório de trabalho: executar um binário achado
na pasta corrente porque ele se chama `stockfish.exe` é uma armadilha clássica,
e o caminho para um motor guardado em qualquer outro lugar é apontá-lo em
**Xadrez > Motor de Xadrez…**, que é uma vez só e fica salvo.

**Decisões que valem registro:**

- **Stockfish não é embarcado.** É GPLv3 e poderia ser, mas um conjunto de
  binários multiplataforma pesa mais que tudo o que este programa distribui
  junto, e quem quer análise de motor em geral já tem um.
- **Nada é aplicado sozinho.** O diálogo devolve o que foi ticado; nenhuma
  linha vem ticada. E a mesclagem preserva os NAGs sobre os quais o motor não
  tem opinião — o `N` de novidade, o ∆ de ideia, os símbolos de iniciativa e
  contra-jogo continuam sendo do autor.
- **A discordância de avaliação só é apontada onde o autor afirmou algo.**
  Inventar uma divergência para todo lance sem anotação enterraria o punhado
  que importa, e um lance sem anotação não faz afirmação nenhuma com que
  discordar.
- **Sem passo de Automate para análise.** Os passos de xadrez do Automate
  reprovam uma execução; a opinião de um motor é conselho, e um pipeline que
  parasse porque o Stockfish discorda de um `±` seria um pipeline desligado na
  segunda semana.
- **Mate anunciado que não é mate** é conferido sem motor nenhum e roda tenha
  ou não um instalado — é uma pergunta de regras. Está aqui e não no validador
  do livro porque é a mesma pergunta que a fase responde (a afirmação é
  verdadeira?) e um autor lê as respostas juntas.

---

## Fase 7 — Polimento, QA e distribuição · 3–4 semanas

### Tarefas

1. **Matriz de leitores completa** — 5 templates × 6 leitores × 4 modos de diagrama, documentada
2. **Acessibilidade** — `alt` em todo diagrama, descrição textual de posição, navegação por teclado, contraste em modo escuro, teste com leitor de tela
3. **Desempenho** — perfilar o build de 1.000 partidas; meta < 5 min, < 1,5 GB
4. **Documentação**
   - Guia do usuário (o Sigil tem um guia separado; seguir o padrão)
   - `chessbook/MARKUP.md` — contrato de classes CSS, para quem quiser estilizar
   - `chessbook/FONTS.md` — licenças e como adicionar fontes
   - Tutorial: "do PGN ao livro publicado em 20 minutos"
5. **Localização** — extração completa de strings, tradução PT-BR + EN como mínimo
6. **Livros de exemplo** — 3 livros completos, prontos, embarcados como amostra
7. **Instaladores** — Windows (**Inno Setup**, `installer/Sigil.iss`, já existe), macOS (.dmg assinado + notarizado), Linux (AppImage, já suportado)
8. **Conformidade legal** — revisão final de licenças (GPLv3 do Sigil + python-chess, OFL das fontes de texto, situação de cada fonte de xadrez), `About` completo, `COPYING` atualizado
9. **Beta com autores reais** — 5 autores/editores de xadrez produzindo um livro cada; corrigir o que aparecer

### Andamento

| Item | Estado |
|---|---|
| 1 Matriz de leitores | ⏳ bloqueado — exige os seis leitores instalados |
| **2 Acessibilidade** | 🔵 em andamento — metadados e teclado feitos (abaixo) |
| **3 Desempenho** | ✅ **os três alvos medidos e verdes** (abaixo) |
| **4 Documentação** | ✅ [GUIDE.md](GUIDE.md), [TUTORIAL.md](TUTORIAL.md), [MARKUP.md](MARKUP.md), [FONTS.md](FONTS.md), [LICENSES.md](LICENSES.md), [BUILD.md](BUILD.md) |
| **5 Localização** | ✅ **PT-BR 100% — 473 de 473** (2026-08-05) |
| **6 Livros de exemplo** | ✅ **três, 0 erros e 0 avisos** (abaixo) |
| **7 Instaladores** | 🔵 **compilado** (174,4 MB) e as dependências de xadrez agora vão nele; renomeação bloqueada na decisão de marca |
| **8 Conformidade legal** | ✅ [LICENSES.md](LICENSES.md) + créditos no `About` (abaixo) |
| 9 Beta com autores | ⏳ bloqueado — exige pessoas |

#### 2 — Acessibilidade · parcial, 2026-08-04

**O achado que abriu a fase: o livro não dizia nada sobre si.** Todo diagrama já
carregava a posição escrita peça a peça desde a Fase 1 — e o EPUB **não
declarava nenhum metadado de acessibilidade**. Um livro que um leitor cego pode
ler por inteiro, e que não diz isso no pacote, é um livro que esse leitor nunca
encontra: é por esses campos que o filtro de acessibilidade de um leitor, um
catálogo ou uma biblioteca procura.

Entregue: `schema:accessMode`, `accessModeSufficient`, `accessibilityFeature`,
`accessibilityHazard` e um `accessibilitySummary` **no idioma do livro** (cinco
idiomas, com queda para o inglês).

**Derivados, não afirmados.** `accessModeSufficient: textual` é a promessa de
que quem não vê consegue ler o livro todo. Ela só é emitida quando **toda**
figura de diagrama do livro carrega `alt` ou `aria-label` não vazio — e isso é
**medido varrendo a marcação que vai ser publicada**, não contado enquanto se
emite. Um renderizador que parasse de escrever `alt` continuaria incrementando
um contador; não engana uma varredura do que saiu. Quando falta descrição em
alguma, o livro declara que também é preciso enxergar, que é pior de publicar e
melhor do que uma promessa falsa. Há teste para cada metade.

O tabuleiro em modo fonte conta como descrito pelo `aria-label`, não por `alt`:
ali o tabuleiro **é** texto, e é o rótulo que impede um leitor de tela recitar
`CDDDDDDDDE`. Contar só `alt` teria declarado todo livro em modo fonte
ilegível sem visão, que é o oposto do verdadeiro.

**Validado:** as 24 combinações da matriz da Fase 3 seguem com **0 erros e 0
avisos** no epubcheck 4.2.6 com os metadados novos. O prefixo `schema:` é
reservado no EPUB 3.2 e **não** é declarado de propósito: declará-lo produz o
aviso OPF-007, e o critério da fase é zero dos dois.

**Teclado no editor.** O `BoardWidget` aceitava foco desde o primeiro dia e não
fazia nada com ele — um usuário de teclado chegava nele com Tab e ficava preso.
Agora as setas movem um cursor de casa (seguindo a **tela**, não o tabuleiro,
para que girar não inverta o significado de "direita"), Espaço pega e larga a
peça, Escape cancela, e Home/End vão a a1/h8. Duas teclas em vez de arrastar,
porque arrastar não é coisa que um teclado faça — e é também como quem tem a mão
trêmula prefere mover uma peça. O movimento passa pelas **mesmas** chamadas que
o arrasto, então legalidade e promoção são as mesmas.

Cada casa é anunciada por nome — "e4, cavalo branco", não "e4, N": um leitor que
precisa lembrar que N é cavalo está fazendo o trabalho do widget. O anúncio vai
ao mesmo tempo para a `accessibleDescription` (o que um leitor de tela lê ao
examinar o widget) e para a barra de status (o que ele lê quando algo muda) —
nenhuma das duas cobre os dois momentos sozinha. O tabuleiro, a lista de lances
e o campo FEN ganharam nome acessível; sem isso um leitor de tela anuncia "painel".

**Não conferido na tela:** o teclado do tabuleiro compila e está ligado, mas
não foi visto funcionando — a automação de interface desta sessão estava
disputando a máquina com o usuário e parei antes de estragar mais alguma coisa.
Segue pendente, junto com a inspeção em tema claro e escuro, arrastada desde a
Fase 4.

**Uma queda observada, e não é do xadrez.** Teclas destinadas a um menu caíram
no editor e partiram um `<section>` ao meio; com o XHTML malformado o Sigil caiu
com `0xc0000374` — corrupção de heap — dentro do `ntdll`, no caminho de
análise/preview do upstream. Não foi reproduzido de propósito e não toca em
código deste fork, mas fica registrado: é o tipo de falha que um livro em edição
pode provocar sem aviso.

#### 3 — Desempenho · completo, 2026-08-04

| Alvo (SPEC §7.6) | Medido | Meta | |
|---|---|---|---|
| 100 partidas, 250 diagramas | **0,98 s** | < 30 s | ✅ |
| Rebuild incremental (1 partida editada) | **0,09 s** | < 2 s | ✅ |
| 1.000 partidas | **10,6 s** | < 5 min | ✅ |
| 1.000 partidas, rebuild incremental | **0,74 s** (999/1000 reaproveitadas) | < 2 s | ✅ |
| **Memória de pico, 1.000 partidas** | **513 MB** | < 1,5 GB | ✅ |

**O alvo de memória nunca tinha sido medido, e o motivo é o interessante.**
`peak_memory_mb()` chamava `GetCurrentProcess()` pelo ctypes **sem declarar
`restype`**; o ctypes tomava o retorno como um `int` de 32 bits e truncava o
pseudo-handle de 64 bits, a chamada falhava, os contadores ficavam zerados — e
zero era lido como "esta plataforma não informa memória", que a ferramenta
tratava **pulando a linha em silêncio**. Um alvo que não é medido e não é
reclamado é indistinguível de um alvo que passa. Corrigidas as declarações, e a
ferramenta agora imprime `[ ?? ] peak memory -- not measured` em vez de calar.

**A dívida da Fase 4 está paga por medição, não por código.** `Reconstruir
Livro` apontava para o plugin com a justificativa de que "roda por minutos e a
ponte é síncrona". Medido: um livro de **mil** partidas — muito maior que
qualquer um que se escreva — constrói em 10,6 s a frio e 0,74 s com o cache
quente. A premissa era falsa, então não há thread de trabalho a construir: o
item de menu passou a **fazer** a coisa, via o plugin (que é testado, já escreve
os arquivos de volta no livro, e traz sua própria janela com saída e uma saída).
O mesmo vale para `Regerar Todos os Diagramas`, que é a mesma passagem.

#### 8 — Conformidade legal · completo, 2026-08-04

[LICENSES.md](LICENSES.md) registra o que o fork acrescenta, separando três
perguntas que se confundem com facilidade: **o que o instalador carrega**, **o
que o programa lê da máquina do usuário**, e **o que vai dentro de um livro que
o usuário publica** — a única das três em que a responsabilidade é dele, e por
isso a única em que o programa avisa em vez de decidir.

O que fica registrado e não estava em lugar nenhum: as três dependências Python
que o fork acrescenta (`chess` GPL-3.0-or-later, `numpy` BSD-3, `fonttools`
MIT), o fato de **nenhuma fonte de xadrez ser embarcada**, e o fato de o
Stockfish ser creditado **sem ser distribuído** — creditar o que não se
distribui corre o risco de ser lido como uma alegação de que se distribui, então
o texto diz qual é o caso.

O diálogo `About` ganhou o bloco de créditos correspondente. Está numa função
própria (`About::ChessCredits`) para que o diff contra o upstream nesse arquivo
continue sendo duas linhas.

**Não conferido na tela:** o `About` compila, mas a automação de interface desta
sessão não conseguiu abri-lo de forma confiável — a janela do Sigil disputava
foco com a sessão do usuário. É texto estático, mas é texto que ninguém viu.

#### 4 — Documentação · completo, 2026-08-04

| Documento | Para quem |
|---|---|
| [TUTORIAL.md](TUTORIAL.md) | "do PGN ao livro publicado em vinte minutos" — o percurso completo, com os rótulos reais dos controles |
| [GUIDE.md](GUIDE.md) | referência: cada entrada de menu, o painel, os modelos, os índices, os modos de diagrama, o motor, os relatórios, o Automate, os plugins, e um quadro de "quando algo não funciona" |
| [MARKUP.md](MARKUP.md) | o contrato congelado de classes CSS |
| [FONTS.md](FONTS.md) | fontes de xadrez, modos e licenças |
| [LICENSES.md](LICENSES.md) | o que se pode distribuir |
| [BUILD.md](BUILD.md) | compilar, e agora também extrair traduções |

Os dois novos foram escritos **a partir dos rótulos que estão no código**, não
de memória: os campos do assistente de importação, as opções do Estilo do
Livro, os nomes dos sete modelos e os três passos do Automate saíram de
`grep` sobre os fontes. Um tutorial que nomeia um botão que não existe é pior
que nenhum.

#### 5 — Localização · caminho completo, catálogo em 32%

**O caminho inteiro funciona e foi visto funcionando** (2026-08-04): `lupdate`
→ `chessbook_base.ts` → tradução → `lrelease` → `.qm` → segundo `QTranslator` →
menu em português. O menu **Xadrez** aparece como **Xadrez**, com todas as
entradas e o submenu **Análise** traduzidos.

**Catálogo próprio, e não o `base.ts` do upstream.** Mesclar as 450 strings de
xadrez no `base.ts` reescreveria os dezoito `sigil_*.ts` a cada extração — o
conflito que toda a estratégia de rebase existe para evitar. Um segundo
`QTranslator` custa doze linhas no `main.cpp`; o Qt consulta os catálogos
instalados em ordem, e uma string encontrada num ou noutro se comporta igual.

| | |
|---|---|
| Strings extraídas | **450**, em 19 contextos |
| `chessbook_pt_BR.ts` | **144 traduzidas (32%)** |
| O que está traduzido | menu Xadrez inteiro, painel de xadrez, tabuleiro (inclusive os anúncios de casa), faixa de avaliação, lista de lances, aba de PGN e todas as mensagens do `MainWindow` |
| O que falta | os diálogos: importação, estilo do livro, fontes, OCR, lote, análise de partida, configuração do motor, relatórios |

Uma tradução parcial **não é um recurso quebrado**: cada string é traduzida ou
aparece no idioma de origem, uma a uma, que é o estado normal de todo catálogo
em andamento. As restantes estão marcadas `type="unfinished"`, que é o que o Qt
Linguist mostra como pendente.

Uma armadilha do build ficou registrada em [BUILD.md](BUILD.md): no build de
desenvolvimento no Windows os `.qm` ficam em `build/src/` e **não** são copiados
para junto do executável — isso só acontece ao montar o pacote. É a mesma classe
de surpresa do núcleo Python na Fase 5, e vale saber antes de concluir que a
tradução não funciona.

#### 6 — Livros de exemplo · completo, 2026-08-04

`chessbook/tools/build_samples.py` monta os três e passa cada um pelo
epubcheck; o código de saída **é** o critério.

| Livro | Modelo | Conteúdo | epubcheck |
|---|---|---|---|
| Opening Lines | `nic-yearbook` | 11 linhas de teoria, 14 diagramas | 0 / 0 |
| Endgame Exercises | `puzzle-book` | 9 posições, 9 diagramas | 0 / 0 |
| Typography Showcase | `nic-classic` | 4 seções, todo o contrato de marcação | 0 / 0 |

**Nenhum dos três atribui uma partida a um jogador com nome.** Lances de xadrez
são fatos, mas um *score de partida* atribuído a duas pessoas é um registro
histórico, e um livro de amostra com a ordem de lances ligeiramente errada sob
nomes reais publica um registro falso. Então: aberturas são teoria, classificada
pelo núcleo e não rotulada à mão; finais são posições cujo veredicto um motor
confirmou, com o veredicto confirmado virando a legenda; a vitrine exercita a
marcação, com prosa que diz que está ali para ser composta e não para ser
acreditada.

**A razão de nada ser nomeado por uma posição histórica.** Cinco posições
escritas de memória — Lucena, Philidor, Réti, oposição, dama contra peão —
produziram **dois veredictos errados e um tabuleiro ilegal**: a "Philidor"
escrita perdia a torre de imediato, e a "dama contra peão" nem era posição
válida. Só a Réti sobreviveu. Agora cada posição é verificada antes de entrar, e
a legenda é o que o motor confirmou, na profundidade que o arquivo registra.

Uma décima posição **se auto-excluiu**: `8/8/8/8/8/k7/p7/K7 w` é afogamento, o
motor devolve a resposta terminal sem linha nenhuma, e o gerador não escreve um
exercício sem solução.

**Um defeito de layout que só apareceu montando um livro de verdade.** Os
diagramas se prendem a **lances** — e a posição de onde um estudo *parte* não
pertence a lance nenhum, então não podia ser desenhada. O livro de finais saiu
com **zero diagramas**, que num livro de exercícios é o conteúdo inteiro
faltando. O renderizador passou a receber uma FEN em vez de um lance (que é tudo
o que ele já usava), e os modelos ganharam `diagram_start_position` — ligado no
`puzzle-book`, desligado nos demais, porque uma coleção de partidas jogadas
desde o início não tem o que ganhar. `CACHE_INPUTS_VERSION` foi de 1 para 2: um
cache escrito antes devolveria o exercício sem o diagrama.

As 24 combinações da matriz da Fase 3 seguem em **0 erros e 0 avisos** depois da
mudança.

#### 7 — Instaladores · parcial, 2026-08-04

**Primeiro, uma correção deste documento.** A tarefa dizia "Windows (NSIS, já
existe em `installer/`)". Não é NSIS: é **Inno Setup**, `installer/Sigil.iss`,
gerado pelo CMake por substituição de variáveis. Uma tarefa que nomeia a
ferramenta errada é uma estimativa feita sem abrir o diretório.

**Entregue: `.pgn` no instalador.** Ele associava `.epub`, `.htm`, `.html` e
`.xhtml` — e não a extensão que este fork existe para abrir. Agora:

- **"Abrir com"** sempre, para `.pgn`. Isso só põe o programa na lista do
  botão direito; não toma a extensão de ninguém.
- **Associação opcional**, como componente marcável ao lado de EPUB, com
  ProgId próprio. **Desmarcada por padrão**: quem edita PGN neste programa quase
  certamente tem um programa de xadrez que quer a extensão, e tomá-la sem
  perguntar é como um editor faz um inimigo na primeira execução.

**~~Não compilado.~~ Compilado em 2026-08-05.** A afirmação de que o Inno Setup
não estava instalado nesta máquina estava errada — ele está em
`%LOCALAPPDATA%\Programs\Inno Setup 6`. O compilador leu o script inteiro,
incluindo os acréscimos de PGN em `[Components]` e `[Registry]`, e produziu
`Sigil-2.8.1-Windows-x64-Setup.exe` (174,4 MB).

Compilar foi o que revelou que o instalador **não levava as dependências
Python do xadrez** — ver
[O instalador não levava o xadrez](#o-instalador-não-levava-o-xadrez). Isso é o
argumento contra ressalvas do tipo "conferido estruturalmente": a checagem
estrutural anterior estava certa sobre o que examinou, e o que faltava não
estava no arquivo que ela examinou.

Segue pendente **instalar de verdade**, numa máquina limpa: um instalador que
compila e contém os arquivos certos ainda não provou que instala.

**Bloqueado: o resto.** Renomear o produto, trocar o ícone e o versionamento
depende da **decisão de nome e marca**, que a tabela de decisões deste
documento marca como pré-requisito da Fase 0 e que segue em aberto. Enquanto o
programa se chamar Sigil no instalador, no `About` e no executável, não há
instalador do fork a montar — há o instalador do Sigil com xadrez dentro. Essa
decisão é do produto, não da engenharia.

### Salvar o livro como HTML e como PDF · 2026-08-04

Pedido de uso, fora do roadmap. **Xadrez > Salvar Livro Como** com três saídas:
um arquivo HTML único e autocontido, uma pasta de HTML sem o empacotamento
EPUB, e um PDF.

**Um montador, dois formatos.** O PDF é impresso do mesmo documento que o HTML
salva, pelo motor de navegador que o Preview já usa. A alternativa — um segundo
motor de diagramação para impressão — é como um projeto acaba com um PDF cujas
variantes são romanas e um EPUB cujas variantes são itálicas, e ninguém consegue
dizer qual dos dois é o livro.

**Não é PDF para gráfica.** A §13 do SPEC põe PDF/X e CMYK fora de escopo da 1.0
e isso não muda: RGB, sem sangria, sem marcas de corte, sem perfil de cor. É um
PDF para ler na tela e imprimir em casa.

**Verificado no livro do usuário:** *The Sicilian Dragon Move by Move*, 99
partidas, 491 diagramas → **410 páginas de PDF**, 25,6 MB.

**Dois defeitos encontrados medindo, e os dois eram meus.**

1. **`data:` URI é trinta vezes mais lento para paginar.** A primeira versão
   imprimia o PDF a partir do arquivo único, com as 491 imagens embutidas em
   base64. Medido: **mais de dez minutos**. O mesmo livro com as imagens como
   arquivos ao lado do documento: **18 segundos**. Uma `data:` URI é decodificada
   em linha enquanto o documento é analisado, e meio milhar delas transforma uma
   análise em meio milhar. Agora o PDF sai de um "printable bundle" — o mesmo
   documento, imagens ao lado, numa pasta temporária que se limpa sozinha. O
   arquivo único continua sendo o certo para **salvar**; era o errado para
   entregar a um motor de layout.

   Esse defeito tinha uma consequência pior que a lentidão: o tempo limite do
   exportador era de **120 s**, então o botão do programa teria **falhado** num
   livro desse tamanho, dizendo que não conseguiu. Passou a 300 s, e agora é
   folga sobre 18 s em vez de metade do necessário.

2. **Um livro sem ordem de leitura salvava uma página em branco.** Um livro cuja
   spine não resolve monta um documento HTML **válido e vazio** — cabeçalho,
   título, nada dentro. O C++ testava só se a string estava vazia e teria
   gravado esse arquivo chamando de sucesso. O montador passou a reportar
   quantas seções achou, e a exportação recusa em zero.

**Uma decisão do usuário, registrada.** Um livro no formato "Move by Move" põe
página e meia de prosa e sub-linhas dentro de uma variante só; o resultado é um
parágrafo de 3.308 caracteres com 95 lances dentro. Perguntado se o compositor
deveria quebrar variantes longas, o usuário escolheu **manter fiel ao PGN por
enquanto**. Fica anotado como opção não construída, não como esquecimento.

### Critério de aceite 1.0

| Critério | Estado |
|---|---|
| Todos os critérios das Fases 0–6 mantidos verdes | ✅ **963 testes**, matriz de **28 combinações** em 0/0 |
| **Zero erro de epubcheck nos 3 livros de exemplo** | ✅ **0 erros e 0 avisos nos três** |
| 5 beta testers produziram um livro completo | ⏳ bloqueado — exige pessoas |
| Instaladores funcionam em instalação limpa nas 3 plataformas | ⏳ não iniciado |

### Oitavo modelo — `tiered`, "Tiered Variations" · 2026-08-04

Pedido de uso real: linha principal em negrito, comentário em fonte normal,
variante em itálico, subvariante em itálico e azul. O contrato de marcação foi
congelado na Fase 3 exatamente para que isso fosse CSS e não código — e foi:
seis regras. Mas colar seis regras em cada livro é trabalho que o produto pode
fazer uma vez, então virou modelo. Aparece sozinho em **Estilo do Livro**: a
lista é perguntada ao núcleo, nunca reescrita em C++.

**O azul não é claro, e é de propósito.** Medido contra branco, `#7EC8E3` — o
azul que se quer dizer com "azul claro" — dá contraste **1,87**, e `#4A90D9` dá
**3,34**; a WCAG AA pede 4,5 para texto desse tamanho. `#2E6DA4` dá **5,47** e
ainda lê como azul. Num e-reader com brilho baixo essa diferença é a linha ser
legível ou não. E a profundidade nunca é carregada **só** pela cor: o itálico
está lá também, para quem não distingue a cor e para quem lê num modo que
sobrescreve a cor do texto. Há teste para as duas coisas.

Uma armadilha que o teste também fixa: `.cb-movenum` herda o peso da linha
principal, então `12.` sai em **negrito** no meio de uma variante em itálico se
ninguém desfizer.

A matriz de validação subiu para **25 combinações**, todas em 0 erros e 0
avisos — ela enumera os modelos, então o novo entrou sozinho.

### Um livro inteiro que lia como zero partidas

Encontrado testando o arquivo que o usuário pediu: *The Sicilian Dragon Move by
Move* (Everyman, 880 KB, 99 partidas). Ele parseava para **zero partidas**, com
490 avisos sobre tokens que eram os seus próprios cabeçalhos. O original em
inglês fazia o mesmo.

As quebras de linha são **`\r` sozinho** — o padrão Mac clássico, que software
de xadrez ainda escreve: 5.000 deles e nem um `\n`. E `bytes.decode` **não**
traduz quebra de linha; universal newlines é propriedade de arquivo em modo
texto, não da decodificação. O arquivo chegava ao parser como uma linha só, e
PGN é um formato orientado a linha: a linha em branco entre os pares de tag e o
movetext é estrutural.

A normalização ficou em `parse_pgn_text`, e não só onde bytes são decodificados.
Quase nenhum chamador toca em bytes — o aplicativo lê o arquivo com o Qt e passa
o texto pela ponte. Corrigir só `read_pgn_bytes` deixaria os testes verdes e o
programa quebrado, que é a metade errada de consertar.

Depois disso sobraram **7 avisos**, todos da linha `% BOOKTITLE = The Sicilian
Dragon Move By Move`. Um `%` na primeira coluna é o **mecanismo de escape** que
o padrão PGN reserva, e a varredura não o conhecia: reportava as sete palavras
do título como sete lances descartados. Agora a linha de escape é retirada antes
da varredura — e só na primeira coluna, porque um `%` no meio do movetext
continua sendo algo a reportar.

**Resultado:** de 0 para **99 partidas, 6.426 lances, 926 comentários,
profundidade 5, zero avisos** — idêntico nos três arquivos (o `-BR` pedido, o
original em inglês e uma segunda tradução). Parse em 2,4 s, livro montado em
1,3 s com 491 diagramas, EPUB de 1,9 MB, epubcheck limpo.

Vale notar o que isto diz do levantamento dos 492 pares: aquele varredura rodou
**antes** desta correção, então todo par cujos dois arquivos usam `\r` foi
comparado como "0 partidas contra 0 partidas". Os números de arquivos
danificados são um piso, não um total.

### Trinta diagramas que um autor pediu e nunca foram desenhados

Encontrado montando uma demonstração a partir de um livro anotado de verdade —
103 partidas, 953 comentários — que o usuário tinha em disco. O arquivo trazia
**30 avisos**, todos `pgn.diagram_before_first_move`, e o texto do aviso era:
"pede um diagrama antes do primeiro lance; **ele será colocado na posição
inicial**".

Não era. O parser detectava o `{[#]}` na abertura da partida, avisava, e
**descartava o pedido**: nada o guardava, porque um diagrama só sabia se
prender a um lance. A promessa do aviso nunca foi cumprida, em nenhuma versão.

Agora o pedido vive em `Game.start_diagram`, o compositor o desenha, e o aviso
sumiu porque não há mais nada a avisar. Um `{[#]}` explícito **vence o modelo**:
um livro que diz "imprima esta posição" quer dizer isso no design em que for
composto, não só no `puzzle-book`. E `game_to_pgn` escreve o marcador de volta —
sem isso, cada ida e volta pelo PGN apagava a instrução do autor.

O mesmo arquivo passou de 30 avisos para **zero**, e as 30 partidas passaram a
ter o diagrama que pediam.

### Nono modelo — `flowing`, "Flowing Analysis" · 2026-08-04

Segundo pedido de uso real, e este **não era CSS**: comentário, variante e
subvariante correndo no mesmo parágrafo, como o PGN os escreve; e só a
**segunda** variante do mesmo lance abrindo parágrafo novo.

O compositor quebrava parágrafo em cada comentário e em cada variante, e uma
partida muito anotada saía como uma coluna de linhas soltas. Medido num livro
real (Milner-Barry, 8 partidas): **751 parágrafos de lances contra 145**.

Implementado como `TypesetOptions.run_in_prose` e um segundo caminho de
composição, `_render_line_run_in`, e **não** como um sinalizador enfiado no
existente: os dois decidem o oposto em cada ponto onde algo interrompe, e uma
função fazendo as duas coisas seria uma corrente de `if run_in` que nenhum
leitor acompanha.

Três decisões que valem registro:

- **O diagrama sempre quebra o parágrafo.** Uma figura é bloco em HTML e
  nenhuma opção muda isso.
- **A segunda variante abre parágrafo.** É onde a prosa corrida para de
  ajudar: duas linhas respondendo à mesma pergunta, enfiadas na mesma frase,
  não se distinguem durante a leitura.
- **O parêntese de abertura gruda no lance seguinte.** Os tokens são unidos por
  espaço, então um parêntese acrescentado sozinho sai como `( 2…Nf6`, que não é
  como ninguém compõe uma variante.

**O teste de contrato pegou a classe nova, e o teste é que estava errado.** A
classe `cb-run-in` — que existe para uma folha de estilo distinguir um
comentário corrido (um `span`) de um em bloco (um `p`) — fez falhar
`test_every_template_uses_the_same_vocabulary_of_classes`. Só que o contrato
escrito em [MARKUP.md](MARKUP.md#changing-this) diz, com essas palavras, que
**acrescentar** uma classe é seguro e que renomear ou remover não é; o teste
usava a saída do `nic-classic` como referência e proibia as duas coisas. Foi
reescrito contra o vocabulário **documentado**, que agora é uma lista explícita
no teste: acrescentar uma classe custa editar o contrato e a lista, que é a
deliberação que o congelamento quer, e um erro de digitação continua falhando.
Um segundo teste passou a cobrir a metade que importa mais — nenhum modelo
renomeia o que outro usa.

A matriz de validação está em **26 combinações**, todas em 0 erros e 0 avisos.

### Dois achados encontrados ao responder a esse pedido

1. **PGN com CRLF produzia avisos falsos em massa.** A varredura que existe para
   avisar "um lance foi descartado" tira os pares de tag antes de varrer, e o
   regex terminava em `$`: em modo multilinha o `$` casa antes de um `\n` mas
   **não** antes de um `\r`. Num arquivo CRLF — que é o que quase todo programa
   de xadrez do Windows escreve — nenhum cabeçalho era removido, todos caíam na
   varredura, e uma importação limpa reportava **27 avisos** dizendo que
   `[Event` e `"?"]` não são lances. A checagem que existe para notar um lance
   **faltando** estava gritando lobo em metade dos arquivos que via. Dois testes:
   um para o falso alarme, outro garantindo que o alarme verdadeiro continua
   tocando num arquivo CRLF.

2. **A seção de aninhamento da vitrine não aninhava.** `1.e4 c5 (1...e5 (1...e6
   …))` são variantes **irmãs** — todas alternativas ao mesmo lance, todas de
   primeiro nível. Para aninhar, o parêntese tem de abrir *dentro* da linha
   anterior. A amostra que existia para mostrar o ciclo de delimitadores
   mostrava um nível só; agora produz `cb-depth-1`, `-2` e `-3` de verdade, que
   é justamente o que o modelo novo precisa para ser visível.

### Um achado da tabela ECO — e a correção do próprio achado

`1.Nf3 Nf6 2.c4 e6 3.Nc3 Bb4` é classificado como **A05, "King's Indian
Attack"**, quando o código que um livro imprimiria é A17.

**A primeira explicação que escrevi aqui estava errada.** Dizia que a tabela
tinha 151 das ~500 entradas e que A17 faltava. Verificado: a tabela tem os
**500 códigos**, A00–E99, cem por volume, e **A17 está nela**. O erro veio de
ler as entradas com `getattr(item, "code")` quando elas são tuplas — o
`getattr` devolvia vazio e a busca não achava nada. Um teste que pergunta
errado responde qualquer coisa.

A causa real é outra e é mais interessante. A linha de A17 na tabela é
`c4 Nf6 Nc3 e6` — **sem Nf3**. A posição depois de `1.Nf3 Nf6 2.c4 e6 3.Nc3`
tem cavalos em f3 *e* c3; a de A17 só tem c3. São posições genuinamente
diferentes, e este classificador casa **por posição**, de propósito — é o que
faz um Nimzo-Índia alcançado por 1.Nf3 classificar como E21 igual ao alcançado
por 1.d4.

O ECO de verdade não classifica por posição: classifica por **faixas de
sequência de lances**, e é por isso que ele chama esse move order de A17 sem se
importar com o cavalo a mais. As duas regras discordam aqui, e a nossa cai no
ancestral mais profundo que casou — A05, cujo *nome* não é uma versão menos
precisa do certo, é outra abertura.

Fica registrado como limitação conhecida, não como bug a corrigir às pressas:
casar por posição é o que faz transposições funcionarem, e trocar isso por
faixas de sequência quebraria o caso que a Fase 3 construiu de propósito. O que
**é** corrigível é não imprimir um nome quando só o ancestral casou.
A linha saiu do livro de amostra.

---

## Rodada de fechamento das Fases 0–6 · 2026-08-05

Uma passagem sobre tudo o que as Fases 0 a 6 tinham deixado em aberto. Estado
final: **963 testes** verdes, **28 combinações** de epubcheck em 0 erros e 0
avisos, os **3 livros de amostra** em 0/0, catálogo PT-BR em 100%, e um
instalador Windows que carrega o núcleo de xadrez.

| Pendência | De onde vinha | Como fechou |
|---|---|---|
| Subsetting abaixo de 70% | Fase 2 | A meta era inatingível. Medida, provada, retirada |
| Figurina por glifo de fonte | Fase 2 | Entregue |
| Strings extraídas para `.ts` | Fase 4 | 466 strings, 20 contextos |
| Diagrama visível num leitor | Fases 1, 2, 3 | Calibre ✅; os outros leitores não foram instalados |
| Tema claro e escuro | Fases 4, 5, 6 | Janela principal ✅; diálogos não |

### A meta de 70% de subsetting não existia

Ela nunca foi alcançável, e o número que a fase registrou contra ela media a
coisa errada. Fontes viajam **deflacionadas dentro do zip do EPUB**, e tanto os
36–67% registrados quanto a meta comparavam arquivos crus em disco — que é um
tamanho que nenhum leitor baixa.

`chessbook/tools/font_benchmark.py` mede como o livro entrega, os dois lados
comprimidos. O resultado é **32–67%, 52% típico**. E, mais importante, a
ferramenta responde à pergunta que a meta implicava: subsetindo até os **26
caracteres de casa**, sem moldura, menos do que qualquer diagrama real usa, o
teto é **68,7%**. Nenhuma seleção de caracteres chega a 70%.

A razão é estrutural. Uma fonte de texto guarda sessenta glifos de três mil; uma
fonte de xadrez guarda quarenta de cem — **e os quarenta guardados são os
glifos de tabuleiro, que carregam quase todo o peso de contorno**, enquanto os
descartados são letras ASCII, que são baratas. Os 70–90% que se cita para
subsetting são de fonte de texto e não transferem.

**WOFF foi construído e rejeitado por medição.** É um sfnt comprimido com zlib,
então dentro do zip do próprio EPUB não tem o que dar e ainda paga o invólucro:
**3% pior** que deixar o contêiner comprimir a fonte simples. O ganho aparente
de 78,5% que ele mostra some quando se compara o que de fato é entregue.

O que rendeu bytes de verdade foi **descartar o hinting**: até doze pontos nas
fontes que o carregam, e os contornos saem byte a byte idênticos — há teste
para cada caractere de cada perfil.

### Dois defeitos que a medição encontrou e a revisão não encontraria

1. **Duas das dezessete fontes derrubavam a construção do livro.** Chess
   Millennia-D e -L carregam uma subtabela cmap Windows malformada ao lado de
   uma Macintosh sã. O fontTools decodifica o mapa de caracteres como unidade,
   então **uma** subtabela quebrada custava o mapa inteiro, e `subset_font`
   levantava `AttributeError` — passando longe do `ValueError` que o chamador
   captura, e levando junto o build do livro em vez de custar àqueles diagramas
   a sua fonte. Agora cada subtabela é decodificada por si e a quebrada é
   pulada. As duas fontes passaram a funcionar.

2. **O marcador de lado a jogar era desenhado duas vezes.** O SVG desenhava o
   seu ao lado do tabuleiro e o compositor desenhava outro na legenda, os dois
   ligados por padrão: **todo diagrama de todo livro em SVG** saía com a marca
   em dobro. Nada na construção podia ver isso — a marcação é válida, o
   epubcheck passa, e os dois marcadores moram em arquivos diferentes. Só
   apareceu abrindo o livro num leitor. Sobreviveu o da legenda, que é o único
   que serve aos três modos de diagrama: um tabuleiro por fonte é texto e não
   tem figura onde pôr um marcador dentro.

### Figurina por glifo de fonte — e por que a letra fica

O item 8 da Fase 2, o único que a fase deixou fora do escopo entregue.

O caminho óbvio é pôr o caractere de cavalo da fonte no texto, e ele destrói o
livro: o que desenha um cavalo na Chess Merida é um `n` minúsculo, então o
documento passa a ler `nf3` — buscar `Nf3` não acha nada, copiar uma linha cola
lixo, e um leitor de tela diz "ene efe três". Um livro não é só a sua
renderização.

Então **a letra fica e a fonte é que se move**: um segundo subset de seis
glifos (~3,5 KB) tem o cmap reendereçado para que `N` alcance o cavalo. Tudo
que lê o documento como texto continua vendo `Nf3`; só o renderizador vê um
cavalo.

O subset é construído **por idioma de notação**, porque as letras colidem: `R`
é torre em inglês e rei em português. O russo e o holandês perdem uma peça cada
— o russo escreve o rei `Кр`, dois caracteres, que não cabem numa entrada de
cmap, e o holandês não tem letra para o peão — e essas peças ficam como letra.

Um buraco que isso abriu e foi tapado: a fonte figurina é **o mesmo tipo
viajando no mesmo livro**, então levanta a mesma pergunta de licença que a de
diagrama. A checagem casava o nome da família literalmente e deixava
"Chess Merida Figurine" passar calada.

### O que os leitores mostraram

Montadas 28 combinações (9 templates × 3 modos, mais a figurina por fonte) e
abertas no Calibre. Diagramas SVG, diagramas por fonte, o modo híbrido e a
figurina por fonte **renderizam todos corretamente**.

**Uma hipótese minha que estava errada, e vale registrar por quê.** O diagrama
por fonte apareceu em branco na primeira captura, e eu diagnostiquei que o
`max-width` do template estrangulava um tabuleiro que é texto e não encolhe.
Construí a correção, e continuou em branco — porque a causa era **paginação**:
numa janela estreita o diagrama não cabia na página e o Calibre o empurrava
inteiro para a seguinte, e eu estava olhando a página anterior. Maximizada a
janela, o tabuleiro está lá e sempre esteve. Um probe com a marcação exata do
livro é que separou as duas explicações; a captura sozinha não separava.

As duas mudanças que saíram daquele diagnóstico errado ficaram, por um motivo
diferente do que me levou a elas: o tabuleiro por fonte era dimensionado em
`em` — pelo tamanho de texto do leitor — enquanto o SVG da mesma posição era
dimensionado em milímetros. Os dois nunca tiveram o mesmo tamanho, que é o que
o critério "diagrama por fonte idêntico ao SVG" pede. Agora o tabuleiro é
dimensionado pelo mesmo alvo em mm do template, e o limite de largura do
template passou a valer para a imagem em vez da figura inteira, que é onde ele
sempre pertenceu.

### O crash do upstream, reproduzido

A Fase 7 registrou uma queda com `0xc0000374` — corrupção de heap — dentro do
`ntdll`, provocada por teclas destinadas a um menu que caíram no editor, e
anotou que **não foi reproduzida de propósito**. Aconteceu de novo, com a mesma
assinatura (`Sigil.exe` 2.8.1.0, `ntdll.dll`, exceção `0xc0000374`), pelo mesmo
caminho: automação de teclado cujas teclas foram parar no `CodeViewEditor`.

Não é código deste fork, mas agora são duas ocorrências e o gatilho está
identificado: **teclas soltas no editor de código**. Há dump em
`%LOCALAPPDATA%\CrashDumps`.

É também a razão de os diálogos de xadrez continuarem sem inspeção visual.
Abri-los exige dirigir menus, dirigir menus por teclado derrubou o programa, e
dirigir por coordenadas não funcionou nesta máquina: a tela tem escala de 175%
e o Sigil é virtualizado pelo Windows, então o que a UI Automation informa e o
que o mouse recebe estão em espaços diferentes. **A janela principal foi
conferida nos dois temas** — cromo escuro, realce de sintaxe legível, menu
Xadrez traduzido — e o tema do sistema foi devolvido ao valor original.

### O instalador não levava o xadrez

O Inno Setup **está** instalado nesta máquina — a nota da Fase 7 dizendo o
contrário estava errada. Compilado, o instalador saiu:
`Sigil-2.8.1-Windows-x64-Setup.exe`. E foi montá-lo que revelou o defeito mais
sério desta rodada.

**O instalador não continha `chess`, `numpy` nem `fontTools`.** Uma instalação
limpa entregaria um programa cujo núcleo de xadrez não importa: todo recurso
deste fork morreria num `ImportError` na primeira chamada.

A causa são **duas listas que ninguém conciliou**.
[winreqs.txt](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/Resource_Files/python_pkg/winreqs.txt) é o que o `pip`
instala no ambiente de build;
[windows_python_gather6.py:26](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/Resource_Files/python_pkg/windows_python_gather6.py#L26)
tem uma lista **fixa e separada** do que de fato entra no pacote. A Fase 0
acrescentou as três dependências à primeira e não à segunda.

E isso não aparece desenvolvendo, o que é o ponto: o build de desenvolvimento
roda sobre o Python **do sistema**, onde as três estão instaladas. O programa
funciona na máquina de quem o escreve e falha na de quem o instala — a forma
de defeito que nenhum teste desta suíte pode ver, porque a suíte também roda
no Python do sistema.

**Um segundo defeito escondido atrás do primeiro.** Com as três acrescentadas,
o `numpy` ainda não importava:

```
TypeError: argument docstring of add_docstring should be a str
```

O empacotador compila tudo com `optimize=2`, que **remove os doc strings**, e o
`_core` do numpy chama `add_docstring` durante o import. O upstream já conhece
essa armadilha — há uma função `patch_pillow_init` que edita o fonte do Pillow
exatamente por isso — mas remendar o fonte não escala para o numpy, onde os doc
strings sustentam o pacote inteiro. Os pacotes que precisam deles passaram a ser
compilados com `optimize=0`; o resto da árvore continua compilado como o
upstream compila.

`numpy.libs`, onde mora o BLAS compilado, precisou entrar como diretório
próprio. Sem ele o numpy importa e quebra na primeira operação com array. O
upstream já fazia isso com `pillow.libs` no empacotador do Linux.

**Verificado no interpretador empacotado**, não no de desenvolvimento:

| | |
|---|---|
| `import chess` | 1.11.2 |
| `import numpy` + aritmética real | 2.3.4, e `mean([1.5, 2.5]) == 2.0` |
| `import fontTools` | 4.62.1 |
| `sigil_chess` renderiza SVG | 6.509 bytes |
| Subsetting de fonte | 17.788 bytes |
| `vision.detect_fen` | lê um tabuleiro |
| `bridge.diagnostics()` | reporta as três presentes — é o que o app mostra |

**macOS e Linux tinham a mesma lista incompleta** e foram corrigidos junto. O
empacotador do Linux compila com `optimize=2` como o do Windows e recebeu a
mesma exceção; o do macOS usa `optimize=-1`, que preserva doc strings, e só
precisou da lista.

### O que as dependências de xadrez custam

A medida que a Fase 0 pedia e que nunca foi feita, agora que há dois
instaladores para comparar:

| | Tamanho |
|---|---|
| Sem `chess`, `numpy`, `fontTools` | 160,4 MB |
| Com as três | **174,4 MB** |
| **Custo** | **13 MB, 9%** |

Descomprimidas elas ocupam ~76 MB (`numpy` 36 + `numpy.libs` 21 + `fontTools`
17 + `chess` 1,6), então o instalador as comprime a cerca de um sexto. O risco
registrado no SPEC — "`numpy` (~20 MB) infla o instalador em 3 plataformas" —
é real mas menor do que parecia: 9% sobre uma base que já tem Qt e WebEngine.

A linha "sem as três" não é o Sigil upstream: é **este fork** menos as três
dependências pip. O C++ de xadrez, o `sigil_chess` e o catálogo `.qm` estão nos
dois lados.

### O painel de amostra do Estilo do Livro mostrava a tipografia errada

Encontrado abrindo o diálogo. O painel **Sample page** existe para mostrar como
a tipografia do modelo se comporta — onde uma linha de lances quebra, como uma
variante aninha, como a figurina se assenta entre letras. Ele estava espremido
numa coluna de poucos centímetros, partindo palavras no meio ("Annotat/ed",
"Openin/g,").

O dano não é estético. Um painel que existe para demonstrar quebra de linha e
que quebra tudo está mostrando uma tipografia que o livro **não vai ter**, e um
usuário lê isso como decisão do modelo.

A causa é uma armadilha comum do `QSplitter`:
[BookStyleDesigner.cpp:117](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/Chess/BookStyleDesigner.cpp#L117) define
`setStretchFactor(3, 2)` esperando uma divisão de 3 para 2, mas fator de
esticamento **só distribui o espaço que sobra** depois de cada lado receber seu
tamanho natural — e o formulário de ajustes, com quatro caixas de grupo de
combos, pede quase tudo. Corrigido com uma largura mínima para a amostra e uma
divisão inicial explícita.

### Auditoria adversarial · 2026-08-05

Três lentes independentes varreram o layout, o renderizador e o contrato de
marcação procurando defeitos da classe do marcador em dobro: **32 achados**,
cada um entregue a um agente cuja tarefa era refutá-lo lendo o código.
**11 caíram** — leituras invertidas do MARKUP.md, comportamento deliberado e
testado tomado por defeito, consequências que dependiam de opções que ninguém
usa. **21 sobreviveram.** Os que valiam mudança de produto foram corrigidos.

**Três deles eram consequência de mudanças desta mesma sessão**, o que é o
argumento a favor de auditar depois de mexer e não antes:

- **O validador reprovava todo lance de peça** de um livro em português ou no
  visual Informator. Ele reconstruía o SAN inglês trocando figurinas Unicode
  por letras — e a figurina por fonte que acabou de ser construída deixa a
  letra no texto. Um livro em português abriria com centenas de erros falsos,
  que é literalmente o que o comentário do próprio arquivo chama de "como um
  validador é desligado". Agora ele lê `data-piece`, que é o dado autoritativo
  e existe nos dois modos, e cai para um mapa de letras derivado das tabelas de
  idioma — **só das letras que não colidem**: `C` é cavalo em cinco idiomas e
  nada em inglês, mas `R` é torre em inglês e rei em português, e adivinhar
  seria pior que não tentar.
- **A largura do tabuleiro por fonte** dividia o alvo em milímetros por dez
  colunas sempre. Sem moldura são oito, e o tabuleiro saía um quinto menor —
  num livro híbrido, 36 mm para quem carrega a fonte e 45 mm para quem cai no
  SVG, que é o oposto de "idêntico ao SVG".
- **A auditoria de acessibilidade virou constante.** A varredura procurava
  `alt` ou `aria-label` na figura inteira, e a legenda carrega o
  `aria-label="White to move"` do marcador — então toda figura contava como
  descrita, e `accessModeSufficient: textual` deixou de ser medido. A docstring
  que dizia "não engana uma varredura do que saiu" tinha parado de ser verdade.
  Agora a legenda é retirada antes do teste.

**O achado mais grave não era meu, e sim de sempre.** No modo híbrido o bloco
`@supports` que esconde o SVG era emitido **mesmo quando nenhuma `@font-face`
tinha sido escrita** — com o embutimento desligado, com a fonte não instalada
na máquina de build, ou com o subset falhando. O livro escondia o SVG correto
em favor de um tabuleiro cuja fonte ele nunca embarcou, e os diagramas saíam
como `4t+vWlVmT5`. Reproduzido. A metade que esconde o tabuleiro de texto
continua sempre presente (sem ela os dois diagramas se empilham); a metade que
o revela agora exige que haja fonte.

**E sobre a cascata em si.** A investigação confirmou o que este documento
suspeitava: **não existe técnica somente-CSS que detecte uma `@font-face` que
falhou.** `@supports` pergunta se o motor entende uma declaração, nunca se uma
fonte carregou; `unicode-range`, `local()`, `size-adjust`, `font-format()` e
consultas de container foram avaliadas uma a uma e nenhuma responde a pergunta
— a única resposta é `document.fonts.check`, que é JavaScript e que um EPUB não
pode exigir. O `@supports` fica, então, como o que é: um indicador de "motor
razoavelmente moderno", agora escrito assim no código em vez de chamado de
fallback. O CSS que o SPEC §5.6 especifica nunca funcionou e não é o que foi
construído.

**Sete outros defeitos corrigidos**, todos invisíveis para testes e epubcheck:

| O que saía errado na página | Onde |
|---|---|
| O tamanho de diagrama escolhido não chegava à página — nove templates fixavam os próprios milímetros | `templates.py` → agora escrito pelo builder |
| Em todo índice o primeiro número colava no nome: `Carlsen, Magnus1 2`, e `1-01` no índice de partidas | `.cb-index-refs` |
| Cabeçalho de grupo de índice idêntico a uma entrada | `.cb-index-heading` |
| O `tournament-bulletin` escondia a legenda — e com ela o único marcador de lado a jogar | `.cb-diagram-caption` |
| Rating colado no nome nos três templates que desfazem o `float` | `.cb-elo` |
| A peça de promoção nunca virava figurina: `a8=Q` ao lado de `♘f3` na mesma linha | `typeset.py` |
| Promoção lida como o lance da peça pelo validador — `a8=Q` viraria `Q8=Q` | `validate.py` |

O último desses foi introduzido **ao corrigir o penúltimo**: marcar a peça de
promoção deu a `a8=Q` um `cb-piece` que não é o da peça que moveu. A regex do
validador passou a ser ancorada no início do lance. Fica registrado porque é a
forma como uma correção vira um defeito, e a única razão de ter sido pego foi
escrever o teste antes de rodar a suíte.

### Dirigir a interface, finalmente

A automação que derrubou o programa e clicava três menus ao lado tinha **uma**
causa: esta tela roda a 175% e o Sigil é virtualizado pelo Windows, então a UI
Automation, o `GetWindowRect` e o `SetCursorPos` discordam sobre o que "x=831"
significa. Nem declarar consciência de DPI resolve — muda de erro.

O que funciona é `mouse_event` com `MOUSEEVENTF_ABSOLUTE`, cujas coordenadas
são normalizadas de 0 a 65535 sobre a área de trabalho: o único espaço em que
todos os modos de DPI concordam. Uma captura da tela inteira dá a fração, a
fração dá o clique, e nenhum pixel precisa ser traduzido entre espaços.
`chessbook/tools/` não é o lugar disso — os scripts ficaram no scratchpad —,
mas o método fica registrado, porque foi o que custou.

Com isso o **Estilo do Livro** foi aberto, conferido e corrigido duas vezes
(o painel de amostra estrangulado, e o ícone de imagem quebrada que ele passou
a mostrar depois de ficar largo o bastante para ser visto). O menu **Xadrez**
está inteiro em português, e o checkbox da figurina por fonte aparece e se
habilita com o da figurina, como projetado.

### Catálogo PT-BR completo

De **146 para 473 traduções — 100%**, zero pendentes. Os quatorze contextos que
faltavam (importação, estilo do livro, fontes, OCR, lote, análise de partida,
motor, relatórios, exportação) foram traduzidos com o vocabulário de xadrez
brasileiro e conferidos contra o uso real de cada string no código.

Duas armadilhas do formato apareceram ao compilar, e as duas são silenciosas
no editor: uma mensagem `numerus="yes"` precisa de `<numerusform>` e recusa
texto simples — o `lrelease` **falha**, não avisa —, e a pluralização
mecânica do português erra onde a regra é irregular (`disponíveleis` por
`disponíveis`, `posiçãoões` por `posições`). Corrigidas à mão; o `.qm` gera
473 de 473.

### O que segue aberto nas Fases 0–6

| Item | Por quê |
|---|---|
| Apple Books | Só existe no macOS. **Infactível** nesta máquina, não pendente |
| Thorium, Kobo, Kindle Previewer | Não instalados, por opção |
| Fallback sem `@font-face` | Depende do Kindle Previewer, o único leitor da matriz que não o suporta |
| Diálogos de xadrez em claro e escuro | **Destravado.** Ver abaixo — falta percorrer os demais diálogos |

---

## Arquivos existentes que serão modificados

Manter esta lista curta é o que torna o rebase contra o upstream viável.

| Arquivo | Mudança | Fase |
|---|---|---|
| [CMakeLists.txt](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/CMakeLists.txt) | Novos fontes, versão, nome | 0 |
| [src/CMakeLists.txt](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/CMakeLists.txt) | `src/Chess/`, novos diálogos | 0, 6 |
| [src/Misc/MediaTypes.cpp](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/Misc/MediaTypes.cpp) | `pgn`/`fen`/`epd`, grupo `Chess` | 0 |
| [src/Resource_Files/python_pkg/winreqs.txt](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/Resource_Files/python_pkg/winreqs.txt) | `chess`, `numpy`, `fonttools` | 0 |
| [src/Importers/ImporterFactory.{h,cpp}](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/Importers/ImporterFactory.cpp) | Despacho de `.pgn` | 4 |
| [src/Importers/ImportEPUB.h](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/Importers/ImportEPUB.h) | `private:` → `protected:`, `ExtractContainer` virtual | 4 |
| [src/MainUI/MainWindow.{h,cpp}](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/MainUI/MainWindow.cpp) | Menu Xadrez, dock, ações, passos de Automate | 0, 4, 5, 6 |
| [src/MainUI/OPFModel.{h,cpp}](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/MainUI/OPFModel.cpp) | Pasta `Chess` | 4 |
| [src/MainUI/PreviewWindow.{h,cpp}](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/MainUI/PreviewWindow.cpp) | Esquema `chessbook:` | 4 |
| [src/Dialogs/Reports.{h,cpp}](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/Dialogs/Reports.cpp) | Aba de relatório de xadrez | 4 |
| [src/Dialogs/AutomateEditor.cpp](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/Dialogs/AutomateEditor.cpp) | Passos de xadrez no seletor | 4 |
| [src/Dialogs/PluginRunner.cpp](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/Dialogs/PluginRunner.cpp) | `PgnResourceType` | 4 |
| [src/ResourceObjects/Resource.h](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/ResourceObjects/Resource.h) | `PgnResourceType` | 4 |
| [src/BookManipulation/FolderKeeper.cpp](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/BookManipulation/FolderKeeper.cpp) | Fábrica de `PgnResource` | 4 |
| [src/Tabs/TabManager.cpp](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/Tabs/TabManager.cpp) | Despacho de `PgnTab` | 4 |
| [src/ViewEditors/CodeViewEditor.{h,cpp}](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/ViewEditors/CodeViewEditor.cpp) | `Highlight_PGN` | 4 |
| [src/ViewEditors/ViewPreview.{h,cpp}](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/ViewEditors/ViewPreview.cpp) | Injeção de JS | 4 |
| [src/Misc/OpenExternally.cpp](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/Misc/OpenExternally.cpp) | `PgnResourceType` | 4 |
| [src/Dialogs/About.{h,cpp}](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/Dialogs/About.cpp) | Créditos de xadrez, numa função própria | 7 |
| [src/main.cpp](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/main.cpp) | Segundo `QTranslator` para o catálogo próprio | 7 |
| [src/qt6sigil.cmake](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/qt6sigil.cmake) | Compilar e copiar `chessbook_*.qm` | 5, 7 |

A lista cresceu na Fase 4 e vale dizer por quê: quase toda entrada nova é **uma
linha** despachando `Resource::PgnResourceType` num `switch` ou `if` que já
existia. O tipo de recurso é a única coisa que não dá para acrescentar de fora —
`BookBrowser`, `TabManager` e `OPFModel` despacham por ele, e uma pasta `Chess`
com aba própria precisa dele existir. As duas exceções são `ImportEPUB.h`, onde
duas palavras evitaram reimplementar a importação de EPUB inteira, e
`ViewPreview`, que precisa rodar um script a mais.

Todo o resto é **código novo em diretórios novos** (`src/Chess/`,
`src/Resource_Files/python3lib/sigil_chess/`, `chessbook/`), que não
conflita em rebase.

---

## Sequência recomendada de decisões de produto

Decisões que precisam ser tomadas **antes** da fase que depende delas:

| Decisão | Prazo | Bloqueia |
|---|---|---|
| Nome e marca do produto | Fase 0 | Branding, instaladores |
| Licença de redistribuição de Merida/Alpha 2 | Início da Fase 2 | Modo "fonte" embutido |
| Fonte de texto OFL a empacotar | Fase 2 | Templates |
| Congelamento do contrato de marcação | Início da Fase 3 | Tudo depois; mudar quebra livros |
| Modelo de negócio (livre / comercial / freemium) | Fase 3 | Afeta escolha de licenças e o fork GPLv3 |
| Validação com autor/editor real | Fim da Fase 3 | Investimento nas Fases 4–7 |

**Nota sobre GPLv3:** o Sigil é GPLv3 e `python-chess` também. Qualquer
distribuição do fork obriga a publicar o código-fonte sob GPLv3. Isso não
impede cobrar pelo software, mas impede um produto proprietário fechado.
Decidir isto antes da Fase 3.

---

## Caminho mínimo alternativo

Se o objetivo for validar a ideia antes de investir 7 meses:

**MVP em ~7 semanas = Fase 0 + Fase 1 + template `nic-classic` da Fase 3.**

Entrega: plugins Python sobre um Sigil sem modificações, capazes de
importar PGN e gerar um livro com diagramas SVG num template de qualidade
editorial. Sem UI nativa, sem OCR, sem engine — mas suficiente para pôr
um livro real na mão de um editor e descobrir se o produto tem mercado
antes de escrever a primeira linha de C++.

Recomendo fortemente este caminho antes de comprometer o roadmap
completo.
