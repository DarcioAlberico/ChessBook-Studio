# Guia do ChessBook Studio

> Referência do que existe e do que cada coisa faz.
> Para um percurso do começo ao fim, comece pelo [TUTORIAL.md](TUTORIAL.md).

O ChessBook Studio é um editor de EPUB derivado do
[Sigil](https://sigil-ebook.com), com xadrez dentro. Este guia cobre só o xadrez; o
que o resto faz diferente do Sigil está no [roteiro](studio/ROADMAP.md).

---

## O menu Xadrez

| Entrada | O que faz |
|---|---|
| **Inserir Diagrama…** `Ctrl+Shift+D` | Monta uma posição e a insere depois do parágrafo do cursor. Abre na posição que o painel está mostrando. |
| **Converter Seleção em Diagrama** | Aceita uma FEN selecionada no texto. Só FEN: uma sequência de lances não diz de que posição parte, e supor o início da partida produziria um diagrama de outra posição em silêncio. |
| **Pôr Diagramas nas Marcas [[FEN: ...]]** | Escreva `[[FEN: posição]]` no texto, onde quer cada diagrama, e troque todas as marcas de uma vez. Vale para o livro inteiro, ou para os capítulos selecionados se houver mais de um. Uma posição que não pode ser lida fica como está, e o programa diz qual é. |
| **Copiar Posição como FEN** | A posição do tabuleiro, para a área de transferência. |
| **Importar PGN…** | O assistente de importação. Também acionado por **Arquivo > Abrir** num `.pgn`. |
| **Exportar PGN…** | Grava as partidas que o livro carrega. Não remonta a partir dos capítulos — isso perderia todo cabeçalho que o layout não imprime. |
| **Reconstruir Livro a partir do PGN** | Refaz capítulos, diagramas e índices, reaproveitando as partidas que não mudaram. Num livro traduzido que voltou sem o PGN, recupera os cabeçalhos e põe o diagrama que falta em cada partida. |
| **Traduzir Livro…** | Traduz a prosa do livro aberto (parágrafos, títulos, sumário, comentários) e deixa o resultado no próprio livro; lances, cabeçalhos, diagramas e marcação ficam como estão. Ver [Traduzir o livro aberto](#traduzir-o-livro-aberto). |
| **Traduzir PGN…** | Traduz os comentários das partidas de um arquivo e grava outro. Não precisa de livro aberto. |
| **Salvar Livro Como ▸ Arquivo HTML único** | Um arquivo só, autocontido: estilos embutidos, diagramas embutidos, nada a buscar. |
| **Salvar Livro Como ▸ Pasta de HTML** | A árvore sem o empacotamento EPUB, com `index.html` na porta. |
| **Salvar Livro Como ▸ PDF…** | Grava o livro inteiro num PDF, no tamanho de papel escolhido, com páginas numeradas e marcadores. Ver [Salvar como HTML e PDF](#salvar-como-html-e-pdf). |
| **Glossário e chaves…** | As palavras que a tradução deve trocar, e as chaves dos serviços de tradução. |
| **Ler Diagrama de Imagem…** | Uma imagem → FEN, com revisão. |
| **Ler Todos os Diagramas do Livro…** | Em lote, **do pior para o melhor**. Só a imagem que você conferiu e aprovou dá lugar ao diagrama. |
| **Analisar Posição** · **Analisar Partida…** | A opinião de um motor UCI instalado nesta máquina. Ver [Motor](#motor). |
| **Gerenciar Fontes de Xadrez…** | Quais fontes existem aqui e quais realmente desenham. |
| **Motor de Xadrez…** | Escolher o motor, também um recém-instalado. |
| **Estilo do Livro…** | Modelo, diagramas, notação, índices e capítulos. **Página de exemplo** mostra a primeira partida no navegador, sem mudar o livro. |
| **Validar Xadrez** | Checa o xadrez, não o XML. |
| **Girar Tabuleiro** · **Mostrar Painel de Xadrez** | |
| **Diagnóstico…** | O que o Python dos plugins realmente carregou. Primeira parada quando um plugin não funciona. |

---

## O painel de xadrez

Ao lado do código. **Mostrar Painel de Xadrez** o abre, e abrir um `.pgn` também.

**Tabuleiro.** Arraste peças, ou use o teclado: as setas movem um cursor de
casa, **Espaço** pega e larga a peça, **Escape** cancela, **Home**/**End** vão a
a1 e h8. As setas seguem a *tela* — girar o tabuleiro não inverte o significado
de "direita". Cada casa tem um nome, para quem usa leitor de tela.

O botão **Montar** troca para o modo de montagem: as peças passam a se mover
livremente, e o botão direito numa casa escolhe o que pôr nela.

**Lista de lances.** A árvore com as variações. Um clique leva ao lance; o menu do
botão direito promove, rebaixa e apaga sublinhas.

**FEN.** Copiar, colar, ou digitar e pressionar Enter.

**Faixa de avaliação.** Só quando há um motor. Ver [Motor](#motor), abaixo.

### Sincronização

O tabuleiro mostra a posição do lance em que o cursor está, no capítulo ou num
`.pgn` aberto em aba própria. Um clique na página leva o cursor à letra clicada, e
o tabuleiro vai junto.

---

## Abrir um PGN

Três portas para o mesmo lugar: **Xadrez > Importar PGN…**, soltar um `.pgn` na
janela ou abri-lo junto com o programa.

O arquivo é lido **só pelos cabeçalhos** numa thread de trabalho, então uma base
grande abre em vez de congelar a janela.

O que o parser aceita, além do PGN da especificação: variações aninhadas em
profundidade arbitrária, comentários `{...}` e `;...`, NAGs e símbolos inline,
`[FEN]`+`[SetUp]` para estudos e finais, lances nulos, e os marcadores
proprietários `{[%emt]}`, `{[%clk]}`, `{[%eval]}`, `{[%cal]}`, `{[%csl]}` e o
`{[#]}` de diagrama do ChessBase — todos preservados.

**Um jogo malformado não aborta o arquivo.** Os problemas são coletados e
reportados; o resto entra.

> **Um cuidado que o `python-chess` não toma sozinho.** Ele descarta em silêncio
> tokens de movetext que não entende: `1. e4 Qz9 Nf6` vira `e4, Nf6` sem erro
> algum. Para uma base é irrelevante; para um livro significa publicar a análise
> de um autor com um lance a menos. O parser daqui varre o movetext bruto e
> reporta o que sobrou.

---

## O livro que sai

```
OEBPS/
  Text/          capítulos e índices
  Images/        dg_<hash>.svg — nomeados pelo conteúdo
  Styles/        chessbook.css
  Fonts/         só o que o livro pediu, e só se instalada aqui
  chess/
    games/*.pgn  as partidas de origem
    project.json a configuração do livro
```

Três camadas guardam o estado, por ordem de autoridade:

1. **O XHTML com `data-*`** — `data-fen`, `data-uci`, `data-nag`, `data-eco`. É
   a fonte da verdade, e o que permite ler um livro pronto de volta como
   partida. O contrato está congelado em [MARKUP.md](MARKUP.md).
2. **`chess/games/*.pgn`** — o original, para reconstruir.
3. **`chess/project.json`** — a configuração.

Desmarcar **Manter o PGN dentro do livro** remove a pasta `chess/` da saída. O
livro fica menor e deixa de ser regenerável.

### Preparar um livro para tradução online

Na aba **Livro** do importador, marque **Preparar para tradução online**.
Essa opção protege reversivelmente os valores dos headers com tokens ASCII,
não gera diagramas nem empacota fontes e mantém o PGN protegido dentro do
EPUB. O texto editorial continua disponível para tradução por um serviço
online, enquanto nomes, eventos e demais metadados não são alterados.

Depois de abrir o EPUB traduzido, execute **Xadrez > Reconstruir Livro a partir
do PGN**. O modo de tradução é detectado automaticamente: os headers são
decodificados, a fonte `chessmerida` é selecionada e os diagramas das posições
FEN são gerados novamente. A proteção é obfuscação reversível, não criptografia
para proteger segredos.

---

## Modelos

Nove, e a diferença entre eles é editorial, não decorativa.

| Modelo | Para |
|---|---|
| **Annotated Games** (`nic-classic`) | Coleções de partidas comentadas. O padrão. |
| **Tiered Variations** (`tiered`) | Igual, mas a profundidade da linha se lê no tipo: principal em negrito, comentário romano, variante em itálico, subvariante em itálico e azul. |
| **Flowing Analysis** (`flowing`) | A mesma tipografia, composta como prosa contínua: o lance, sua nota e sua variante dividem o parágrafo, como no PGN. A **segunda** variante do mesmo lance abre parágrafo novo. |
| **Opening Survey** (`nic-yearbook`) | Teoria: o código ECO lidera e os jogadores viram linha de crédito. |
| **Informator** | Quase só notação, texto mínimo. |
| **Instructional** (`everyman`) | Mais prosa, diagramas maiores. |
| **Modern Hardback** (`quality-chess`) | Didático, diagramas grandes. |
| **Exercises** (`puzzle-book`) | Diagrama, enunciado, solução ao fim. |
| **Bulletin** (`tournament-bulletin`) | Compacto, sem ornamento. |

Todos usam o **mesmo vocabulário de classes**, verificado por teste. Trocar de
modelo troca o CSS, não a marcação.

Sobre o `flowing`, uma consequência prática: nele o comentário é um `span`
dentro do parágrafo, não um `<p>` próprio, e o parágrafo carrega `cb-run-in`
para que uma folha de estilo consiga distinguir. O diagrama continua quebrando
o parágrafo — uma figura é bloco em HTML e nenhum modelo muda isso. Ver
[MARKUP.md](MARKUP.md#run-in-prose).

---

## Índices

Seis, e nenhum deles é uma lista que alguém queira fazer à mão.

| Índice | Chave |
|---|---|
| Jogadores | Nomes normalizados: `Carlsen, M.` funde com `Carlsen, Magnus` |
| Aberturas | ECO **por posição**, então transposições classificam juntas |
| Partidas | Ordem do livro |
| Finais | Material (`R+P vs R`), lado mais forte primeiro |
| Temas | Marcação do autor, NAGs, ou derivação |
| Posições | Hash Zobrist — a mesma posição por duas ordens de lances é **uma** entrada |

Sobre temas, uma limitação que vale conhecer: **"sacrifício" não é derivável**.
Material entregue e devolvido seis lances depois é uma combinação; entregue e
perdido é um erro. O tema só entra quando um humano o marcou — por marcador ou
pelos NAGs de compensação. Cada tema registra sua origem, então o índice
distingue o que o autor disse do que a posição prova.

---

## Diagramas

Três modos, escolhidos em **Estilo do Livro**:

- **`svg`** — vetorial, funciona em todo lugar. O padrão, e o que usar sem um
  motivo para o contrário.
- **`font`** — o diagrama vira texto numa fonte de xadrez. Reflui, escala com o
  tamanho de fonte do leitor, e pesa uma fração. Depende de o leitor honrar
  `@font-face`.
- **`font-with-svg-fallback`** — o modo fonte com um SVG oculto atrás, que
  aparece onde a fonte não carrega.

O ganho do modo fonte **depende de as posições serem distintas**: com 200
posições diferentes ele é 4,5× menor; um livro de aberturas que repete a mesma
tabiya pode ser menor em SVG, porque os SVGs são deduplicados por conteúdo e os
diagramas de fonte são inline.

Ver [FONTS.md](FONTS.md) para as fontes e suas licenças.

### Ler diagramas de imagens

**Xadrez > Ler Diagrama de Imagem…** faz o caminho inverso: uma
imagem de diagrama vira FEN.

A revisão é obrigatória por desenho. Casas incertas aparecem em âmbar e se
corrigem por clique; cada campo é rotulado como **lido** ou **inferido**, porque
uma imagem fornece **apenas** o posicionamento — o lado a jogar e os direitos de
roque não estão nela e são deduzidos.

Em lote, a lista vem ordenada **do pior para o melhor**: os seis diagramas
duvidosos de um livro de duzentos ficam no topo. Nada vem aprovado. *Conferir…* abre um
por um, com a imagem ao lado do que foi lido:

- **A posição está certa** (ou `Enter`) aprova e vai ao próximo; **Deixar este como está**
  passa adiante sem aprovar.
- *Orientação* gira o tabuleiro sem perder o que você já corrigiu. Sem letras e números em
  volta, nada na imagem diz de que lado o diagrama é visto. O programa supõe as brancas
  embaixo, a não ser que os peões e os reis mostrem com clareza o contrário, e avisa que
  supôs.
- Se o tabuleiro foi achado no lugar errado, desenhe um retângulo em volta dele.

*Substituir os aprovados* troca as imagens. Cada troca é um passo do *Desfazer* do capítulo,
e as imagens continuam no livro.

#### Livros digitalizados

Não há nada para instalar ou escolher. O programa compara cada diagrama com as peças que ele
mesmo desenha e com as das fontes de xadrez, e passa os outros à rede treinada do
ChessVisionOFF. Ela lê diagramas impressos de muitos livros, também em páginas tortas,
escuras, com ruído ou em baixa resolução. Tudo é feito no seu computador.

Se a imagem está de cabeça para baixo e o programa não percebeu, marque *A imagem está de
cabeça para baixo* na janela de conferir.

Confira também os que não têm casa em âmbar. Em 600 diagramas de teste, a rede leu 572 por
inteiro, mas 14 dos 28 errados não tinham nenhuma casa marcada.

---

## Motor

O ChessBook **não embarca motor nenhum**. Ele procura um UCI no `PATH`, nos
lugares onde os instaladores põem, e em `~/.chessbook/engines/`; ou você aponta
em **Xadrez > Motor de Xadrez…**.

Sem motor, o painel diz que nenhum foi encontrado e em que pasta pôr um.

**Analisar Posição** liga a faixa de avaliação no painel: o número, a barra e as
melhores linhas. Duplo-clique numa linha joga o primeiro lance dela.

**Analisar Partida…** passa pela partida inteira, uma posição por vez, com
progresso e cancelamento. As sugestões são **oferecidas, não aplicadas**: marque
o que quiser e o resto não acontece.

Como os julgamentos são medidos: em **porcentagem de vitória**, não em
centipeões. Três peões jogados fora na igualdade valem 25 pontos; a partir de +9
valem 6. Um limiar em centipeões chamaria os dois de erro grave, e nenhum
anotador chama.

---

## Salvar como HTML e PDF

Os três saem do **mesmo** documento montado. No Windows, o PDF é gravado direto
no arquivo que você escolher. Antes, uma janela pergunta o tamanho do papel (A4,
A5, B5, 16 × 23 cm, Carta ou 6 × 9 polegadas), se as páginas são numeradas e se
cada capítulo começa em página nova. Os títulos dos capítulos e as entradas do
sumário viram os marcadores do PDF, e os links de um capítulo para outro continuam
funcionando.

No Linux e no Mac, abre-se o diálogo de impressão: escolha nele salvar como PDF
ou imprimir em arquivo.

**O PDF não é para gráfica.** É RGB, sem sangria, sem marcas de corte e sem
perfil de cor — um PDF para ler na tela e imprimir em casa. Quem precisa de
PDF/X precisa de outra coisa, e a §13 do [SPEC](SPEC.md) põe isso fora da 1.0.

## Relatórios

**Ferramentas > Relatórios** (`Ctrl+Shift+R`): partidas, diagramas, notação e
fontes de xadrez, entre os outros. Tudo exportável em CSV.

O relatório de **Notação** responde uma pergunta que parece simples e não é: em que
idioma este livro está escrito? A resposta certa vem de **interseção** — se
nenhum idioma explica todos os lances, o livro mistura. Perguntar lance a lance
não funciona: `C` é o cavalo em português, espanhol e francês.

---

## Automação

Cinco passos de xadrez ficam disponíveis no editor de listas do menu **Automação**:

| Passo | O que faz |
|---|---|
| `ChessValidate` | Checa o xadrez. **Erros param a execução; avisos não.** |
| `ChessRegenerateDiagrams` | Renderiza tudo de novo com as configurações atuais. |
| `ChessRebuildBook` | Reconstrói a partir do PGN que o livro carrega. |
| `ChessInsertDiagrams` | Põe um diagrama no lugar de cada marca `[[FEN: ...]]`. |
| `ChessTranslateBook en pt` | Traduz o livro, aqui do inglês para o português. |

Em `ChessTranslateBook`, os idiomas vêm depois do nome do passo. O serviço pode vir
depois deles: `google`, `ollama`, `deepl` ou `google-cloud`. Sem ele, vale o último que você
usou na janela, ou o de `translator.json`. A lista não pergunta nada, e com um serviço que
não é o `ollama` o texto do livro vai para a internet.

Um aviso não para a execução de propósito: é o livro discordando de si mesmo de
um jeito que uma pessoa tem de arbitrar, e parar toda noite por causa de um
ensinaria todo mundo a tirar o passo do pipeline.

---

## Plugins

Os plugins do Sigil rodam no programa, pelo menu **Extensões**. O xadrez não precisa de
nenhum. Os seis que este projeto tinha saíram, porque o programa faz o trabalho deles:

| Plugin | O que usar agora |
|---|---|
| `ImportPGN` | **Xadrez > Importar PGN…** |
| `BuildBook` | **Xadrez > Reconstruir Livro a partir do PGN** |
| `InsertDiagram` | **Xadrez > Pôr Diagramas nas Marcas [[FEN: ...]]** |
| `ValidateChess` | **Xadrez > Validar Xadrez** |
| `TranslateBook` | **Xadrez > Traduzir Livro…** |
| `TranslatePGN` | **Xadrez > Traduzir PGN…** |

Uma lista de automação que chama `BuildBook`, `InsertDiagram`, `ValidateChess` ou
`TranslateBook` continua valendo. Um plugin seu, em Python, pode usar o núcleo de xadrez com
`import sigil_chess`.

---

## Traduzir

### Traduzir o livro aberto

**Xadrez > Traduzir Livro…** traduz o EPUB que está aberto, arquivo por arquivo,
e deixa o resultado no próprio livro — salve-o se gostar do que viu. A janela pede
o idioma de origem (sugere o do alfabeto do livro, ou o `dc:language`), o de
destino, o serviço e, quando os dois idiomas têm notação conhecida, se deve
**converter as letras das peças na prosa** (`Кf3` → `Cf3` num livro russo). Se
houver capítulos selecionados no navegador do livro, oferece traduzir só esses. **Cancelar** no meio deixa o livro como estava, e cada capítulo traduzido
pode ser desfeito. Numa lista de automação, é o passo `ChessTranslateBook`.

O que ele traduz: parágrafos, títulos, itens de lista, células de tabela, o
`<title>` de cada arquivo, a navegação (sumário) e os comentários *run-in*
(`span.cb-comment`) dentro das linhas de lances. As tags inline (`<i>`,
`<a>`, `<em>`…) viajam como sentinelas e voltam ao lugar.

O que ele nunca toca: o cabeçalho da partida (nomes de jogadores, evento,
local), os lances marcados pelo construtor (`cb-move`, `cb-movenum`,
`cb-nag`, `cb-piece`), diagramas, `pre`/`code`, scripts, SVG, o snapshot
oculto e todos os atributos. Um bloco só de lances nem é enviado. O idioma
dos lances marcados é escolhido ao construir o livro, não aqui.

Como **Traduzir PGN…**, ele usa lotes, o glossário, a memória de tradução e
grava um relatório de QA em `%APPDATA%\ChessBook Studio\reports\`. Um bloco
cuja resposta volte com uma sentinela a menos, a mais ou com as tags fora de
ordem fica no idioma original e entra no relatório; nada quebra a marcação.
`dc:language` e o `lang` de cada arquivo passam para o idioma de destino.

Limites conhecidos: atributos `alt`/`title` e o `dc:title` do livro não são
traduzidos.

### Traduzir os comentários de um PGN

**Xadrez > Traduzir PGN…** pede o PGN, o idioma de origem e o de destino, e grava
um PGN novo (sugere `livro_pt.pgn`, ao lado) mais um relatório
(`livro_pt.qa.txt`). Serve
para traduzir **antes** de construir o livro. Não exige chave nem pacote
extra: usa o endpoint público do Google Translate.

O que os dois fazem que um tradutor comum não faz:

- **A notação nunca passa pelo serviço.** Cada lance, número de lance, NAG e
  `[%...]` vira um sentinela antes do envio e volta byte a byte depois; se o
  serviço engoliu, duplicou ou inventou um, aquele trecho fica no idioma
  original e entra no relatório — o livro inteiro não para por causa dele.
- **Lotes.** Dezenas de trechos viajam numa requisição só; uma resposta
  que não se separa de volta é refeita trecho a trecho. Um livro de
  3.000 comentários custa algumas dezenas de requisições, não 3.000.
- **Memória de tradução** em `%APPDATA%\ChessBook Studio\translation_cache.sqlite3`,
  por par de idiomas: rodar de novo o mesmo livro (ou o mesmo trecho em
  outro livro) não custa requisição.
- **Glossário** em `%APPDATA%\ChessBook Studio\glossary.txt`, criado na primeira
  execução com o formato explicado dentro dele. Regras `cleanup` mexem no
  original antes do envio, `automatic` na tradução ao voltar, `suggestion`
  só avisam. O programa já traz terminologia de xadrez (inglês → pt, es, fr,
  de, it, ru); uma regra sua com o mesmo padrão e escopo substitui a dele.
  **Xadrez > Glossário e chaves…** muda as suas regras sem abrir o arquivo, e os
  seus comentários nele ficam. Uma regra `automatic` nova vale também para o que
  já está na memória de tradução.
- **Relatório de QA**: tradução quase igual ao original, símbolo de avaliação
  ou NAG perdido, sugestão do glossário cujo padrão ainda está na tradução
  (*White*, *rook*) e terminologia suspeita (*check* → *cheque*, *file* →
  *arquivo*, *pin* → *alfinete*, *move* → *mudança*).
- Declare o idioma de origem em vez de `auto`: um trecho curto ("Ng5!",
  "Diagram") é pouco texto para o serviço adivinhar.
- **Quatro serviços, escolhidos num diálogo.** *Google Translate* gratuito
  (sem chave; é o que bloqueia o endereço por um tempo depois de uso pesado);
  **Ollama local** (aparece quando o Ollama está rodando: sem cota, sem rede,
  ~1 s por bloco no `gemma4:e4b`, marcadores conferidos e refeitos, e a
  qualidade nos testes foi igual ou melhor que a do Google — "após o lance"
  onde o Google disse "após a mudança"); *DeepL* e *Google Cloud* oficiais,
  para quem puser a chave em **Xadrez > Glossário e chaves…** (ela fica em
  `%APPDATA%\ChessBook Studio\translator.json`, sem cifra).
  A memória guarda as traduções de cada serviço separadas (`pt@ollama`).
- **HTTP 429 é espera, não falha.** O endpoint público bloqueia o endereço
  por alguns minutos depois de uso pesado (o outro tradutor na mesma máquina
  conta). O plugin espera — 20 s, 40 s, 80 s… até 5 min por vez, 15 min no
  total — mostrando a contagem no diálogo; Cancelar interrompe. Um bloco que
  falhou fica exatamente como estava, e uma execução abortada não altera o
  livro; o que foi traduzido está na memória e a próxima execução o
  reaproveita.

No PGN traduzido a notação fica em inglês, como todo o resto do modelo; o
idioma da notação é escolhido na hora de construir o livro.

---

## Quando algo não funciona

**Comece pelo Diagnóstico.** **Xadrez > Diagnóstico…** diz a versão do núcleo e
quais dependências o Python dos plugins realmente carregou. O que falta aparece aqui
com nome, e não como um `ImportError` dentro de um diálogo. As janelas de xadrez não
dependem dele.

| Sintoma | Causa provável |
|---|---|
| O painel diz que não há motor | Nenhum motor UCI encontrado. **Motor de Xadrez… > Testar**. |
| Diagramas em branco no leitor | Modo `font` num leitor que ignora `@font-face`. Use `font-with-svg-fallback` ou `svg`. |
| Uma fonte de xadrez não desenha nada | Fonte com cmap de símbolo. **Gerenciar Fontes de Xadrez** mostra quais realmente desenham. |
| `Analisar Partida…` diz que não há partida | O cursor não está dentro de uma partida num `.pgn`. |
| Um lance sumiu de uma partida importada | Token que o parser não leu. O relatório da importação o nomeia. |

---

## Leituras

- [TUTORIAL.md](TUTORIAL.md) — o percurso completo
- [MARKUP.md](MARKUP.md) — o contrato de classes CSS
- [FONTS.md](FONTS.md) — fontes de xadrez, modos e licenças
- [LICENSES.md](LICENSES.md) — o que se pode distribuir
- [BUILD.md](BUILD.md) — compilar
- [studio/ROADMAP.md](studio/ROADMAP.md) — o que muda em relação ao Sigil
- [SPEC.md](SPEC.md) e [ROADMAP.md](ROADMAP.md) — o desenho e o estado
