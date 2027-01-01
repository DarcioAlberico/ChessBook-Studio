# Changelog — ChessBook Studio

## Próxima versão

### Núcleo em Rust

- O núcleo de xadrez (`sigil_chess`) foi reescrito em Rust. Os plugins funcionam do
  mesmo jeito e chamam as mesmas funções.
- Compilar a partir do código-fonte passa a exigir o Rust. Para usar o núcleo em
  Python, rode `python chessbook/tools/build_core.py`.
- As janelas de xadrez não dependem mais do Python; só os plugins dependem dele.
- A lógica dos plugins, a leitura do glossário e a sincronização entre cursor e
  tabuleiro também passaram para o Rust.
- `BuildBook`, num livro traduzido que perdeu o PGN: cada partida recupera os
  cabeçalhos da sua própria cópia. Antes, com a cópia da primeira partida
  danificada, os nomes da segunda iam parar nela; e um capítulo com todos os
  códigos danificados não era recuperado.
- Glossário: um erro fora da lista de regras não impede mais a leitura.
- A conexão com os serviços de tradução, a memória de tradução e a gravação do
  `.epub` também passaram para o Rust. A memória que você já tem continua valendo.
- O `.epub` gravado não leva mais a data de gravação dentro dele: o mesmo livro
  gera sempre o mesmo arquivo.
- Leitura de diagramas: as coordenadas ao lado do tabuleiro são reconhecidas
  também quando a fonte delas não está instalada, e no Linux, onde o programa não
  achava as fontes. Antes, o lado que fica embaixo era deduzido pelas peças.
- Leitura de diagramas: tabuleiros com as casas escuras hachuradas são lidos, com
  moldura e coordenadas ou sem elas. Antes, todas as casas vinham vazias.
- Leitura de diagramas: uma peça de traço fino não some mais quando o recorte do
  tabuleiro cai entre dois pixels. Era o caso do peão branco em casa clara.
- Leitura de diagramas: um rei em xeque diz de quem é a vez. Antes, a posição era
  dada como ilegal, e uma peça lida certa podia ser trocada para corrigi-la.
- Leitura de diagramas: o texto da página perto do tabuleiro não é mais tomado por letras e
  números de coordenadas, o que girava a posição. Coordenadas em páginas com ruído são lidas.
- Leitura de diagramas: sem letras e números em volta, o lado de que o tabuleiro é visto sai
  do lugar dos peões e dos reis, e as pretas só ficam embaixo quando ele é claro. Antes, um
  diagrama digital comum podia sair girado, e um digitalizado visto pelas pretas sempre saía.
- A fonte Chess Alpha ganhou um perfil. Com ela instalada, os diagramas impressos
  nela são lidos, e ela aparece entre as fontes de diagrama do livro.

### Programa novo, em Rust

- O programa em C++ e Qt saiu, e um novo, em Rust, ficou no lugar dele. Os livros, os
  plugins e as preferências são os mesmos. O que ele faz diferente do Sigil está em
  [studio/ROADMAP.md](studio/ROADMAP.md).
- Abre um EPUB, mostra os arquivos, edita o código, mostra a página e salva.
- O editor de código tem números de linha, destaca a tag em que o cursor está e o
  par dela, e continua rápido em capítulos grandes.
- Localizar e substituir no arquivo, nos capítulos, nas folhas de estilo, no OPF,
  no NCX ou só no trecho marcado, com expressões regulares e as mesmas teclas do
  Sigil. Uma substituição em vários arquivos pode ser desfeita de uma vez ou em cada um.
- Desfazer o que mudou o livro inteiro: excluir, renomear, juntar, dividir, restaurar um
  ponto, trocar a capa, os metadados ou o sumário, o que um plugin ou uma lista de
  automação fez. Fica em *Editar*, com `Ctrl+Alt+Z` para desfazer e `Ctrl+Alt+Y` para
  refazer, e vale mesmo depois de salvar, enquanto o livro estiver aberto.
- Os motivos que o núcleo de xadrez e o leitor de XML dão para uma posição, um PGN ou um
  capítulo com erro aparecem em português.
- A página acompanha o cursor, e um clique na página leva o cursor à letra clicada.
- Adicionar, copiar, renomear, mover e excluir arquivos, um ou vários de uma vez.
  Os links dos capítulos, das folhas de estilo, do sumário e do OPF acompanham a
  mudança; o resto de cada arquivo fica como estava.
- Um capítulo que vem do disco traz as imagens, os estilos e as fontes que usa.
- A ordem de leitura muda arrastando os capítulos ou pelo menu *Livro*.
- Livro novo em EPUB 3 ou EPUB 2.
- Fontes ocultadas aparecem na página, e dá para ocultar uma fonte pelo método da
  Adobe ou do IDPF.
- Menu *Ferramentas*: editor de metadados, sumário gerado dos títulos ou editado
  entrada por entrada, página HTML do sumário, capa, índice, e dividir um capítulo
  no cursor ou nos marcadores.
- Menu *Livro*: juntar capítulos, com os links seguindo para o lugar novo, dizer o
  que cada capítulo é (semântica) e escolher a imagem de capa.
- Salvar atualiza a data de modificação do livro, e excluir um capítulo o tira
  também do sumário.
- Menu *Xadrez*: importar um PGN e escolher as partidas, estilo do livro, remontar o
  livro a partir do PGN, e exportar o PGN, uma página HTML, o site em uma pasta ou um PDF.
- No Windows, o PDF do livro é gravado direto no arquivo, sem passar pelo diálogo de
  impressão. Dá para escolher o tamanho do papel, numerar as páginas e começar cada capítulo
  em página nova. Os títulos dos capítulos e as entradas do sumário viram os marcadores do
  PDF, e assim cada partida tem o seu.
- Na página HTML única e no PDF, um link para um capítulo inteiro leva ao começo dele. Antes,
  só funcionavam os links para um ponto do capítulo.
- *Glossário e chaves*, no menu *Xadrez*: as palavras que a tradução deve trocar e as chaves
  do DeepL e do Google Cloud mudam numa janela, sem abrir os arquivos. Os seus comentários no
  arquivo do glossário ficam como estavam.
- Uma palavra nova no glossário vale também para o que já estava na memória de tradução. Antes,
  só valia para o que fosse traduzido dali em diante.
- *Página de exemplo*, no estilo do livro, mostra a primeira partida no navegador antes de
  remontar o livro. *Diagnóstico* diz o que os plugins têm para usar.
- O painel de xadrez mostra a posição do lance em que o cursor está. Na lista de
  lances dá para promover, rebaixar ou excluir uma variante; é uma mudança no texto
  e pode ser desfeita.
- Inserir um diagrama com o tabuleiro montado pelo mouse, pelo teclado ou por um FEN
  selecionado. Ele entra depois do parágrafo do cursor, nunca dentro dele.
- Motor UCI: análise da posição enquanto o cursor anda e análise da partida inteira.
  Só entra no livro o que o autor marcar.
- Ler o diagrama de uma imagem, ou de todas as imagens do livro, conferir as casas
  incertas e trocar as imagens pelos diagramas.
- Ler diagramas de livros digitalizados, também de páginas tortas, escuras, com ruído ou de
  cabeça para baixo. A rede treinada do ChessVisionOFF vem com o programa, sem nada para
  instalar ou escolher.
- Em *Ler todos os diagramas do livro*, nenhuma imagem é mais marcada para troca sozinha. Você
  confere cada uma ao lado do que foi lido, aprova e passa à próxima. Cada troca pode ser
  desfeita em separado, com *Desfazer* no capítulo.
- Ler todos os tabuleiros de uma página digitalizada, e não só um. Cada um aparece na lista e
  é conferido de perto. Os aprovados são redesenhados dentro da própria imagem, no lugar e na
  inclinação em que estavam: o texto e o resto da página ficam. Uma imagem com poucos pixels é
  ampliada, para as peças saírem nítidas.
- Girar a posição lida não apaga mais o que você corrigiu nela.
- As fontes de xadrez voltam a funcionar no programa. *Gerenciar Fontes de Xadrez* e a escolha
  da fonte no estilo do livro vinham vazios, e um livro com diagramas em fonte não era feito,
  nem o que se refaz depois de traduzido. Os diagramas impressos com essas fontes, quando
  instaladas, também voltam a ser reconhecidos.
- Validar o xadrez do livro e ir direto ao problema.
- Verificar o código dos capítulos, com a lista de todos os erros, a linha de cada um e a
  exportação da lista. Validar as folhas de estilo no W3C, com um botão para cada
  uma: nada é enviado sem o clique.
- Reparar todos os capítulos, com ou sem indentação nova. Dá para desfazer em cada um.
- Ortografia: palavras erradas sublinhadas, sugestões no menu do botão direito, ir à
  próxima (F4) e um editor com todas as palavras do livro, que troca uma palavra em
  todos os capítulos. Os dicionários e as palavras ensinadas são os mesmos do Sigil.
- Formatar com os botões, os menus ou as teclas do Sigil: títulos, negrito e os
  outros, alinhamento, listas, recuo, direção do texto, maiúsculas e minúsculas, e
  tirar a formatação. Numa folha de estilo, muda a regra em que o cursor está. O que
  deixaria uma tag sem o par é recusado.
- Pôr no texto uma imagem, um vídeo ou um áudio, um link para qualquer lugar do livro,
  um ID, a tag de fechamento que falta e os caracteres especiais.
- Ir ao destino de um link ou à regra de estilo de uma tag (F3) e voltar.
- Recortes e buscas salvas, em grupos, os mesmos do Sigil. Dá para importar e exportar
  em INI, CSV ou texto, e rodar um grupo inteiro de buscas.
- Antes de substituir tudo, ver cada troca e escolher quais fazer.
- Relatórios (Ctrl+Shift+R) dos arquivos, imagens, estilos, classes, links, caracteres
  e buscas salvas, e também das partidas, dos diagramas, da notação e das fontes de
  xadrez. Dá para filtrar, ordenar, salvar em CSV e ir ao lugar no texto.
- Excluir as imagens, os vídeos, os áudios e os estilos que nada no livro usa. O
  programa mostra a lista e pergunta antes.
- Pontos de verificação do livro, os mesmos do Sigil: criar, descrever, restaurar, ver
  o registro e remover.
- Comparar o livro com um ponto de verificação: quais arquivos mudaram e, em cada um,
  as duas versões lado a lado, com as palavras diferentes marcadas.
- Menu *Extensões*: os plugins do Sigil rodam no programa novo, com o texto do que fazem
  aparecendo na hora e um botão para parar. Dá para adicionar, remover e pôr até dez
  deles em botões.
- *Traduzir livro...*, no menu *Xadrez*, em uma janela do programa, sem plugin nem
  Python: idiomas, serviço, só os capítulos selecionados e troca das letras das peças.
  Dá para cancelar no meio sem mudar o livro e desfazer em cada capítulo. A memória de
  tradução, o glossário e as chaves são os que você já tem.
- *Pôr Diagramas nas Marcas [[FEN: ...]]*, no menu *Xadrez*: cada marca que você escreveu
  no texto vira um diagrama. Um livro traduzido que voltou sem o PGN é recuperado por
  *Reconstruir Livro a partir do PGN*. Antes, os dois precisavam de um plugin.
- *Traduzir PGN...*, no mesmo menu, traduz os comentários das partidas em outro arquivo.
- Menu *Automação*: listas de ferramentas, plugins e buscas salvas que rodam uma depois
  da outra, com um registro no fim. São as mesmas listas do Sigil. Os passos novos
  `ChessInsertDiagrams` e `ChessTranslateBook` põem os diagramas e traduzem o livro sem
  plugin.
- Os seis plugins de xadrez em Python saíram do projeto, porque o programa faz o trabalho
  deles. Os que você já tem instalados no Sigil continuam lá.
- Funções em Python como substituição em *Localizar e substituir*, com um editor delas.
- Reformatar as folhas de estilo, em várias linhas ou uma linha por regra.
- Reestruturar o livro no padrão do Sigil e usar as extensões padrão de arquivo, com os
  links corrigidos.
- Preferências (F5): tema, fontes, cores do código, quebra de linha, versão dos livros
  novos, conserto ao abrir e ao salvar, recursos da internet e scripts na página, idioma,
  entidades preservadas e listas de palavras. Na primeira vez, o que você tinha mudado no
  Sigil é trazido.
- Atalhos: dá para escolher as teclas de cada comando, dos recortes, das extensões e das
  listas de automação. Elas valem também com o cursor na página.
- Menu *Visualizar*: zoom do código, das imagens e da página, também com Ctrl e a roda do
  mouse; ir à próxima aba ou ao próximo arquivo; mostrar ou esconder cada painel.
- Menu *Arquivo*: salvar uma cópia, abrir um dos últimos livros, fechar o livro, imprimir
  o código ou a página, e criar um livro vazio com as pastas que você desenhar.
- Colar algo copiado antes, de uma lista dos últimos 20 textos (Ctrl+Alt+V).
- Um painel de recortes ao lado do texto, com filtro.
- Recortes e papéis ARIA, que dizem a leitores de tela para que serve cada parte.
- Renomear vários arquivos com uma expressão regular, vendo os nomes novos antes.
- Salvar arquivos do livro em uma pasta, ou abri-los em outro programa. O que ele salvar
  volta ao livro.
- Buscas só no arquivo atual, pelo menu *Localizar*.
- Os modelos de capítulo, de estilo e de capa que você tem no Sigil valem aqui.
- Refazer os IDs do manifesto, atualizar os tipos dos arquivos e renumerar as entradas do
  sumário (NCX).
- Vincular folhas de estilo e scripts a vários capítulos de uma vez, na ordem escolhida.
- Ver as informações de um arquivo: tamanho, palavras, idioma, o que ele usa e quem o usa.
- Girar, recortar, redimensionar e copiar uma imagem do livro, e desfazer.
- Um painel com o sumário do livro: um clique leva ao lugar.
- No menu do botão direito do código: ver a imagem da tag em que o cursor está, reparar só
  o capítulo aberto, guardar o texto selecionado como recorte e usar os recortes.
- Uma folha de estilo sua para a página, e a inspeção da página no Windows.
- Menu *Ajuda*.
- A interface nos 20 idiomas do Sigil. O que ele não traduz, como quase todas as janelas
  do xadrez, aparece em inglês fora do português.
- Instalador para Windows, com o Python junto: as extensões, a automação e as funções em
  Python rodam sem o Sigil no computador, e a tradução do livro já vem instalada. Ele
  instala só para o seu usuário, não pede senha de administrador e não mexe no Sigil.
- As duas bibliotecas que os plugins usam para ler páginas e conferir palavras também são
  em Rust. Os plugins não precisam mudar, e uma página com `<html/>` não os derruba mais.
- Linux e Mac: um pacote `.deb` e um arquivo `.tar.xz`, e uma imagem `.dmg` para cada
  processador da Apple, também com o Python junto. No Linux, a página do capítulo agora
  aparece. No Mac, um livro abre pelo Finder, e sair pergunta antes pelas mudanças.
- *Ferramentas de EPUB 3*: atualizar as propriedades do manifesto, gerar ou remover o
  NCX e o Guide, e pôr o Nav na ordem de leitura ou tirar.

### Travadas ao abrir e ao fechar

- Abrir um livro com `content.opf` e `toc.ncx` não derruba mais o programa. A
  pasta "Chess" do painel de arquivos faltava em uma lista interna, e a última
  linha do painel lia memória fora dela.
- Fechar o programa enquanto a pré-visualização ainda carrega também não o
  derruba mais.

### Revisão geral (dezembro de 2026)

**Texto e lances que se perdiam**

- PGN ocidental em `cp1252` com acentos não é mais lido como russo (`José` saía
  `JosГ©`); os plugins usam a mesma leitura do núcleo.
- `}` dentro de um comentário não corta mais o resto da partida ao gravar: as
  chaves viram parênteses. Marcadores (`[%csl]`, `[%cal]`, `[%theme]`) antes do
  primeiro lance e no início de uma variante sobrevivem à gravação.
- *Analisar Partida* não regrava o arquivo quando parte da partida não pôde ser
  lida, e o `TranslatePGN` pergunta antes de traduzir um PGN nessa situação.
- Tradutores: resposta vazia, truncada ou com marcação alterada nunca substitui
  o texto nem entra na memória; `dc:language` só muda com o livro inteiro
  traduzido.
- Parágrafos com `<wbr>` ou com uma marca de página vazia
  (`<span id="p12"/>`) passam a ser traduzidos; antes ficavam sempre no
  original. A marca de página é mantida; o `<wbr>` sai do texto traduzido,
  porque indicava onde quebrar a palavra original.
- Um `}` a mais no PGN não congela mais o programa quando o cursor passa dele.
- Um lance ilegível no fim da partida, ou dois seguidos, também é acusado; antes a
  análise podia regravar a partida sem eles.
- "Ler diagrama da imagem" numa imagem do livro cumpre "Substituir a imagem"; a
  opção não aparece para imagens de fora do livro.
- "Ler todos os diagramas" preserva o `id` do parágrafo da imagem e grava a
  posição também quando a imagem está no meio do texto.
- Finalizar uma tradução devolve vazios os cabeçalhos vazios; saíam impressos
  como `CBH2_0_0_`.
- Exportações (HTML, PDF, PGN) gravam o arquivo inteiro ou deixam o anterior.

**Reconstruir Livro**

- Reconstruir duas vezes dá o mesmo livro: o modo fonte não quebra mais na
  segunda vez e as partidas não se multiplicam. Os PGN lidos viram
  `game_NNNN.pgn`; o que não pôde ser lido por inteiro fica em uma cópia
  `.orig`. PGN e `project.json` listados no manifesto são encontrados.
- Cancelar o seletor de PGN não altera mais o livro.
- **Comentários usam a notação do livro**: `Nf3` sai `Cf3` num livro em
  português, com figurinas quando os lances as usam. O PGN de origem continua em
  inglês. Um comentário já escrito na língua do livro não é tocado.
- Diagramas automáticos não são mais gravados como pedidos do autor (`[#]`), e
  o índice de posições inclui o diagrama inicial das partidas com `[FEN]`.
- Índice de jogadores não junta mais pessoas com a mesma inicial (`Polgar,
  Sofia` e `Polgar, Susan`); `Polgar, S.` só se junta quando há um candidato.
- Folha de estilo e designer preservam `player_aliases` e `fonts.licensed`.

**Validar Livro e relatório**

- Livros em outra notação, modelo corrido e diagramas iniciais não geram mais
  erros falsos; o relatório mostra o nome (não o Elo) e conta só a linha
  principal.

**Motor e reconhecimento de diagramas**

- Dar mate não é mais apontado como "mate perdido"; aceitar uma sugestão
  preserva o `!?` do autor; motores sem MultiPV funcionam.
- Um motor travado é encerrado de verdade, e uma análise por script termina.
- Diagramas PNG com fundo transparente são lidos como impressos em papel branco,
  e o retângulo encontrado dentro de uma região marcada fica no lugar certo.

**No Sigil**

- Um plugin que altera um PGN do livro não derruba mais o programa.
- Trocar uma imagem por diagrama não atinge arquivos de nome parecido
  (`1.png`/`11.png`), não põe `<figure>` dentro de `<p>` e respeita as pastas do
  EPUB.
- Diagramas sugeridos pela análise podem ir para um arquivo XHTML escolhido.
- Enter em um filtro da importação, ou no campo FEN, não aciona mais o botão
  principal. O reconhecimento sem resultado não oferece um tabuleiro vazio.

**Para quem desenvolve**

- `ParseReport.losses` e `"lossless"` no JSON da ponte; `sigil_chess.plugin_ui`
  reúne os diálogos dos plugins; `CACHE_INPUTS_VERSION` 4.
- O ruff passa a checar o pacote `sigil_chess`, que uma exclusão ampla demais
  deixava de fora.
- Um epubcheck que quebra conta como erro na matriz; `package_plugins` gera o
  mesmo zip a partir das mesmas fontes.

### Antes da revisão

- Empacotamento Windows agora inclui temas de ícones `.rcc` e recursos de
  plugins, dicionários, exemplos e traduções.
- Contratos da ponte C++/Python, templates e plugins foram documentados e
  versionados.
- Auditoria periódica de rebase contra o upstream foi adicionada ao CI.
- A matriz de testes e o procedimento de rollback passam a acompanhar cada
  release.
- Tradutores ganham **provedores**: Google gratuito, **Ollama local** (modelo
  configurável, `[[n]]` como marcador — o formato que os modelos copiam melhor —,
  conferência e retentativa com modelo reserva, *thinking* desligado), DeepL e
  Google Cloud com chave; `translator.json` na pasta de dados; diálogo de
  escolha nos dois plugins; memória por serviço.
- Serviço de tradução: um HTTP 429 passa a ser **espera**, não falha — o
  endpoint bloqueia o endereço por minutos depois de uso pesado, e três
  tentativas em segundos nunca atravessavam isso. Espera de 20 s dobrando até
  5 min, orçamento de 15 min por execução, `Retry-After` respeitado, contagem
  regressiva no diálogo de progresso com Cancelar ativo; ritmo base abaixo de
  5 req/s. Bloco que falhou fica **intocado** (nem a notação é convertida);
  `dc:language`/`lang` só mudam quando algo foi traduzido; execução abortada
  não altera o livro (a memória guarda o que foi traduzido).
- Menu **Xadrez > Traduzir Livro…** executa o `TranslateBook` como as outras
  operações do livro (mesmo caminho do *Reconstruir*); um plugin copiado para
  a pasta com o Sigil aberto passa a ser encontrado, e um plugin ausente
  explica como instalá-lo em vez de só avisar na barra de status. Catálogo
  pt-BR completo de novo (479/479), incluindo as duas strings do modo de
  tradução online que estavam pendentes.
- `TranslateBook` 0.1.0 (edit): traduz a prosa do EPUB aberto no Sigil —
  parágrafos, títulos, sumário, `<title>` e comentários *run-in* —
  preservando lances, cabeçalhos, diagramas, `pre`/`code` e atributos; tags
  inline e notação viajam como sentinelas verificadas; a notação na prosa é
  convertida para o idioma de destino (`Кf3` → `Cf3`); `dc:language` e `lang`
  atualizados. Núcleo em `sigil_chess.core.xhtml_translate`; serviço, memória,
  glossário e relatório compartilhados em `sigil_chess.core.translation_service`.
- `TranslatePGN` 0.2.0: tradução em lote com realinhamento, falha isolada por
  comentário (o livro sai mesmo assim, com relatório de QA), disjuntor após
  lotes seguidos sem resposta, retry com backoff e ritmo que reage a 429,
  memória de tradução por par de idiomas, glossário do usuário
  (`cleanup`/`automatic`/`suggestion`, escopo por idioma, prioridade) e
  terminologia de xadrez de semente. Deixa de depender de `deep-translator`.
  Núcleo em `sigil_chess.core.comment_translate`, `glossary` e
  `translation_qa`.
- `TranslatePGN` não derruba mais o lançador de plugins: o 0.1.0 abria os
  diálogos Qt sem criar um `QApplication`, o que aborta o processo
  (`0xC0000409`, "Processo do lançador finalizado com erro").
- Causa raiz dos crashes de plugin (`0xC0000005` em `python314.dll`,
  `PyObject_Malloc`): **PySide6 6.11.0 com Python 3.14.5** derruba o
  interpretador em qualquer diálogo modal deixado aberto por alguns segundos —
  reproduzido fora do Sigil, com o Python do sistema. PySide6/shiboken6 foram
  atualizados para 6.11.2 no bundle e no Python de origem do deploy;
  `native_build.ps1 -Deploy` avisa se encontrar uma versão anterior. O
  `TranslatePGN` grava a pilha de um crash nativo em
  `%APPDATA%\ChessBook Studio\TranslatePGN-crash.log`.
- Higiene de runtime encontrada no caminho: o `PluginRunner` apontava
  `QT_PLUGIN_PATH` do processo do plugin para os plugins Qt **do Sigil** (6.8.2),
  que o Qt **do PySide6** (6.11) carregava. O `PluginRunner` passa a apontar para
  `Lib/site-packages/PySide6/plugins` quando existe, e a ponte `plugin_utils.py`
  dos cinco plugins fixa o mesmo caminho antes de criar o `QApplication`.
- "Processo do lançador finalizado com erro" agora vem com o código de saída
  (decimal e hex NTSTATUS), o significado dos códigos conhecidos, o stderr
  capturado e o caminho do log de crash.

### Compatibilidade

- `BRIDGE_SCHEMA`: 1, sem alteração nesta versão.
- Formato EPUB: sem alteração incompatível.
- Marcação XHTML/CSS: sem alteração incompatível.

## Formato das próximas entradas

Cada release deve registrar: data, versão, mudanças de contrato, correções de
empacotamento, matriz executada e procedimento de rollback utilizado.

