# ChessBook Studio — Especificação Técnica

> Editor de livros de xadrez em EPUB, construído sobre o Sigil.
> Versão do documento: 1.0 — 2026-07-31

> As seções 1, 9 e 11.1 descrevem o programa em C++ e Qt sobre o qual este projeto
> começou, e que saiu dele ([D-009](DECISIONS.md)). O que elas citam em `src/` é do
> último commit com ele, [`f52b3a29b`](https://github.com/DarcioAlberico/ChessBook-Studio/tree/f52b3a29b).
> O programa de hoje está em [studio/](studio/README.md).

---

## 1. Análise da base existente

O código em `c:\Python-Chess2\Sigil-master` é o **Sigil 2.x** — editor de EPUB
livre (GPLv3), C++/Qt6 + QtWebEngine, com Python 3.14 embutido.

**Dimensão:** ~125.000 linhas de C++/headers em `src/`, mais `internal/`
(gumbo, lexbor) e `3rdparty/` (hunspell, pcre2, minizip, zlib).

### 1.1 O que já existe e será aproveitado

| Capacidade | Onde | Uso no ChessBook |
|---|---|---|
| Container EPUB 2/3 completo | [FolderKeeper.cpp](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/BookManipulation/FolderKeeper.cpp), [Book.cpp](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/BookManipulation/Book.cpp) | Base do livro |
| Parser OPF / manifest / spine | [OPFParser.cpp](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/Parsers/OPFParser.cpp), [OPFResource.cpp](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/ResourceObjects/OPFResource.cpp) | Registro de diagramas e fontes |
| Geração de NAV/NCX e TOC | [NavProcessor.cpp](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/ResourceObjects/NavProcessor.cpp), [NCXWriter.cpp](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/Exporters/NCXWriter.cpp) | Sumário por jogo/capítulo |
| Recursos SVG | [SVGResource.cpp](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/ResourceObjects/SVGResource.cpp), `image/svg+xml` em [MediaTypes.cpp:229](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/Misc/MediaTypes.cpp#L229) | Diagramas vetoriais |
| Recursos de fonte + ofuscação | [FontResource.cpp](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/ResourceObjects/FontResource.cpp), [FontObfuscation.cpp](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/Misc/FontObfuscation.cpp) | Merida / TTFritz embutidas |
| Python embutido + ponte C++ | [EmbeddedPython.cpp](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/EmbedPython/EmbeddedPython.cpp), [PythonRoutines.h](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/EmbedPython/PythonRoutines.h) | Núcleo de xadrez |
| Framework de plugins (`input`/`output`/`edit`/`validation`) | [launcher.py:81](../src/Resource_Files/plugin_launchers/python/launcher.py#L81), [PluginRunner.cpp](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/Dialogs/PluginRunner.cpp) | Entrega antecipada de valor |
| Pipeline "Automate" | [AutomateEditor.cpp](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/Dialogs/AutomateEditor.cpp), `MainWindow::Automate()` | Build de livro em lote |
| Preview ao vivo (QtWebEngine) | [PreviewWindow.cpp](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/MainUI/PreviewWindow.cpp), [ViewPreview.cpp](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/ViewEditors/ViewPreview.cpp) | Diagrama renderizado ao vivo |
| Clips / Index / Search editors | [MiscEditors/](https://github.com/DarcioAlberico/ChessBook-Studio/tree/f52b3a29b/src/MiscEditors) | Símbolos de anotação, índice de jogadores |
| Relatórios | [Dialogs/Reports.cpp](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/Dialogs/Reports.cpp), [ReportsWidgets/](https://github.com/DarcioAlberico/ChessBook-Studio/tree/f52b3a29b/src/Dialogs/ReportsWidgets) | Relatórios de diagramas/lances |
| Validação por plugin | [ValidationResultsView.cpp](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/MainUI/ValidationResultsView.cpp) | Validador de partidas |
| Pillow 11 já empacotado | [winreqs.txt](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/Resource_Files/python_pkg/winreqs.txt) | Rasterização PNG |

### 1.2 O que falta por completo

Não existe absolutamente nada de xadrez na base. Todo o domínio
(PGN, FEN, renderização, visão computacional, tipografia enxadrística,
layout editorial) é construção nova.

### 1.3 Pontos de extensão concretos

1. **`ImporterFactory::GetImporter()`** — [ImporterFactory.cpp:55](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/Importers/ImporterFactory.cpp#L55) despacha por extensão. Adicionar `pgn`.
2. **`MediaTypes`** — [MediaTypes.cpp:229](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/Misc/MediaTypes.cpp#L229) mapeia extensão → mimetype → grupo → classe de recurso. Adicionar `pgn`, `fen`.
3. **`PythonRoutines`** — padrão já estabelecido de `Xxx...InPython()` chamando módulos de `src/Resource_Files/python3lib/`. É exatamente onde o núcleo de xadrez entra.
4. **`MainWindow`** — [MainWindow.h](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/MainUI/MainWindow.h) concentra menus/ações; `InsertFileDialog()`, `InsertSpecialCharacter()` são o padrão a espelhar para "Inserir Diagrama".
5. **Plugins Python** — `plugin.xml` + tipo em `['input','output','edit','validation']`. Permite entregar funcionalidade **sem recompilar**.

---

## 2. Decisões de arquitetura

| Decisão | Escolha |
|---|---|
| Integração | Núcleo e programa em Rust; Python só para os plugins (D-005 a D-009) |
| Diagramas | **SVG padrão + fonte de xadrez opcional + PNG fallback** |
| Visão imagem→FEN | **Diagramas impressos/digitais limpos** (template matching) |
| Engine (Stockfish) | **Sim, em fase posterior** (Fase 6) |

### 2.1 Arquitetura alvo

```
ChessBook Studio
│
├── chessbook/studio/  ─ o programa
│   ├── book/       o livro aberto: arquivos, OPF, links, ler e salvar
│   ├── app/        a janela, com egui; a página, com o navegador do sistema
│   └── installer/  os pacotes de Windows, Linux e Mac
│
├── chessbook/rust/  ─ todo o domínio do xadrez (D-005, D-006)
│   ├── core/       core/  render/  vision/  layout/  engine/  translate/  audit/  tools.rs
│   ├── io/         rede, memória de tradução e gravação do EPUB (D-007)
│   └── py/         extensão sigil_chess/_native, usada pelos plugins
│
└── src/Resource_Files/  ─ o que vai junto do programa
    ├── plugin_launchers/, python3lib/   o lançador dos plugins, do Sigil
    ├── python3lib/sigil_chess/          camada fina em Python que chama o Rust
    └── ts/, dictionaries/, examples/, icon/
```

**Regra de ouro:** nenhuma lógica de xadrez na janela. Ela só desenha, coleta
entrada e chama o núcleo. Isso mantém o domínio testável com `cargo test` e
`pytest`, sem abrir o programa.

### 2.2 Ponte

O programa liga o núcleo como biblioteca Rust e chama `sigil_chess::bridge::answer`,
com um pedido e uma resposta em JSON, ou as funções públicas de cada área. Os plugins
fazem os mesmos pedidos por `sigil_chess.bridge`, em Python. O contrato está em
[CONTRACTS.md](CONTRACTS.md).

Operações longas (visão, build de livro grande, engine) **nunca** rodam no thread da
janela.

### 2.3 Dependências novas a empacotar

Adicionar a [winreqs.txt](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/Resource_Files/python_pkg/winreqs.txt) e equivalentes macOS/Linux:

| Pacote | Licença | Motivo | Peso |
|---|---|---|---|
| `chess` (python-chess) ≥ 1.11 | **GPL-3.0-or-later** ✔ compatível | PGN, FEN, SAN, legalidade, UCI | ~1,5 MB, zero deps |
| `numpy` ≥ 2.1 | BSD-3 | Pipeline de visão | ~20 MB |
| `pillow` 11.x | HPND | *já presente* | — |
| `fonttools` ≥ 4.55 | MIT | Subsetting de fonte, leitura de `cmap` para perfis | ~3 MB |

**Não** empacotar OpenCV, PyTorch, scikit-image ou scipy. O pipeline de
visão especificado (§6) usa apenas NumPy + Pillow.

`python-chess` ser GPLv3 é vantagem: o Sigil já é GPLv3, então não há
conflito. Registrar em `3rdparty/about.md` e no diálogo `About`.

---

## 3. Módulo M1 — Núcleo PGN

`sigil_chess/core/pgn.py`, `game.py`, `san.py`, `nag.py`, `eco.py`

### 3.1 Requisitos de parsing

Deve aceitar PGN do mundo real, não só o PGN da especificação:

- Múltiplos jogos por arquivo (arquivos de 10.000+ jogos: streaming, não carregar tudo)
- Variações aninhadas (RAV) em profundidade arbitrária
- Comentários `{...}` e `;...até fim de linha`
- NAGs `$1`–`$255` **e** símbolos inline (`!`, `?`, `!!`, `??`, `!?`, `?!`)
- Header `[FEN "..."]` + `[SetUp "1"]` para estudos/finais/problemas
- Lances nulos (`--`, `Z0`) usados em análise
- Notação com e sem `...` para lances pretos
- Encoding: UTF-8, UTF-8 com BOM, ISO-8859-1 (PGN legado do ChessBase). Detecção por `chardet` (já empacotado) com override manual
- Marcadores proprietários preservados: `{[%emt 0:00:23]}`, `{[%clk 1:29:12]}`, `{[%eval 0.24]}`, `{[%cal Ge2e4]}`, `{[%csl Rd5]}`, e o marcador de diagrama do ChessBase `{[#]}`
- Recuperação de erro: um jogo malformado não pode abortar o arquivo. Coletar em `ParseReport` e seguir

### 3.2 Modelo de dados

```python
@dataclass
class Move:
    san: str                # "Nf3"
    uci: str                # "g1f3"
    fen_after: str
    ply: int
    nags: list[int]         # [1, 14]
    comment_before: str
    comment_after: str
    variations: list[list["Move"]]
    diagram: DiagramRequest | None   # {[#]} ou marcação manual
    annotations: dict       # emt, clk, eval, arrows, highlights

@dataclass
class Game:
    headers: dict[str, str]     # Seven Tag Roster + extras
    start_fen: str | None
    moves: list[Move]
    result: str
    eco: str | None             # do header ou derivado
    opening_name: str | None
    source: SourceRef           # arquivo + offset, para rastreabilidade
```

### 3.3 Notação — SAN, LAN, FAN e idiomas

Um editor de livro **precisa** produzir notação no idioma do livro.

| Peça | EN | PT | ES | DE | FR | IT | NL | Figurina |
|---|---|---|---|---|---|---|---|---|
| Rei | K | R | R | K | R | R | K | ♔ |
| Dama | Q | D | D | D | D | D | D | ♕ |
| Torre | R | T | T | T | T | T | T | ♖ |
| Bispo | B | B | A | L | F | A | L | ♗ |
| Cavalo | N | C | C | S | C | C | P | ♘ |
| Peão | P | P | P | B | P | P | — | ♙ |

- Tabela de idiomas em `core/piece_names.json`, extensível pelo usuário
- **FAN** (Figurine Algebraic Notation): peça → U+2654–U+265F, ou → glifo
  da fonte de xadrez configurada, conforme o modo de diagrama do projeto
- Roque: `O-O` / `0-0` — normalizar na entrada, configurável na saída
- Símbolos de xeque/mate: `+`, `#`, `++` — configurável
- Conversão bidirecional: um livro importado em alemão deve exportar em português

### 3.4 NAGs → símbolos

`core/nag.py`, tabela completa `$0`–`$255`, subconjunto essencial:

| NAG | Símbolo | Unicode | Significado |
|---|---|---|---|
| $1 | ! | U+0021 | Bom lance |
| $2 | ? | U+003F | Lance fraco |
| $3 | ‼ | `!!` | Excelente |
| $4 | ⁇ | `??` | Erro grave |
| $5 | ⁉ | `!?` | Interessante |
| $6 | ⁈ | `?!` | Duvidoso |
| $10 | = | U+003D | Igualdade |
| $13 | ∞ | U+221E | Pouco claro |
| $14 | ⩲ | U+2A72 | Brancas ligeiramente melhor |
| $15 | ⩱ | U+2A71 | Pretas ligeiramente melhor |
| $16 | ± | U+00B1 | Brancas melhor |
| $17 | ∓ | U+2213 | Pretas melhor |
| $18 | +− | U+002B U+2212 | Brancas ganhando |
| $19 | −+ | U+2212 U+002B | Pretas ganhando |
| $22 | ⨀ | U+2A00 | Zugzwang (brancas) |
| $36 | → | U+2192 | Iniciativa |
| $40 | ↑ | U+2191 | Ataque |
| $44 | ⯹ | — | Compensação |
| $132 | ⇆ | U+21C6 | Contra-jogo |
| $140 | ∆ | U+2206 | Com a ideia |
| $146 | N | — | Novidade |

Cada símbolo tem **três** representações no perfil de saída: Unicode,
glifo em fonte de xadrez (Informator/Figurine), e fallback ASCII. Alguns
símbolos do Chess Informant não existem em Unicode — nesses casos a
saída é SVG inline ou glifo de fonte, nunca um caractere errado.

### 3.5 ECO

`core/eco.py` — base ECO A00–E99 com nomes de abertura em PT/EN.
Classificação por casamento de prefixo de posição (chave Zobrist dos
primeiros N lances), não por sequência de SAN — assim transposições
classificam corretamente. Usado no índice de aberturas (§7.4).

---

## 4. Módulo M2 — Núcleo FEN

`sigil_chess/core/fen.py`

### 4.1 Validação

`validate_fen(fen) -> FenReport` com erros estruturados, não booleano:

- Sintaxe: 6 campos, 8 fileiras, soma de casas = 8 por fileira
- Exatamente 1 rei branco e 1 rei preto
- Reis não adjacentes
- Lado que não joga não pode estar em xeque
- Nenhum peão na 1ª ou 8ª fileira
- ≤ 8 peões por lado; ≤ 16 peças por lado
- Direitos de roque coerentes com rei/torre nas casas de origem
- Casa *en passant* coerente com o lado a jogar e com peão adjacente
- Contadores: halfmove ≥ 0, fullmove ≥ 1
- **Aviso, não erro**: material impossível de atingir por promoção (ex.: 3 bispos de casa clara + 8 peões)

Distinguir `ERROR` (FEN inutilizável) de `WARNING` (legal mas suspeito) —
o segundo aparece como sublinhado ondulado no editor, não bloqueia.

### 4.2 FEN parcial e diagramas

Diagramas de livro frequentemente não trazem FEN completa. Suportar:

- **Placement-only** (`rnbqkbnr/pppppppp/8/8/8/8/PPPPPPPP/RNBQKBNR`) — completar com defaults e marcar campos como *inferidos*
- **X-FEN / Shredder-FEN** para Chess960
- **EPD** com operações (`bm`, `am`, `id`, `c0`–`c9`) — usado em livros de exercícios táticos

### 4.3 Formatos de posição adicionais

- Importar/exportar **EPD** (livros de exercícios)
- Reconhecer FEN colada de texto no editor (ação "Converter seleção em diagrama")

---

## 5. Módulo M3 — Renderização FEN → imagem

`sigil_chess/render/`

Três backends, um contrato comum:

```python
def render(fen: str, opts: RenderOptions) -> RenderResult
```

### 5.1 RenderOptions

```python
@dataclass
class RenderOptions:
    size_mm: float = 45.0          # largura física do diagrama
    orientation: str = "white"     # white | black | auto
    coordinates: bool = False      # a-h / 1-8 nas margens
    side_to_move: str = "marker"   # marker | caption | none
    border: str = "thin"           # none | thin | double | ornate
    piece_set: str = "merida"      # perfil visual
    light: str = "#F0D9B5"
    dark:  str = "#B58863"
    highlights: list[str] = ...    # ["e4", "d5"] — casas realçadas
    arrows: list[tuple] = ...      # [("e2","e4","green")]
    last_move: tuple | None = None
    caption: str | None = None
    frame_number: int | None = None  # numeração do diagrama
```

### 5.2 Backend A — SVG (padrão)

`render/svg.py`

- SVG 1.1 auto-contido, sem `<image>` externo, sem script
- Peças como geometria vetorial própria — **não** `<text>` com fonte, para não depender de `@font-face` no leitor
- `viewBox` com o tabuleiro de 360 unidades mais as margens de coordenadas, borda e marcador
- Otimização: `<defs>` + `<use>` (uma definição por tipo de peça, reutilizada), atributos de preenchimento e traço herdados do grupo e da raiz, coordenadas com 2 casas decimais
- Acessibilidade: `<title>` curto, `<desc>` com a posição descrita em palavras (`Brancas: Re1; Dd1; …`), `role="img"` + `aria-label`, e `alt_text` pronto para o `<img>`
- Escrito como recurso `image/svg+xml` no manifest — o Sigil já tem `SVGResource`

#### Orçamento de bytes — medido, não estimado

A meta original de "< 6 KB por diagrama" foi fixada antes de o conjunto de peças
existir. Os números reais, sobre 1.000 posições de partidas aleatórias:

| Métrica | Medido | Meta |
|---|---|---|
| Mediana | 2,2 KB | < 3 KB |
| p95 | 5,9 KB | < 6 KB |
| Pior caso realista (32 peças) | 6,5 KB | < 7 KB |
| Pior caso absoluto (32 peças + coordenadas + borda dupla) | 8,2 KB | < 8,5 KB |
| 1.000 diagramas | 0,31 s | < 20 s |

Dois custos são deliberados e **não** devem ser cortados para atingir um número:

1. **`href` e `xlink:href` juntos** em cada `<use>` (~590 bytes num tabuleiro
   cheio). SVG 1.1 exige o segundo, SVG 2 o primeiro, e os leitores de EPUB
   cobrem as duas gerações. Um diagrama em branco custa mais que 590 bytes.
   Desativável por projeto via `compat_xlink`.
2. **`<desc>` com a posição descrita** (~250 bytes). É o único acesso que um
   leitor de tela tem ao diagrama.

### 5.3 Backend B — Fonte de xadrez (modo editorial)

`render/fontdiag.py`

O diagrama vira **texto** estilizado, como nos livros impressos clássicos:

```html
<div class="cb-diagram" data-fen="r1bqkb1r/pppp1ppp/2n2n2/4p3/2B1P3/5N2/PPPP1PPP/RNBQK2R w KQkq - 4 4">
  <p class="cb-board">CDDDDDDDDE</p>
  <p class="cb-board">4tMvWlVm07</p>
  <p class="cb-board">5OoOo)oOo3</p>
  …
  <p class="cb-board">FHHHHHHHHG</p>
  <p class="cb-caption">Diagrama 12 — posição após 4.Bc4</p>
</div>
```

**Vantagens:** reflowable, escala com o tamanho de fonte do leitor,
~200 bytes por diagrama, texto selecionável, fiel ao visual de livro
impresso.
**Risco:** leitores que ignoram `@font-face` mostram lixo. Mitigado por §5.5.

#### Perfis de fonte (`render/profiles/*.json`)

Cada fonte de diagrama codifica o tabuleiro de forma própria. O sistema é
dirigido por perfil, não por código:

```json
{
  "id": "merida",
  "display_name": "Chess Merida",
  "family": "Chess Merida",
  "author": "Armando H. Marroquín",
  "license": "freeware-redistributable",
  "bundled": true,
  "files": { "regular": "fonts/chess-merida.ttf" },
  "encoding": "marroquin",
  "squares": {
    "light": { "empty": " ",
               "P": "p", "N": "n", "B": "b", "R": "r", "Q": "q", "K": "k",
               "p": "o", "n": "m", "b": "v", "r": "t", "q": "w", "k": "l" },
    "dark":  { "empty": "+",
               "P": "P", "N": "N", "B": "B", "R": "R", "Q": "Q", "K": "K",
               "p": "O", "n": "M", "b": "V", "r": "T", "q": "W", "k": "L" }
  },
  "border": {
    "top":    { "left": "C", "fill": "D", "right": "E" },
    "middle": { "left": "4", "right": "5" },
    "bottom": { "left": "F", "fill": "H", "right": "G" }
  },
  "figurine": { "K": "\u2654", "Q": "\u2655", "R": "\u2656",
                "B": "\u2657", "N": "\u2658", "P": "\u2659" },
  "metrics": { "line_height": 1.0, "letter_spacing": 0 }
}
```

Perfis a fornecer: `merida`, `alpha`, `cases`, `leipzig`, `motif`,
`utrecht`, `fritz` (TTFritz), `informator`, `linares`, `diagram-tt`.

#### Assistente de perfil de fonte

Para fontes desconhecidas, `ChessFontManager` gera o perfil
semi-automaticamente:

1. Ler a `cmap` da TTF com `fontTools` → conjunto de code points presentes
2. Rasterizar cada glifo candidato em 64×64 px
3. Casar contra a biblioteca de templates de referência (a mesma do módulo de visão, §6) → proposta de mapa
4. Apresentar grade de confirmação ao usuário; salvar em `~/.chessbook/fontprofiles/`

Isso resolve o problema de licenciamento (§5.4) sem travar o usuário.

### 5.4 Licenciamento de fontes — restrição dura

**Só serão embutidas no instalador fontes com redistribuição permitida.**

| Fonte | Situação | Ação |
|---|---|---|
| Chess Merida | Freeware de Marroquín | Empacotar **após** confirmação escrita/licença anexa |
| Chess Alpha 2 (Eric Bentzen) | Freeware | Empacotar após confirmação |
| **TTFritz / Figurine Fritz** | **Proprietária da ChessBase** | **Nunca empacotar.** Perfil incluso; usuário aponta a fonte instalada |
| Chess Informant / Informator | Proprietária | Idem |
| Fontes texto (corpo do livro) | Usar OFL: Source Serif 4, EB Garamond, Charis SIL | Empacotar |

O gerenciador de fontes distingue **fonte instalada no sistema** (usável
para preview e para gerar SVG/PNG, jamais embutida no EPUB) de **fonte
licenciada pelo usuário** (embutível, com aviso explícito de
responsabilidade). Ao exportar, um diálogo lista o que será embutido e
a licença declarada de cada item.

Sempre que uma fonte proprietária for detectada no projeto e a exportação
usar modo "fonte", oferecer conversão automática do diagrama para SVG.

### 5.5 Backend C — PNG (fallback legado)

`render/raster.py` — rasteriza o SVG (via Pillow, desenho direto; sem
cairosvg) em 300 dpi para o tamanho físico configurado. Usado para KF8,
leitores antigos e para a saída de impressão/PDF.

### 5.6 Estratégia de fallback em cascata

Modo `font` gera markup degradável:

```html
<div class="cb-diagram cb-mode-font" data-fen="…">
  <div class="cb-font-board">…glifos…</div>
  <img class="cb-svg-fallback" src="../Images/dg_012.svg" alt="Diagrama: …"/>
</div>
```

```css
.cb-svg-fallback { display: none; }
@supports not (font-family: "Chess Merida") {
  .cb-font-board { display: none; }
  .cb-svg-fallback { display: block; }
}
```

Configurável por projeto: `strict-font`, `font-with-svg-fallback`
(padrão), `svg-only`, `png-only`.

### 5.7 Requisitos não funcionais

- Renderizar 1.000 diagramas SVG em **< 20 s** — medido: 0,31 s
- Cache por FEN+opções: `sha1(fen|opts)` → arquivo. Diagramas repetidos não duplicam no EPUB
- Determinismo: mesma entrada → bytes idênticos (essencial para diffs e checkpoints do Sigil)
- Nomeação: `dg_<cache_key>.svg` — derivada do conteúdo, não sequencial, para que
  inserir um diagrama no meio do livro não renomeie todos os seguintes

---

## 6. Módulo M4 — Visão: imagem → FEN

`sigil_chess/vision/`

**Alvo:** diagramas impressos e digitais limpos — scans de livros, páginas
de PDF, screenshots de sites e software. **Fora de escopo:** foto de
tabuleiro físico em perspectiva.

### 6.1 Pipeline

```
imagem
  │
  ├─ 1. Pré-processamento
  │      grayscale → deskew (±5°, por projeção) → normalização de
  │      contraste → binarização adaptativa (Otsu local)
  │
  ├─ 2. Localização do tabuleiro
  │      a) contorno externo mais quadrado (razão 0.95–1.05)
  │      b) autocorrelação das projeções H/V → período da grade
  │      c) validação: 9 linhas equiespaçadas ±3% em ambos os eixos
  │      → se falhar, UI de seleção manual do retângulo
  │
  ├─ 3. Retificação
  │      homografia 4 cantos → quadrado canônico 512×512
  │      (no-op para diagramas já eixo-alinhados)
  │
  ├─ 4. Segmentação
  │      64 células de 64×64 px, recorte de 6% da borda para eliminar
  │      linhas de grade
  │
  ├─ 5. Cor da casa
  │      mediana do anel externo da célula → light | dark
  │      (independente da classificação da peça)
  │
  ├─ 6. Classificação por casa
  │      26 templates ativos = 13 classes × 2 cores de casa
  │      métricas combinadas:
  │        • NCC (correlação cruzada normalizada)      peso 0.5
  │        • IoU da máscara binária                    peso 0.3
  │        • distância de momentos de Hu (invariante)  peso 0.2
  │      → (classe, confiança ∈ [0,1])
  │
  ├─ 7. Reparo por restrições
  │      validação de legalidade (§4.1) → se violada, reatribuir as
  │      casas de menor confiança por busca em feixe (largura 8) até
  │      obter posição legal ou esgotar
  │
  ├─ 8. Orientação
  │      OCR das margens (a-h / 1-8) se houver coordenadas;
  │      senão heurística de reis/peões; senão pergunta ao usuário
  │
  └─ 9. Saída: FenDetection
```

### 6.2 Biblioteca de templates

`vision/templates.py` — templates são **gerados**, não coletados:
rasterizar cada perfil de fonte (§5.3) e cada conjunto de peças SVG em
64×64 px, em 3 níveis de peso de traço. Resultado empacotado como `.npz`
(~2 MB). Cobertura inicial: Merida, Alpha, Cases, Leipzig, Fritz,
Utrecht, Chessbase 2D, Lichess cburnett, chess.com, Chess Informant.

Auto-seleção do perfil: classificar as 64 casas com **todos** os perfis,
escolher o de maior confiança média. Custo aceitável (~0,3 s/diagrama).

### 6.3 Restrição fundamental — FEN completa é indeterminável

Uma imagem fornece **apenas o campo de posicionamento**. Os outros cinco
campos da FEN não estão na imagem. O contrato é explícito:

```python
@dataclass
class FenDetection:
    placement: str                    # derivado da imagem
    side_to_move: str                 # inferido | default 'w'
    castling: str                     # inferido por heurística
    en_passant: str = "-"             # sempre default
    halfmove: int = 0
    fullmove: int = 1

    confidence: float                 # média das 64 casas
    square_confidence: dict[str, float]
    uncertain_squares: list[str]      # confiança < 0.75
    inferred_fields: list[str]        # ['side_to_move', 'castling']
    profile_used: str
    orientation: str
    warnings: list[str]
```

Inferências:
- **Lado a jogar** — OCR da legenda próxima ("Brancas jogam", "Black to move", "1-0"), ou marcador gráfico (quadrado/triângulo na margem). Se ambíguo: `w` + flag
- **Roque** — se rei e torre estão nas casas de origem, assumir direito; caso contrário remover. Sempre marcado como inferido

A UI **nunca** apresenta uma FEN inferida como se fosse lida.

### 6.4 UI de revisão (`DiagramOCR`)

Requisito de produto: a detecção é assistida, não automática.

```
┌──────────────────────────────────────────────────────────┐
│  imagem original      │    tabuleiro reconstruído        │
│  [retângulo ajustável]│    [casas incertas em âmbar]     │
│                       │    [clique na casa → corrigir]   │
├──────────────────────────────────────────────────────────┤
│  Perfil: Merida (auto, 94%)   Orientação: Brancas ▾      │
│  FEN: r1bqkb1r/... [editável]              ⚠ 2 incertas  │
│  Lado a jogar: ● Brancas ○ Pretas    (inferido)          │
│  Roque: ☑K ☑Q ☑k ☑q  (inferido)                          │
├──────────────────────────────────────────────────────────┤
│  ☑ Substituir a imagem pelo diagrama vetorial            │
│         [Cancelar]  [Inserir diagrama]                   │
└──────────────────────────────────────────────────────────┘
```

### 6.5 Modo lote

"Digitalizar todos os diagramas do livro": varre todas as imagens do
EPUB, detecta, e apresenta uma lista ordenada por confiança crescente —
os casos duvidosos primeiro. Permite substituir em massa imagens raster
por SVG vetorial, tipicamente reduzindo o EPUB em 60–90%.

### 6.6 Metas de qualidade

| Cenário | Acerto por casa | Acerto por diagrama |
|---|---|---|
| Screenshot digital (lichess, chess.com, ChessBase) | ≥ 99,9% | ≥ 99% |
| PDF vetorial de livro | ≥ 99,5% | ≥ 97% |
| Scan limpo 300 dpi | ≥ 99% | ≥ 92% |
| Scan 150 dpi / JPEG degradado | ≥ 96% | ≥ 70% |

Medidas contra corpus rotulado de ≥ 500 diagramas (§11.2). Regressão nas
metas quebra o build.

---

## 7. Módulo M5 — Motor de layout editorial (PGN → EPUB estilo New In Chess)

`sigil_chess/layout/`

Este é o diferencial do produto.

### 7.1 Anatomia de uma página New In Chess

Analisando o padrão editorial da New In Chess (livros e Yearbook):

```
┌───────────────────────────────────────────────┐
│  ▌12                                          │  ← número do jogo, tarja
│  Magnus Carlsen                        2882   │  ← brancas + ELO
│  Fabiano Caruana                       2820   │  ← pretas + ELO
│  Sinquefield Cup, Saint Louis (7)  2024.08.24 │  ← evento (rodada) data
│  Ruy Lopez, Berlin Defence            C67     │  ← abertura + ECO
│  Notes by Anish Giri                          │  ← comentarista
│                                               │
│  1.e4 e5 2.♘f3 ♘c6 3.♗b5 ♘f6 4.O-O ♘xe4      │  ← lance principal, negrito
│  5.d4 ♘d6 6.♗xc6 dxc6 7.dxe5 ♘f5 8.♕xd8+     │
│  ♔xd8                                         │
│      ┌──────────┐                             │
│      │ diagrama │                             │  ← centralizado
│      └──────────┘                             │
│         T_                                    │  ← marcador lado a jogar
│  A famosa variante Berlim. O final que        │  ← comentário, romano
│  se segue foi jogado centenas de vezes.       │
│  9.h3 ♗d7 (9...♔e8!? 10.♘c3 h6 com jogo       │  ← variação, corpo menor
│  equilibrado ⩲) 10.♖d1 ♔c8 11.g4! ♘e7 ±       │
└───────────────────────────────────────────────┘
```

Traços característicos a reproduzir:

1. **Cabeçalho de jogo** em bloco compacto, nomes em versalete/negrito, ELO alinhado à direita
2. **Notação figurina** (peças como símbolos, não letras)
3. **Lance principal em negrito**, variações em corpo reduzido e romano
4. **Comentários em romano**, distintos dos lances
5. **Variações aninhadas** com parênteses e colchetes alternados por profundidade
6. **Diagrama centralizado**, com marcador discreto do lado a jogar
7. **Símbolos de avaliação** inline, sem quebra antes deles
8. **Sem viúvas/órfãs** — `orphans`/`widows` no CSS, `page-break-inside: avoid` no cabeçalho de jogo
9. **Números de lance** nunca separados do lance seguinte (`&#8288;` / `white-space: nowrap`)

### 7.2 Contrato de marcação XHTML

Classes canônicas, estáveis, documentadas — o usuário pode reestilizar
tudo por CSS sem tocar no gerador:

```html
<section class="cb-game" id="game-012" data-eco="C67" data-result="1/2-1/2">
  <header class="cb-game-header">
    <p class="cb-game-number">12</p>
    <p class="cb-player cb-white">
      <span class="cb-name">Magnus Carlsen</span>
      <span class="cb-elo">2882</span>
    </p>
    <p class="cb-player cb-black">
      <span class="cb-name">Fabiano Caruana</span>
      <span class="cb-elo">2820</span>
    </p>
    <p class="cb-event">
      <span class="cb-event-name">Sinquefield Cup</span>
      <span class="cb-site">Saint Louis</span>
      <span class="cb-round">(7)</span>
      <time class="cb-date" datetime="2024-08-24">2024.08.24</time>
    </p>
    <p class="cb-opening">
      <span class="cb-opening-name">Ruy Lopez, Berlin Defence</span>
      <span class="cb-eco">C67</span>
    </p>
    <p class="cb-annotator">Notes by Anish Giri</p>
  </header>

  <div class="cb-moves">
    <p class="cb-line cb-mainline">
      <span class="cb-movenum">1.</span><span class="cb-move"
        data-uci="e2e4" data-fen="…">e4</span>
      <span class="cb-move" data-uci="e7e5" data-fen="…">e5</span>
      <span class="cb-movenum">2.</span><span class="cb-move"
        data-uci="g1f3" data-fen="…"><span class="cb-piece"
        data-piece="N">♘</span>f3</span>
      …
    </p>

    <figure class="cb-diagram" data-fen="…" data-stm="b">
      <img src="../Images/dg_0012.svg" alt="Posição após 8…Kxd8"/>
      <figcaption class="cb-diagram-caption">
        <span class="cb-stm-marker" aria-label="Pretas jogam"></span>
      </figcaption>
    </figure>

    <p class="cb-comment">A famosa variante Berlim…</p>

    <p class="cb-line cb-mainline">
      <span class="cb-movenum">9.</span><span class="cb-move">h3</span>
      <span class="cb-move"><span class="cb-piece" data-piece="B">♗</span>d7</span>
      <span class="cb-variation cb-depth-1">(<span class="cb-movenum">9…</span><span
        class="cb-move">…</span> <span class="cb-nag" data-nag="14">⩲</span>)</span>
    </p>
  </div>

  <footer class="cb-result">½-½</footer>
</section>
```

Atributos `data-*` são o que torna o livro **editável de volta**: o
ChessBook lê o XHTML e reconstrói a partida sem precisar do PGN original.

### 7.3 Templates e folhas de estilo

`layout/templates/` + `layout/styles/`

| Template | Descrição |
|---|---|
| `nic-classic` | New In Chess — livros de aberturas/partidas |
| `nic-yearbook` | Denso, survey de abertura, muitas variações |
| `informator` | Chess Informant — quase só notação, mínimo texto |
| `everyman` | Everyman Chess — mais prosa, diagramas maiores |
| `quality-chess` | Quality Chess — exercícios, soluções ao fim |
| `puzzle-book` | Livro de exercícios: diagrama + enunciado + solução oculta |
| `tournament-bulletin` | Boletim: tabelas de classificação + partidas |

Cada template = `book.xhtml.j2` + `game.xhtml.j2` + `style.css` +
`template.json` (metadados, opções expostas na UI, fontes requeridas).

CSS crítico (extrato de `nic-classic`):

```css
.cb-game            { page-break-inside: auto; margin: 1.4em 0 2em; }
.cb-game-header     { page-break-inside: avoid; page-break-after: avoid;
                      border-left: 3px solid currentColor; padding-left: .6em; }
.cb-name            { font-variant: small-caps; font-weight: 700; }
.cb-elo             { float: right; font-size: .82em; opacity: .75; }
.cb-mainline        { font-weight: 700; text-indent: 0; orphans: 2; widows: 2; }
.cb-movenum         { font-weight: 700; white-space: nowrap; }
.cb-move            { white-space: nowrap; }
.cb-comment         { font-weight: 400; font-style: normal;
                      margin: .35em 0; orphans: 2; widows: 2; }
.cb-variation       { font-weight: 400; font-size: .9em; }
.cb-depth-2         { font-size: .86em; }
.cb-depth-3         { font-size: .84em; font-style: italic; }
.cb-nag             { font-weight: 400; white-space: nowrap; }
.cb-diagram         { page-break-inside: avoid; text-align: center;
                      margin: .9em auto; max-width: 45mm; }
.cb-diagram img     { width: 100%; height: auto; }
.cb-stm-marker      { display: inline-block; width: .5em; height: .5em;
                      border: 1px solid currentColor; }
.cb-diagram[data-stm="b"] .cb-stm-marker { background: currentColor; }
.cb-result          { text-align: right; font-weight: 700; }
.cb-piece           { font-family: "CB Figurine", serif; }
```

### 7.4 Índices gerados

Livros de xadrez profissionais têm índices que ninguém quer fazer à mão:

| Índice | Conteúdo | Chave |
|---|---|---|
| Índice de Jogadores | Sobrenome, Nome → nºs de jogo (brancas em romano, pretas em itálico) | Normalização de nome |
| Índice de Aberturas | Nome ECO → nºs de jogo, agrupado A–E | `core/eco.py` |
| Índice de Partidas | Brancas–Pretas, evento, ano, página | Ordem do spine |
| Índice de Finais | Classificação por material (R+P vs R…) | Detecção de fase |
| Índice de Temas | Táticos/estratégicos, por marcação manual ou NAG | Tags do usuário |
| Índice de Posições | FEN → localização (para pesquisa) | Hash Zobrist |

Gerados como XHTML com âncoras, integrados ao NAV. Reaproveitam
[IndexHTMLWriter.cpp](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/MiscEditors/IndexHTMLWriter.cpp) onde possível.

**Normalização de nomes** é requisito real: `Carlsen, M.`, `Carlsen,
Magnus`, `M. Carlsen`, `CARLSEN Magnus` devem colapsar numa entrada. Usar
tabela de aliases editável pelo usuário, persistida no projeto.

### 7.5 Pipeline de build

```
PGN(s) + config do projeto
  ├─ 1. parse → Game[]                                  (M1)
  ├─ 2. classificar ECO, normalizar nomes               (M1)
  ├─ 3. agrupar em capítulos (regra configurável)
  ├─ 4. resolver pontos de diagrama:
  │       a) marcador {[#]} do PGN
  │       b) inserções manuais do usuário
  │       c) regra automática (a cada N lances / a cada
  │          variação crítica / ao fim de cada comentário longo)
  ├─ 5. renderizar diagramas + deduplicar por hash      (M3)
  ├─ 6. aplicar template → XHTML por capítulo           (M5)
  ├─ 7. gerar índices                                   (M5)
  ├─ 8. gerar NAV + NCX                                 (Sigil)
  ├─ 9. embutir/subsetar fontes                         (M3/fontTools)
  ├─ 10. montar OPF, escrever no FolderKeeper           (Sigil)
  └─ 11. validar (epubcheck + validador de xadrez)      (M6)
```

Reversível: o PGN de origem é guardado em `OEBPS/chess/games/*.pgn`
(media-type `application/x-chess-pgn`), de modo que o livro é
regenerável. Opção de remover na exportação final.

### 7.6 Requisitos de desempenho

- Livro de 100 partidas com 250 diagramas: build completo em **< 30 s**
- Rebuild incremental (uma partida alterada): **< 2 s**
- Livro de 1.000 partidas: **< 5 min**, uso de memória < 1,5 GB

---

## 8. Módulo M6 — Validação e relatórios

Plugin do tipo `validation` + relatórios nativos.

### 8.1 Validador de xadrez

| Verificação | Severidade |
|---|---|
| Lance ilegal na linha principal ou variação | Erro |
| FEN inválida em `data-fen` | Erro |
| `data-fen` do diagrama incoerente com a posição na linha | Erro |
| Diagrama referenciando SVG inexistente | Erro |
| Fonte de xadrez usada mas não embutida | Erro |
| Fonte proprietária embutida sem licença declarada | Aviso |
| Notação em idioma inconsistente no livro | Aviso |
| Resultado do header ≠ resultado da linha de lances | Aviso |
| ECO do header ≠ ECO derivado | Aviso |
| Nome de jogador não normalizado (variante detectada) | Aviso |
| Diagrama sem `alt` | Aviso (acessibilidade) |
| Partida duplicada no livro | Info |
| Diagrama duplicado (mesma FEN, arquivos distintos) | Info |

Resultados no `ValidationResultsView` já existente, com duplo-clique
levando à linha.

### 8.2 Relatórios

Novos widgets em [Dialogs/ReportsWidgets/](https://github.com/DarcioAlberico/ChessBook-Studio/tree/f52b3a29b/src/Dialogs/ReportsWidgets):

- **Partidas** — nº, jogadores, ECO, lances, diagramas, tamanho
- **Diagramas** — miniatura, FEN, onde é usado, formato, bytes
- **Notação** — contagem de símbolos/NAGs, idioma detectado
- **Fontes de xadrez** — quais são usadas, onde, licença, se embutidas

---

## 9. Módulo M7 — UI nativa

### 9.1 ChessDock

Dock lateral (padrão dos docks do Sigil, ver `ClipsWindow`), com:

- **Tabuleiro interativo** (`BoardWidget`) — arrastar peças, modo setup, girar, copiar FEN, colar FEN
- **Lista de lances em árvore** (`MoveListWidget`) — variações recolhíveis, clique navega, teclado ←/→/↑/↓
- **Barra de navegação** — início, ‹, ›, fim, girar, +diagrama
- **Faixa de avaliação** (Fase 6)

Sincronização bidirecional: cursor no XHTML sobre um `.cb-move` →
tabuleiro atualiza (lendo `data-fen`); clique no tabuleiro → cursor salta
para o lance. Esse é o recurso que faz o produto parecer um editor de
xadrez de verdade.

### 9.2 Diálogos

| Diálogo | Função |
|---|---|
| `InsertDiagram` | Montar posição / colar FEN / escolher da partida atual → inserir |
| `DiagramOCR` | Imagem → FEN, com revisão (§6.4) |
| `PgnImportWizard` | Selecionar PGN(s) → filtrar jogos → mapear capítulos → escolher template → construir |
| `ChessFontManager` | Instalar fonte, gerar/editar perfil, testar, ver licença |
| `BookStyleDesigner` | Escolher template, ajustar tamanho de diagrama, idioma da notação, figurina on/off — com preview ao vivo |
| `NotationSettings` | Idioma das peças, figurina, `O-O` vs `0-0`, símbolos de xeque |

### 9.3 PgnTab e PgnResource

Arquivos `.pgn` dentro do livro abrem numa aba própria: editor de texto
com realce de sintaxe (lances, headers, comentários, NAGs) + painel de
tabuleiro sincronizado. Modelo: `MiscTextTab`/`MiscTextResource` +
`CSSHighlighter` como referência de highlighter.

### 9.4 Preview ao vivo

`ViewPreview` já usa QtWebEngine. Injetar no preview:

- CSS de fallback para as fontes de xadrez, resolvendo `@font-face` a partir das fontes do sistema quando não embutidas
- JS que, ao clicar num `.cb-move`, emite a FEN para o `ChessDock`

### 9.5 Menus

Novo menu de topo **Xadrez**:

```
Xadrez
├─ Inserir Diagrama…                       Ctrl+Shift+D
├─ Inserir Diagrama a partir de Imagem…
├─ Converter Seleção em Diagrama           (seleção = FEN ou lances)
├─ ───────────────
├─ Importar PGN…
├─ Exportar PGN…
├─ Reconstruir Livro a partir do PGN
├─ ───────────────
├─ Notação
│   ├─ Idioma das Peças            ▸
│   ├─ Usar Figurina
│   └─ Converter Notação da Seleção…
├─ Diagramas
│   ├─ Digitalizar Todos os Diagramas…      (lote OCR)
│   ├─ Regerar Todos os Diagramas
│   ├─ Converter Diagramas para SVG
│   └─ Tamanho Padrão do Diagrama…
├─ Índices
│   ├─ Gerar Índice de Jogadores
│   ├─ Gerar Índice de Aberturas
│   └─ Gerar Índice de Partidas
├─ ───────────────
├─ Gerenciar Fontes de Xadrez…
├─ Estilo do Livro…
├─ Validar Xadrez
└─ Análise (Engine)                ▸       (Fase 6)
```

---

## 10. Modelo de projeto e persistência

### 10.1 Onde vive o estado

Três camadas, por ordem de autoridade:

1. **XHTML com `data-*`** — fonte da verdade do conteúdo. `data-fen`,
   `data-uci`, `data-nag`, `data-eco`. Garante round-trip mesmo se todo o
   resto for perdido.
2. **`OEBPS/chess/games/*.pgn`** — PGN original preservado, para rebuild.
3. **`OEBPS/chess/project.json`** — configuração do livro.

```json
{
  "schema": 1,
  "template": "nic-classic",
  "notation": { "language": "pt", "figurine": true,
                "castling": "O-O", "check": "+", "mate": "#" },
  "diagram": { "mode": "svg", "size_mm": 45, "coordinates": false,
               "border": "thin", "piece_set": "merida",
               "side_to_move_marker": true, "auto_every_n_plies": 0 },
  "fonts": { "figurine": "merida", "text": "source-serif-4",
             "embed": ["merida", "source-serif-4"] },
  "indexes": ["players", "openings", "games"],
  "player_aliases": { "Carlsen, Magnus": ["Carlsen, M.", "CARLSEN Magnus"] },
  "chapters": { "rule": "by-header", "header": "Event" }
}
```

`project.json` entra no manifest com media-type `application/json`. Não
referenciado pelo spine → é *foreign resource*, aceito pelo epubcheck.
Opção "exportação limpa" remove `chess/` inteiro do EPUB final.

### 10.2 Novos media types

Registrar em [MediaTypes.cpp](https://github.com/DarcioAlberico/ChessBook-Studio/blob/f52b3a29b/src/Misc/MediaTypes.cpp):

| Ext | Mimetype | Grupo | Recurso |
|---|---|---|---|
| `pgn` | `application/x-chess-pgn` | `Chess` | `PgnResource` |
| `fen` | `text/x-fen` | `Chess` | `MiscTextResource` |
| `epd` | `text/x-epd` | `Chess` | `MiscTextResource` |

Novo grupo `Chess` no `BookBrowser` com ícone próprio.

---

## 11. Qualidade

### 11.1 Estratégia de testes

O núcleo Python é testável sem Qt — é o principal motivo da arquitetura híbrida.

| Camada | Ferramenta | Cobertura alvo |
|---|---|---|
| `core/` | pytest | ≥ 95% |
| `render/` | pytest + comparação de imagem (SSIM ≥ 0.99) | ≥ 90% |
| `vision/` | pytest contra corpus rotulado | metas §6.6 |
| `layout/` | pytest + snapshot de XHTML + epubcheck | ≥ 85% |
| C++ | teste manual + smoke automatizado | — |

### 11.2 Corpus de teste a construir

- **PGN**: 50 arquivos patológicos — variações profundas, encodings, comentários com chaves aninhadas, jogos truncados, Chess960, 10.000 jogos num arquivo
- **Diagramas**: ≥ 500 imagens rotuladas com FEN verdadeira, distribuídas entre screenshot digital / PDF vetorial / scan 300 dpi / scan 150 dpi degradado
- **EPUBs de referência**: 5 livros produzidos, validados no epubcheck e testados em Apple Books, Kobo, Kindle Previewer, Calibre, Thorium

### 11.3 Compatibilidade de leitores — matriz obrigatória

Cada release valida os 5 templates em: Apple Books (iOS/macOS), Kobo,
Kindle Previewer 3 (KFX + KF8), Calibre, Thorium Reader, Google Play
Books. Registro do que degrada e para quê.

---

## 12. Riscos

| Risco | Impacto | Mitigação |
|---|---|---|
| **Fontes proprietárias (TTFritz, Informator)** — usuário embute sem direito | Legal, alto | Nunca empacotar; aviso explícito no export; oferecer conversão para SVG; registrar licença declarada |
| Leitores ignoram `@font-face` → diagramas quebrados | Produto, alto | SVG como padrão; fallback em cascata (§5.6); matriz de leitores |
| Acurácia da visão abaixo do prometido em scans ruins | Produto, médio | Metas por cenário (§6.6); UI de revisão obrigatória; nunca inserir sem confirmação |
| `numpy` (~20 MB) infla o instalador em 3 plataformas | Build, médio | Avaliar carga preguiçosa; visão como componente opcional no instalador |
| Divergência do upstream Sigil (rebase caro) | Manutenção, alto | Isolar o código novo em `src/Chess/` e `python3lib/sigil_chess/`; tocar arquivos existentes o mínimo possível (lista em §2.3 do ROADMAP); rebase mensal |
| Templates "parecidos com NiC" gerarem reclamação de trade dress | Legal, baixo | Reproduzir convenções tipográficas do gênero, não a identidade visual da editora; não usar nome/marca/fontes da New In Chess; nomear templates de forma genérica no produto final |
| Escopo do editor de xadrez competir com ChessBase | Produto, médio | Foco explícito: **produzir livros**, não analisar/gerenciar bases |

---

## 13. Fora de escopo (v1)

- Reconhecimento de fotos de tabuleiro físico
- Gerenciamento de base de dados de partidas (ChessBase/Scid)
- Torneios, emparceiramento, cálculo de rating
- Saída para impressão profissional (PDF/X, CMYK) — avaliar em v2
- Edição colaborativa em tempo real
- Xadrez variantes além de Chess960 (Crazyhouse, Atomic, Shogi, Go)
