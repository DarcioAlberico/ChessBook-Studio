# ChessBook Studio — Roadmap de Implementação

> Companion de [SPEC.md](SPEC.md) · Versão 1.0 — 2026-07-31
> Estimativas para **1 desenvolvedor em tempo integral**. Multiplique por
> ~0,6 para 2 devs (a paralelização é limitada pelas dependências entre fases).

---

## Visão geral

| Fase | Nome | Duração | Acumulado | Entregável utilizável |
|---|---|---|---|---|
| **0** | Fundação e fork | 2–3 sem | 3 sem | Build reproduzível com Python de xadrez |
| **1** | Núcleo PGN/FEN + SVG | 3–4 sem | 7 sem | **Plugin: inserir diagrama** (sem recompilar) |
| **2** | Tipografia e fontes | 2–3 sem | 10 sem | Notação figurina, diagramas por fonte |
| **3** | Motor de layout editorial | 4–5 sem | 15 sem | **PGN → EPUB completo** |
| **4** | UI nativa | 4–5 sem | 20 sem | Produto com cara de editor de xadrez |
| **5** | Visão imagem → FEN | 4–6 sem | 26 sem | Digitalização de diagramas |
| **6** | Engine (Stockfish) | 3 sem | 29 sem | Análise e validação assistida |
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
   - Windows: seguir [Building_Sigil_on_Windows_with_Qt6.md](../docs/Building_Sigil_on_Windows_with_Qt6.md); registrar toolchain exata
   - Linux e macOS conforme docs existentes
   - Documentar em `chessbook/BUILD.md`
3. **Empacotamento das dependências Python**
   - Adicionar `chess>=1.11`, `numpy>=2.1`, `fonttools>=4.55` a [winreqs.txt](../src/Resource_Files/python_pkg/winreqs.txt) e equivalentes
   - Validar que `import chess` funciona no interpretador embutido
   - Medir impacto no tamanho do instalador (baseline vs. novo)
4. **Esqueleto do núcleo**
   - Criar `src/Resource_Files/python3lib/sigil_chess/` com submódulos vazios
   - `pyproject.toml` + `pytest` + `ruff` rodando **fora** do Qt
   - CI (GitHub Actions) rodando os testes Python em cada push — a base já tem `.github/`
5. **Ponte mínima C++ ⇄ Python**
   - `src/EmbedPython/ChessRoutines.{h,cpp}` com uma única função `PingChessInPython()` → devolve a versão do `python-chess`
   - Item de menu temporário "Xadrez → Diagnóstico" mostrando o resultado
6. **Media types e grupo de recursos**
   - Registrar `pgn`/`fen`/`epd` em [MediaTypes.cpp](../src/Misc/MediaTypes.cpp)
   - Grupo `Chess` no `BookBrowser` com ícone
7. **Branding**
   - Nome, ícone, `SIGIL_FULL_VERSION` → versionamento próprio
   - Diálogo `About` com créditos GPLv3 de Sigil + python-chess

### Critério de aceite

- `cmake --build` limpo nas 3 plataformas
- `pytest` verde no CI
- "Xadrez → Diagnóstico" mostra `python-chess 1.11.x` dentro do app
- Instalador Windows gerado e instalável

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

### Critério de aceite

- ≥ 95% de cobertura em `core/`
- Parser processa os 50 PGNs patológicos do corpus sem crash; jogos malformados reportados, não fatais
- 1.000 diagramas SVG em < 20 s; renderização determinística (bytes idênticos)
- Plugin insere diagrama num EPUB e o resultado passa no epubcheck
- Diagrama visível corretamente em Calibre, Apple Books e Thorium

### Marco demonstrável

**Semana 7:** abrir um EPUB, colar uma FEN, ter um diagrama vetorial
inserido e validado. Já é útil sozinho.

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

### Critério de aceite

- Diagrama por fonte renderiza idêntico ao SVG em Apple Books e Kobo
- Fallback SVG aciona corretamente em leitor sem `@font-face` (verificado em Kindle Previewer KF8)
- Subsetting reduz o peso das fontes em ≥ 70% sem perder glifo usado
- Documento `chessbook/FONTS.md` com a situação de licença de cada fonte

### Risco crítico

Se Merida/Alpha não puderem ser redistribuídas, o modo "fonte" fica
dependente de fonte do usuário. **Não é bloqueante** — o SVG é o padrão —
mas afeta o discurso de marketing. Resolver esta pergunta **na semana 1
da fase**, não no fim.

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
11. **Geração de NAV/NCX** — reaproveitar [NavProcessor.cpp](../src/ResourceObjects/NavProcessor.cpp) e o gerador Python já existente em `python3lib/ncxgenerator.py`
12. **Preservação do PGN** — `OEBPS/chess/games/*.pgn` + `project.json`; opção "exportação limpa"
13. **Rebuild incremental** — cache por hash de partida
14. **Plugin `BuildBook`** (tipo `output`/`edit`) — pipeline completo acionável

### Critério de aceite

- Livro de 100 partidas / 250 diagramas: build em < 30 s
- Rebuild incremental de 1 partida: < 2 s
- Saída passa no epubcheck 5.x sem erros e sem avisos evitáveis
- Os 5 templates renderizam corretamente na matriz de leitores completa
- Índice de jogadores colapsa corretamente as variantes de nome do corpus
- Round-trip: XHTML gerado → reparse → PGN semanticamente idêntico ao original

### Marco demonstrável

**Semana 15:** pegar um PGN de torneio, escolher um template, gerar um
livro que passa por profissional. Este é o momento de validar com um
autor/editor real de xadrez antes de investir nas fases seguintes.

---

## Fase 4 — UI nativa · 4–5 semanas

**Objetivo:** deixar de ser "Sigil com plugins" e virar um editor de
xadrez.

### Tarefas

1. **`BoardWidget`** — QWidget de tabuleiro: pintura, drag&drop, modo setup, girar, copiar/colar FEN, casas realçadas, setas
2. **`MoveListWidget`** — árvore de lances com variações recolhíveis, navegação por teclado, promoção/demoção de variação, exclusão de sublinha
3. **`ChessDock`** — dock reunindo tabuleiro + lances + navegação, no padrão dos docks existentes
4. **Sincronização bidirecional** — cursor no `CodeViewEditor` sobre `.cb-move` → tabuleiro; clique no tabuleiro → cursor. Ponte via `data-fen`; usar [TagLister.cpp](../src/Parsers/TagLister.cpp) para localizar o span sob o cursor
5. **`InsertDiagram` nativo** — substitui o plugin da Fase 1, com preview ao vivo
6. **`PgnResource` + `PgnTab`** — abrir `.pgn` no livro, com highlighter próprio (modelo: [CSSHighlighter.cpp](../src/Misc/CSSHighlighter.cpp)) e tabuleiro sincronizado
7. **`ImportPGN` nativo** — registrar em [ImporterFactory.cpp:55](../src/Importers/ImporterFactory.cpp#L55); "Abrir…" aceita `.pgn` diretamente
8. **`PgnImportWizard`** — seleção de jogos, filtros (ELO, ano, jogador, ECO), mapeamento de capítulos, escolha de template
9. **`ChessFontManager`** e **`BookStyleDesigner`** com preview ao vivo
10. **Menu Xadrez** completo (§9.5) + atalhos configuráveis via `KeyboardShortcutManager`
11. **Injeção no Preview** — CSS de resolução de fonte + JS de clique em lance
12. **Validador de xadrez** (§8.1) como plugin `validation` + relatórios (§8.2)
13. **Integração com Automate** — expor "reconstruir livro", "regerar diagramas" como passos de pipeline

### Critério de aceite

- Navegar uma partida de 60 lances pelo teclado sem lag perceptível (< 16 ms por lance)
- Editar um lance no XHTML e ver o tabuleiro seguir
- Abrir um PGN de 5.000 jogos sem congelar a UI
- Todos os diálogos funcionam em modo claro e escuro (a base tem `dark/`)
- Strings novas extraídas para `.ts` (a base usa Transifex)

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

### Critério de aceite

Metas da §6.6 atingidas no corpus:

| Cenário | Por casa | Por diagrama |
|---|---|---|
| Screenshot digital | ≥ 99,9% | ≥ 99% |
| PDF vetorial | ≥ 99,5% | ≥ 97% |
| Scan 300 dpi | ≥ 99% | ≥ 92% |
| Scan 150 dpi degradado | ≥ 96% | ≥ 70% |

- Detecção de um diagrama em < 1 s (incluindo auto-seleção de perfil)
- Lote de 200 imagens em < 3 min
- Conversão em lote reduz um EPUB com diagramas raster em ≥ 60%

### Nota de calibração

As metas de screenshot digital e PDF vetorial são conservadoras e serão
atingidas — o domínio é limpo e determinístico. A meta de scan 150 dpi é
a arriscada. Se não for atingida na semana 4 da fase, **não estender a
fase**: a UI de revisão torna 70% de acerto perfeitamente utilizável, e
o custo marginal de perseguir os últimos pontos é alto.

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

### Critério de aceite

- Analisar 40 lances a 0,5 s/lance sem travar a UI, cancelável
- Sugestões de NAG revisáveis individualmente antes de aplicar
- Ausência de Stockfish degrada com elegância (recurso oculto, sem erro)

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
7. **Instaladores** — Windows (NSIS, já existe em `installer/`), macOS (.dmg assinado + notarizado), Linux (AppImage, já suportado)
8. **Conformidade legal** — revisão final de licenças (GPLv3 do Sigil + python-chess, OFL das fontes de texto, situação de cada fonte de xadrez), `About` completo, `COPYING` atualizado
9. **Beta com autores reais** — 5 autores/editores de xadrez produzindo um livro cada; corrigir o que aparecer

### Critério de aceite 1.0

- Todos os critérios das Fases 0–6 mantidos verdes
- Zero erro de epubcheck nos 3 livros de exemplo
- 5 beta testers produziram um livro completo
- Instaladores funcionam em instalação limpa nas 3 plataformas

---

## Arquivos existentes que serão modificados

Manter esta lista curta é o que torna o rebase contra o upstream viável.

| Arquivo | Mudança | Fase |
|---|---|---|
| [CMakeLists.txt](../CMakeLists.txt) | Novos fontes, versão, nome | 0 |
| [src/CMakeLists.txt](../src/CMakeLists.txt) | `src/Chess/`, novos diálogos | 0 |
| [src/Misc/MediaTypes.cpp](../src/Misc/MediaTypes.cpp) | `pgn`/`fen`/`epd`, grupo `Chess` | 0 |
| [src/Resource_Files/python_pkg/winreqs.txt](../src/Resource_Files/python_pkg/winreqs.txt) | `chess`, `numpy`, `fonttools` | 0 |
| [src/Importers/ImporterFactory.cpp](../src/Importers/ImporterFactory.cpp) | Despacho de `.pgn` | 4 |
| [src/MainUI/MainWindow.{h,cpp}](../src/MainUI/MainWindow.cpp) | Menu Xadrez, dock, ações | 0, 4 |
| [src/MainUI/BookBrowser.cpp](../src/MainUI/BookBrowser.cpp) | Grupo `Chess` | 0 |
| [src/Dialogs/Reports.cpp](../src/Dialogs/Reports.cpp) | Abas de relatório novas | 4 |
| [src/ViewEditors/ViewPreview.cpp](../src/ViewEditors/ViewPreview.cpp) | Injeção de CSS/JS | 4 |
| [src/Dialogs/About.cpp](../src/Dialogs/About.cpp) | Créditos | 0 |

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
