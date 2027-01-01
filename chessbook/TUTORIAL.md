# Do PGN ao livro publicado em vinte minutos

> Um percurso completo, do arquivo de partidas ao EPUB validado.
> Nada aqui é opcional para o resultado, e nada aqui é longo.

Você vai precisar de um `.pgn` com algumas partidas. Se não tiver um à mão,
qualquer base pública serve; o percurso é o mesmo com três partidas ou com
trezentas.

---

## 1 · Abrir o PGN · 2 minutos

**Xadrez > Importar PGN…**, e escolha o `.pgn`.

Não é preciso converter nada antes. O ChessBook lê o arquivo, detecta a
codificação — UTF-8, UTF-8 com BOM ou Latin-1 de uma exportação antiga do
ChessBase, que é onde os nomes de jogadores estragam quando se erra — e abre o
assistente de importação.

O assistente tem duas abas.

**Partidas** lista o que há no arquivo, lido **só pelos cabeçalhos**, para que
uma base de cinco mil partidas apareça em vez de travar a janela. Os filtros da
faixa **Mostrar apenas** são acumulativos:

| Campo | Efeito |
|---|---|
| **Jogador:** | qualquer partida em que o nome apareça de um dos lados |
| **Evento:** | trecho do nome do evento |
| **ECO:** | `B90`, ou só `B` para o volume inteiro |
| **Rating mínimo:** | **os dois** jogadores precisam alcançá-lo |
| **De/Até o ano:** | intervalo fechado |

Depois de filtrar, **Marcar as partidas exibidas** seleciona só o que sobrou
— é o par de botões que torna "quero as partidas do Carlsen contra a Siciliana
depois de 2015" um trabalho de vinte segundos.

**Livro** é onde o livro é decidido. Vale parar aqui trinta segundos:

- **Modelo** — nove deles; comece por *Annotated Games*. Se quiser que a
  profundidade de cada linha se leia no tipo — variante em itálico,
  subvariante em itálico e azul — escolha *Tiered Variations*; e se quiser isso
  composto como prosa contínua, com a nota e a variante no mesmo parágrafo do
  lance, *Flowing Analysis*.
- **Diagramas > Modo** — deixe em *Vector images — works everywhere* até ter um
  motivo para mudar. A [seção sobre modos de diagrama](FONTS.md#choosing-a-diagram-mode)
  explica quando não deixar.
- **Diagramas > Automático a cada** — *only where asked* respeita os marcadores
  `{[#]}` que o PGN já traz. Se o seu PGN não tem nenhum, ponha 10 ou 12 lances
  para o livro não sair sem diagrama nenhum.
- **Notação > Idioma das peças** — quinze idiomas. O padrão segue o idioma do
  livro.
- **Capítulos** — *Agrupar por uma tag do PGN* com `Event` é o que transforma um
  arquivo de torneios em um livro com capítulos.

**Importar.** O livro aparece montado: capítulos, índices, diagramas e o PGN de
origem guardado dentro dele.

---

## 2 · Olhar o que saiu · 3 minutos

A lista de arquivos, à esquerda, tem em **Outros** o `.pgn` que o livro carrega — não uma cópia morta: é dele que uma reconstrução
parte.

Abra um capítulo: a página dele aparece à direita. Depois abra o `.pgn`: ele abre em aba própria, com realce de sintaxe e um tabuleiro ao
lado que **segue o cursor**. Ponha o cursor depois de `24.Rxd4` e é essa a
posição que aparece. É assim que se revisa uma partida — passando as setas por
ela.

Na página, **clicar num lance põe a posição no painel de xadrez**
(**Xadrez > Mostrar Painel de Xadrez** se ele não estiver visível).

---

## 3 · Acrescentar um diagrama · 2 minutos

Ponha o cursor no parágrafo depois do qual o diagrama deve entrar e use
**Xadrez > Inserir Diagrama…** (`Ctrl+Shift+D`).

O diálogo abre já na posição que o painel de xadrez está mostrando, então
"inserir o que estou vendo" é um clique. O preview **é** o diagrama — os mesmos
bytes, o mesmo renderizador — e não um segundo desenho que concorda por
construção e pode parar de concordar.

Se você tem a FEN em texto no capítulo, selecione-a e use
**Xadrez > Converter Seleção em Diagrama**.

O arquivo SVG é nomeado pelo **conteúdo**, não por ordem: inserir a mesma
posição duas vezes acrescenta um arquivo só, e inserir um diagrama no meio do
livro não renumera os seguintes.

---

## 4 · Conferir o xadrez, não o XML · 3 minutos

**Xadrez > Validar Xadrez.**

Isto não é o epubcheck. Ele checa o *xadrez*: lance ilegal na linha principal ou
numa variação, `data-fen` que não bate com a posição da linha, diagrama
apontando para um SVG que não existe, fonte de xadrez usada e não embutida,
resultado do cabeçalho diferente do resultado impresso, ECO do cabeçalho
diferente do derivado, nome de jogador não normalizado, diagrama sem `alt`.

Os resultados aparecem numa lista, e um duplo-clique leva ao lugar no texto.

**Erros** valem correção antes de publicar. **Avisos** são o livro discordando
de si mesmo de um jeito que uma pessoa tem de arbitrar — não são bloqueio.

---

## 5 · Análise de motor, se você tiver um · 4 minutos

*Pule esta seção se não tiver o Stockfish ou outro motor instalado.*

Se tiver: **Xadrez > Motor de Xadrez…**, aponte para o binário (ou deixe vazio
e ele procura no `PATH` e nos lugares de sempre), e **Testar** confirma que ele
responde.

Com o cursor dentro de uma partida no `.pgn`:

**Xadrez > Analisar Partida…** → **Analisar**.

Uma posição por vez, com barra de progresso e um **Parar** que para. Ao fim,
três abas:

- **Lances** — só o que tem algo a dizer. Cada linha traz o julgamento, quanto
  se perdeu, o lance do motor e o símbolo proposto.
- **Achados** — mate anunciado que não é mate, uma variação que desaba sem que o
  autor tenha dito, um `±` que o motor nega.
- **Diagramas** — as posições em que a partida virou.

**Nada é aplicado sozinho.** Marque o que quiser e **Aplicar Marcados**: os
símbolos entram no `.pgn`, como uma edição só, desfazível com `Ctrl+Z`.

Para a posição em que você está trabalhando, **Xadrez > Analisar
Posição** liga a faixa de avaliação no painel de xadrez.

---

## 6 · Reconstruir e exportar · 3 minutos

Mudou o modelo, o idioma da notação ou o tamanho dos diagramas em
**Xadrez > Estilo do Livro…**? As configurações são gravadas em
`chess/project.json` e valem na próxima reconstrução.

**Xadrez > Reconstruir Livro a partir do PGN** refaz capítulos, diagramas e
índices a partir do PGN que o livro carrega, reaproveitando as partidas que não
mudaram. Um livro de cem partidas reconstrói em cerca de um segundo.

Ali mesmo, **Página de exemplo** mostra a primeira partida com o estilo escolhido, no
navegador, sem mudar o livro.

Depois, **Arquivo > Salvar Como** grava o `.epub`.

Se quiser o livro fora do EPUB, **Xadrez > Salvar Livro Como** dá três saídas:
um **arquivo HTML único** (autocontido — estilos e diagramas dentro dele), uma
**pasta de HTML** para pôr num site, e um **PDF** para ler na tela e imprimir em
casa. No Windows, o PDF é gravado direto; no Linux e no Mac, você o escolhe no diálogo
de impressão. Os três saem do mesmo documento montado.

Se você não quer o PGN dentro do livro final, desmarque **Manter o PGN dentro
do livro** em **Estilo do Livro** e reconstrua. O livro fica menor e deixa de
ser regenerável — é uma troca, não uma melhoria.

---

## 7 · Validar de verdade · 3 minutos

Antes de publicar, rode o **epubcheck** no `.epub` gravado. O ChessBook produz
saída limpa — as vinte e seis combinações de modelo, modo de diagrama, idioma
e índice da suíte passam com **zero erros e zero avisos** — mas o seu livro tem
o seu conteúdo, e é o seu conteúdo que ninguém validou ainda.

O livro também declara a própria acessibilidade: se **todos** os diagramas
carregarem a posição escrita, o pacote diz que ele pode ser lido por inteiro sem
enxergar. Essa afirmação é derivada da marcação publicada, não presumida — e é
mais uma razão para não apagar o `alt` de um diagrama à mão.

---

## O que fazer em seguida

| Quero… | Vá para |
|---|---|
| Reestilizar tudo por CSS | [MARKUP.md](MARKUP.md) — o contrato congelado de classes |
| Entender os modos de diagrama e as fontes | [FONTS.md](FONTS.md) |
| Saber o que posso distribuir | [LICENSES.md](LICENSES.md) |
| Compilar o programa | [BUILD.md](BUILD.md) |
| Ver o que muda em relação ao Sigil | [studio/ROADMAP.md](studio/ROADMAP.md) |
