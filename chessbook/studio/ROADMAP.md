# Roteiro da interface em Rust

O programa (`chessbook/studio`) cresceu ao lado do Sigil, em C++, até fazer o que ele
fazia, e ficou no lugar dele. A decisão e o que ela custa estão na
[D-008](../DECISIONS.md) e na [D-009](../DECISIONS.md). O último commit com o C++, de
onde são os nomes da terceira coluna, é
[`f52b3a29b`](https://github.com/DarcioAlberico/ChessBook-Studio/tree/f52b3a29b).

| Etapa | O que entra | O que substitui em `src/` | Estado |
|---|---|---|---|
| 1. Abrir, editar, ver e salvar | Navegador do livro, abas, realce de sintaxe, pré-visualização da página, salvar e salvar como | parte de `MainWindow`, `BookBrowser`, `TabManager`, `PreviewWindow`, `ImportEPUB`, `ExportEPUB` | feita |
| 2. Editor de código | Editor próprio, que só desenha as linhas visíveis; números de linha; localizar e substituir; cursor e página sincronizados | parte de `CodeViewEditor`, `FindReplace`, `SearchOperations` | feita |
| 3. Arquivos do livro | Adicionar, renomear, mover e excluir com os links corrigidos; ordem de leitura; criar livro novo; fontes ocultadas | `BookBrowser`, `OPFModel`, `SourceUpdates`, `ResourceObjects`, `FontObfuscation` | feita |
| 4. Livro | Metadados, sumário, semântica, índice, capa, dividir e juntar capítulos | `MetaEditor`, `EditTOC`, `HeadingSelector`, `AddSemantics`, `IndexEditor` | feita |
| 5. Xadrez | Tabuleiro, lista de lances, assistente de importação de PGN, inserir diagrama, motor, análise, reconhecimento | `src/Chess` | feita |
| 6. Correção | Verificação do código, reparo de XHTML, validação, ortografia | `Parsers`, `CleanSource`, `SpellcheckEditor`, `ValidationResultsView` | feita |
| 7. Formatação e buscas salvas | Botões de formatação, edição por tags, ir ao link ou ao estilo, clipes, buscas salvas, escolher o que substituir, caracteres especiais | `ClipEditor`, `SearchEditor`, `SelectCharacter` | feita |
| 8. Relatórios e histórico | Relatórios, pontos de restauração, comparação | `Reports`, `ManageRepos`, `ChgViewer` | feita |
| 9. Plugins e automação | Execução dos plugins em Python que já existem | `PluginRunner`, `EmbedPython`, `AutomateEditor` | feita |
| 10. Troca | Preferências, atalhos, todos os idiomas, instalador, macOS e Linux; o C++ sai | o resto de `src/` | feita |

## Limites da etapa 1

- Quando um menu ou uma pergunta passa por cima da página, ela some até ele fechar.
- Nenhum script do livro roda e nada é buscado na internet, a não ser que o usuário
  permita nas preferências.

## Limites da etapa 2

- As expressões regulares não são as do PCRE. `\w`, `\d` e semelhantes valem
  sempre para todas as letras, sem a opção que o Sigil tem para isso, e comandos
  como `(*SKIP)` não existem.
- As linhas quebram na largura da janela, e isso pode ser desligado nas preferências.
- Um leitor de tela lê o texto e a posição do cursor, mas não consegue movê-lo.

## Limites da etapa 3

- O que se faz com os arquivos é desfeito por um comando à parte, explicado em *Desfazer
  mudanças do livro*. Enquanto ele não é usado, nos arquivos abertos que mudaram por causa
  disso não dá para desfazer o que foi digitado antes; nos outros, continua dando.
- Excluir um arquivo tira o que o OPF, os marcos de navegação e o sumário dizem
  dele. Os outros links ficam, e a pergunta mostra em que arquivos.
- Links escritos dentro de scripts não são corrigidos.
- Um capítulo adicionado entra como está, mesmo com erros no XHTML; repará-lo é um
  comando à parte.
- Faltam renomear com expressão regular, salvar um arquivo à parte, abrir com outro
  programa e os modelos próprios de arquivo em branco.

## Limites da etapa 4

- O que muda o livro inteiro (sumário, metadados, capa, índice, dividir e juntar) é
  desfeito do mesmo jeito que na etapa 3.
- Um capítulo com erro no código não é dividido nem juntado, e o programa diz qual
  é. Antes é preciso reparar o capítulo, em *Ferramentas*.
- Ao juntar, vale o começo do primeiro capítulo: os estilos que só os outros usavam
  deixam de valer, como no Sigil.
- Os elementos `<link>` e os grupos dos metadados ficam no livro, mas o editor de
  metadados não os mostra.
- Quando um EPUB 3 tem também um NCX, os dois sumários mudam juntos.
- A semântica de um EPUB 3 fica no Nav; em um que não tem Nav, o programa recusa e
  explica.
- A capa pode ser uma imagem PNG, JPEG, GIF ou WebP, não um SVG.
- As entradas do editor de índice são guardadas entre um uso e outro, mas ainda não
  são as mesmas do Sigil. O Sigil lê o arquivo que o programa novo salva, mas o
  contrário não vale: ele grava em `.ini`.

## Limites da etapa 5

- Remontar o livro muda os capítulos das partidas, e *Desfazer mudança do livro* os
  devolve. O sumário do livro não é gerado de novo: isso é um comando à parte, em *Ferramentas*.
- Depois de trocar imagens por diagramas, as originais ficam no livro. *Excluir arquivos
  de mídia não utilizados*, em *Ferramentas*, as tira.
- Uma fonte de xadrez que não está instalada aparece na lista sem amostra.
- Cada programa aberto usa um motor de cada vez.
- A leitura de diagramas é a do núcleo, com os mesmos limites: as peças precisam ser
  parecidas com as do programa ou com as de uma fonte de xadrez instalada que tenha
  perfil. Nas casas hachuradas, linhas na vertical ou na horizontal às vezes confundem
  o recorte; as inclinadas, não.

## Limites da etapa 6

- O Sigil pergunta se deve reparar os capítulos com erro ao abrir e ao salvar. O
  programa novo não pergunta nem muda nada sozinho: a linha de estado diz quantos
  são, e o reparo é um comando.
- O reparo é do livro inteiro ou só do capítulo aberto. O do livro pode ser desfeito de
  uma vez ou em cada capítulo.
- O reparo tira a tag `meta` que diz a codificação, porque a primeira linha do
  arquivo já a diz.
- A verificação diz todos os erros de cada capítulo, até 100; o Sigil diz só o primeiro. Um
  erro que só existe por causa de outro não é dito, e por isso consertar um pode mostrar mais
  algum. Um `&` solto só é procurado quando as tags do capítulo estão certas.
- Não vem dicionário de português com o programa, nem com o Sigil. *Adicionar
  dicionário...* aceita um `.dic` com o `.aff` ao lado ou uma extensão `.oxt` do
  LibreOffice. Sem dicionário, nenhuma palavra do idioma conta como errada, e o
  editor de ortografia diz quais idiomas não têm.
- As palavras ensinadas são as mesmas do Sigil e valem para todos os idiomas. Há uma
  lista só, a `default`.
- A palavra é lida entre uma tag e outra: `ca<b>va</b>lo` são três.

## Limites da etapa 7

- A formatação muda o código e recusa o que deixaria uma tag sem o par: uma seleção
  que começa num parágrafo e acaba em outro não vira negrito. O Sigil aceita e deixa
  o código quebrado.
- *Diminuir recuo* vem sem tecla: a do Sigil (`Ctrl+Shift+M`) é também a de marcar o
  texto selecionado, e aqui fica com essa. O usuário pode dar outra.
- Os recortes e as buscas são os mesmos do Sigil, nos arquivos dele. Se outro
  programa mudou o arquivo enquanto o editor estava aberto, o programa avisa antes de
  gravar por cima.
- *Contar* e *Substituir tudo* valem para a busca escolhida ou para um grupo inteiro,
  na ordem dele. *Localizar próximo* usa uma busca de cada vez, e não há como escolher
  várias soltas.
- A janela de buscas salvas e a de recortes fecham quando se volta ao texto. O painel de
  recortes, que fica ao lado do texto, veio na parte 10.2.
- As opções de busca que só o Sigil tem ficam guardadas, mas não fazem nada aqui.
- *Arquivo...* põe uma imagem, um vídeo ou um áudio de cada vez.

## Limites da etapa 8

- Os pontos de verificação são os mesmos do Sigil, na pasta `repo` dele: um programa
  restaura o que o outro criou. O programa novo só entende os repositórios que o Sigil
  faz. Se encontrar um de outro tipo, avisa e não mexe.
- Criar um ponto não muda o livro nem a data dele. O Sigil atualiza a data. A exceção é
  um livro sem identificador UUID, que ganha um, porque é por ele que os pontos são
  guardados.
- Restaurar muda o livro aberto, e o arquivo no disco só muda ao salvar. O Sigil abre
  uma cópia à parte. *Desfazer mudança do livro* volta ao que havia antes de restaurar,
  enquanto o livro estiver aberto.
- No Linux, a hora de um ponto pode sair no fuso UTC em vez do fuso do lugar.
- Criar, restaurar e comparar esperam o disco, com a janela parada. Num livro de 120 MB,
  o primeiro ponto levou 6 segundos, os seguintes menos de 1, e ler um ponto 3.
- A comparação é sempre com o livro aberto, como no Sigil. A busca dentro dela olha os
  dois lados; no Sigil, escolhe-se um.
- As colunas dos relatórios têm largura fixa. O nome inteiro aparece ao parar o mouse
  nele, e a linha escolhida aparece inteira embaixo da lista.
- Para excluir estilos sem uso, todos os capítulos precisam estar com o código certo. Um
  seletor que o programa não entende conta como usado e nunca é excluído sozinho.

## Limites da etapa 9

- O programa instalado (parte 10.4) tem o lançador, as bibliotecas e o Python dele.
  Compilado e rodado do código-fonte, precisa de um Sigil no computador para os plugins:
  a pasta é encontrada sozinha ou escolhida em *Gerenciar Extensões*.
- Os plugins do ChessBook rodam no programa instalado e no Sigil deste projeto. No Sigil
  oficial falta o núcleo de xadrez, e o plugin avisa.
- As extensões, as listas de automação e as funções de substituição são as mesmas do
  Sigil, nos arquivos dele. O que se adiciona ou remove num programa muda no outro. Os
  botões de execução rápida começam iguais aos do Sigil e depois são de cada um.
- O plugin trabalha numa cópia do livro como ele está na janela, salvo ou não. O que ele
  muda entra no livro aberto, de uma vez, e pode ser desfeito de uma vez.
- Se um plugin deixa um capítulo com erro no código, o programa pergunta antes de
  aceitar, como o Sigil.
- Dentro de uma lista de automação, os plugins começam e fecham sozinhos, e *Reestruturar
  Epub* não pergunta. No Sigil, é preciso clicar.
- A lista só para para perguntar quando a validação acha um erro ou um aviso. O Sigil
  pergunta também quando o plugin só informa que está tudo certo.
- Um plugin que abre a própria janela para perguntar algo faz a lista esperar por ela.
- Uma função de substituição é um programa em Python e roda com as permissões do
  usuário, como no Sigil. A janela espera por ela, no máximo um minuto.
- *Reformatar CSS* não muda os valores: `.9em` continua `.9em`, e o Sigil escreve
  `0.9em`. Uma folha com chaves ou comentários sem par fica como está.
- Os botões das extensões e das listas vêm sem tecla. O usuário pode dar uma a cada um.

## A etapa 10 em partes

Ela é a maior de todas, e por isso vai em partes. Cada uma termina com o programa
funcionando e com os seus testes, como as etapas.

| Parte | O que entra | Estado |
|---|---|---|
| 10.1 Preferências e atalhos | Aparência, geral, idioma, entidades, ortografia e as teclas que o usuário escolhe; o que estava no Sigil é trazido | feita |
| 10.2 Comandos que faltam | Salvar uma cópia, zoom, próxima aba e próximo arquivo, histórico da área de transferência, painel de clipes, clipes ARIA, *Neste arquivo* nas buscas, renomear com expressão regular, salvar um arquivo à parte, abrir com outro programa, modelos próprios, imprimir, ajuda | feita |
| 10.3 Idiomas | Os outros idiomas do Sigil | feita |
| 10.4 Instalador | O lançador das extensões e o Python junto do programa, sem precisar do Sigil; instalador para Windows | feita |
| 10.5 macOS e Linux | A página do capítulo no Linux; o programa testado e empacotado nos dois | feita |
| 10.6 O C++ sai | PDF do livro, página de exemplo do estilo e diagnóstico, que ainda faltavam; o C++ sai do projeto | feita |

A etapa 11 traz para o programa a tradução, o último comando de xadrez que era um plugin:

| Etapa | O que entra | Situação |
|---|---|---|
| 11. Tradução | *Traduzir livro* e *Traduzir PGN* sem Python, com a mesma memória, o mesmo glossário e as mesmas chaves dos plugins | feita |

A etapa 12 reescreve o que ainda era C e C++, as duas bibliotecas que o lançador dos
plugins carrega ([D-010](../DECISIONS.md)):

| Etapa | O que entra | Situação |
|---|---|---|
| 12. Bibliotecas do lançador | `sigilgumbo`, que lê as páginas, e `hunspell`, que confere palavras, em Rust e com os mesmos nomes e funções; o C e o C++ saem | feita |

A etapa 13 traz para o programa o que só os plugins de xadrez em Python faziam:

| Etapa | O que entra | Situação |
|---|---|---|
| 13. Xadrez sem plugins | *Pôr diagramas nas marcas* `[[FEN: ...]]`; traduzir o livro numa lista de automação; recuperar um livro traduzido que perdeu as partidas; o instalador não leva mais plugins | feita |

A etapa 14 lê os diagramas de livros digitalizados ([D-012](../DECISIONS.md)):

| Etapa | O que entra | Situação |
|---|---|---|
| 14. Diagramas digitalizados | A rede treinada do ChessVisionOFF, em Rust e dentro do programa; conferir cada diagrama ao lado da imagem antes da troca; desfazer uma troca por vez; ler todos os tabuleiros de uma página e redesenhá-los dentro dela | feita |

Com a etapa 13 saíram do projeto os seis plugins de xadrez e 21 módulos do Sigil em Python que só
o programa em C++ usava. O último commit com eles é o `9930fe9ae`.

## Desfazer mudanças do livro

- *Editar*, *Desfazer mudança do livro* (`Ctrl+Alt+Z`) devolve os arquivos que o último
  comando excluiu, renomeou, juntou ou reescreveu, e `Ctrl+Alt+Y` refaz. O Sigil não tem
  isso. Vale para as últimas 30 mudanças e enquanto o livro estiver aberto, mesmo depois
  de salvar.
- O `Ctrl+Z` continua sendo do texto de cada arquivo. Um comando que mudou o texto de
  vários arquivos pode ser desfeito dos dois modos; o que mudou o de um só, no arquivo.
- Se um dos arquivos foi alterado depois, o programa diz quais são e pergunta antes de
  continuar. Refazer devolve também o que foi escrito nesse meio-tempo.
- Uma aba que fechou porque o arquivo foi excluído não abre de novo sozinha: o arquivo
  volta selecionado na lista.
- Girar, cortar e redimensionar uma imagem têm o próprio desfazer, na aba dela.
- Criar o primeiro ponto de um livro sem identificador esquece as mudanças anteriores,
  porque voltar a elas tiraria o identificador e o livro perderia os pontos.

## Limites da parte 10.1

- As preferências do Sigil são trazidas uma vez, quando o programa novo ainda não tem as
  suas. Depois, cada programa tem as próprias. Só vem o que o usuário tinha mudado.
- As cores do código não são trazidas: o Sigil tem outra divisão delas. O conserto dos
  capítulos ao abrir e ao salvar também não, e vem desligado.
- O conserto ao abrir e ao salvar mexe só nos capítulos que nenhum leitor conseguiria
  mostrar. O Sigil reescreve também outros.
- Uma tecla é de um comando só. Dada a outro, o primeiro fica sem ela, e o programa diz
  qual foi. Se no Sigil dois comandos tinham a mesma, ela não é trazida.
- Uma tecla é uma combinação só; as de duas seguidas (`Ctrl+K, Ctrl+C`) não existem. As
  de copiar, colar, recortar, desfazer e selecionar tudo não podem mudar.
- A fonte da página é uma. O Sigil tem uma para cada família (com serifa e sem).
- Com os scripts permitidos, os do livro rodam na página, mas não conseguem acionar os
  comandos do programa.
- As listas de palavras são as mesmas do Sigil, nos arquivos dele. Os dicionários de cada
  idioma são escolhidos pelo idioma do texto, sem um dicionário principal.
- Não existem aqui: tamanho e tema dos ícones, o tema escuro antigo, a placa de vídeo, a
  pasta temporária e a fonte dos caracteres especiais.

## Limites da parte 10.2

- *Vincular folhas de estilo* só mexe nos links das folhas e dos scripts do livro que
  estão na lista. O Sigil apaga todos os `<link>` do cabeçalho, até os que não são de
  estilo. Um capítulo que o XML não consegue ler é recusado, e nenhum outro muda.
- Girar, recortar e redimensionar uma imagem refaz o arquivo a partir do original, uma vez
  só, por mais que se desfaça e refaça. Um JPEG perde um pouco de qualidade; desfazer tudo
  devolve o arquivo exato. Dá para desfazer enquanto o livro estiver aberto. Os dados da
  câmera (EXIF) saem do arquivo alterado, e o perfil de cores fica. Uma imagem animada é
  recusada, e um desenho (SVG) só pode ser visto.
  Um WebP é gravado sem perda, e por isso fica maior do que no Sigil. AVIF e JPEG XL, que
  o Sigil altera, não são lidos aqui.
- *Renumerar entradas de Sumário* numera os pontos do NCX que já existem, também em um
  EPUB 3 que tenha um. O Sigil escreve o NCX inteiro de novo, e em EPUB 3 não faz nada.
- O estilo próprio da página são os arquivos `custom_preview_style.css` e
  `custom_preview_style_alt.css`, na pasta de preferências do Sigil. O programa não tem
  uma janela para escrevê-los.
- *Inspecionar página* só existe no Windows. No macOS usaria o que a Apple não libera.
- *Imprimir* abre o diálogo de impressão do sistema, no Windows no lugar da página. A
  visualização da impressão fica nele, e não em um comando à parte.
- O histórico da área de transferência guarda até 20 textos copiados no editor de código.
  O que se copia na página não entra nele.
- Um arquivo aberto com outro programa volta ao livro quando esse programa o salva. O que
  for salvo depois de o livro ser fechado se perde.
- O zoom é de 10% em 10%, e o código, as imagens e a página têm cada um o seu.
- *Renomear com expressão regular* muda só o nome: a pasta continua a mesma, e a extensão
  faz parte do nome.
- Os modelos de capítulo, de folha de estilo, da capa e do livro vazio são os do Sigil,
  nos arquivos dele. Não há janela para editá-los, fora a do livro vazio.
- O guia, o site e a doação do menu *Ajuda* são os do Sigil, na internet e em inglês.
- O link de volta da nota final, nos recortes ARIA, foi corrigido: no Sigil ele aponta
  para um ID que não existe.
- No menu *Ferramentas*, o índice e as ferramentas de nomes, IDs e tipos ficam em submenus,
  para o menu caber na tela.

## Limites da parte 10.3

- São os 20 idiomas do Sigil, com as traduções dele. Fora do inglês e do português, elas
  cobrem de 53% a 66% dos textos, e quase todos os dos menus. O resto aparece em
  inglês: quase todas as janelas do xadrez e parte dos avisos.
- Os menus, a barra de estado e os avisos da janela vazia foram traduzidos aqui, sem a
  revisão de quem fala cada idioma. Eles estão em `app/src/more_words.txt`.
- O árabe é escrito da direita para a esquerda, mas a janela continua com os painéis e os
  menus na ordem de sempre. Um leitor de tela lê as palavras dele na ordem inversa, e o
  árabe dentro do editor de código aparece com as palavras invertidas.
- Uma letra que nenhuma fonte do computador tem aparece como um quadrado.
- O idioma muda ao fechar as preferências. O português de Portugal usa o do Brasil.

## Limites da parte 10.4

- O instalador para Windows é de 64 bits, a partir do Windows 10 versão 1809. Ele não
  tem assinatura digital, e o Windows pode avisar que o autor é desconhecido.
- A página do capítulo precisa do WebView2, que vem com o Windows 11 e com quase todo
  Windows 10. O instalador avisa quando ele falta, mas não o instala.
- O Python que vai junto tem os pacotes que o Sigil dá aos plugins, menos o navegador do
  Qt (QtWebEngine), que é maior que o programa inteiro. Um plugin que mostra páginas numa
  janela própria não roda nele; com a pasta do Sigil em *Gerenciar Extensões*, roda.
- Das extensões do ChessBook, só a tradução do livro vem junto: o que as outras fazem o
  programa faz sozinho. Ela não pode ser removida. Uma cópia dela na pasta do usuário
  vale no lugar da que veio.
- As extensões, os dicionários e as listas do usuário continuam na pasta do Sigil, e a
  desinstalação não mexe nela.
- O programa não procura versões novas: para atualizar, é preciso rodar o instalador novo.

## Limites da parte 10.5

- No Linux, a página do capítulo usa o WebKitGTK, que só cabe numa janela do X11. No
  Wayland, o programa roda pelo XWayland, que quase todas as distribuições trazem. Sem
  ele, tudo funciona menos a página.
- O pacote `.deb` serve para Ubuntu 24.04, Debian 13 e mais novos, em computadores de 64
  bits. Nas outras distribuições, o arquivo `.tar.xz` roda de qualquer pasta, mas o
  WebKitGTK 4.1 precisa estar instalado.
- No Mac há dois programas, um para processadores Apple e um para Intel, a partir do
  macOS 13. Nenhum tem a assinatura paga da Apple: na primeira vez, o sistema recusa e é
  preciso liberar o programa em *Ajustes do Sistema*, *Privacidade e Segurança*.
- Um livro aberto pelo Finder com o programa já aberto toma o lugar do livro presente,
  depois da pergunta sobre as mudanças. De vários, só o primeiro abre.
- No Mac, a barra de menus do sistema fica só com o nome do programa: os menus dele estão
  na janela, como no Windows.
- As extensões rodam no Python que vai junto nos três sistemas. Elas foram testadas no
  Linux e no Mac com as deste projeto; as de outros autores podem depender do Windows.
- Os testes em Linux e Mac foram feitos nas máquinas do GitHub, que não têm placa de
  vídeo, impressora nem tela de alta resolução.

## Limites da parte 10.6

- *Salvar Livro Como > PDF* grava o arquivo direto no Windows. No Linux e no Mac, abre o
  diálogo de impressão do sistema com o livro inteiro, e é nele que se escolhe salvar como
  PDF: lá, o navegador que mostra a página não tem como gravar sem perguntar.
- Os marcadores do PDF vêm dos títulos (`h1` a `h6`) dos capítulos e do sumário: o que o
  sumário lista e não tem título no lugar ganha um marcador, como cada partida dos livros feitos
  aqui. Um livro sem títulos e sem sumário só tem o marcador do nome dele.
- A página de exemplo do estilo abre no navegador do sistema, e não numa janela do programa.
- O diagnóstico é do Python dos plugins. As janelas de xadrez não dependem dele.
- *Converter Notação da Seleção* e *Regerar Todos os Diagramas* não existem: o primeiro só
  mostrava um aviso, e o segundo era o mesmo que reconstruir o livro.

## Limites da etapa 11

- Se o serviço para de responder no meio, o livro não muda. O que já foi traduzido fica na
  memória e não é pedido de novo.
- *Glossário e chaves* muda as palavras do glossário e as chaves dos serviços. A prioridade
  de uma regra só se muda no arquivo `glossary.txt`. As chaves ficam sem cifra em
  `translator.json`, como antes.
- Uma regra nova vale também para o que já está na memória de tradução. Uma regra excluída não
  desfaz o que ela já trocou ali, e as que mexem no original antes do envio só valem para o que
  ainda não foi traduzido.
- O motivo de uma falha e o relatório de conferência vêm do núcleo e estão em português em
  qualquer idioma da interface. O que não pôde ser lido de um PGN
  é explicado em português ou, com a interface em outro idioma, em inglês.
- Um proxy definido por um arquivo de configuração automática (PAC) não é usado.
- Os testes usam um Ollama de mentira na própria máquina. A tradução com os serviços de
  verdade não foi testada por esta janela.
- Numa lista de automação, a tradução dependia do plugin `TranslateBook` até a etapa 13.

## Limites da etapa 12

- A biblioteca que lê as páginas foi comparada com a de C em mais de 80 arquivos de
  verdade e em mais de 200 mil páginas feitas ao acaso: a árvore é a mesma. Só mudou o que
  era defeito. A de C derrubava o plugin numa página com `<html/>` depois de algum texto, às
  vezes dizia um tamanho sem sentido para o texto que vem depois de uma tag que se fecha
  sozinha e não corrigia a posição dos nós depois de tirar o corpo de uma página com quadros.
- Dos erros da página, a biblioteca diz só o tipo e o lugar. A de C guardava mais, que o
  lançador nunca leu. As funções dela que o lançador não chama não existem.
- Um plugin que confere palavras recebe as mesmas respostas do programa. Em 20 mil palavras
  de cada dicionário, o certo e o errado mudaram em 1 de inglês britânico, 1 de espanhol, 4
  de francês e nenhuma de inglês americano e de alemão. A primeira sugestão muda mais em
  alemão: foi a mesma em 52 de 80 palavras.
- Alguns dicionários de fora, com regras raras para palavras compostas, podem dar respostas
  diferentes das do Hunspell.

## Limites da etapa 13

- Traduzir numa lista não pergunta nada. O passo diz os idiomas e, se quiser, o serviço. Se
  o serviço não pode ser usado, a lista para: o texto nunca vai para outro.
- Uma lista que chama `BuildBook`, `InsertDiagram`, `TranslateBook` ou `ValidateChess` faz o
  passo do programa quando o plugin não está instalado. Se está, roda o plugin.
- Os diagramas recuperados de um livro traduzido são desenhos, com o tamanho e o estilo dos
  outros. O plugin usava a fonte Chess Merida, que o leitor precisava ter.
- Dos módulos do Sigil em `python3lib`, ficam os que as funções de substituição usam. Um
  plugin de fora que importe direto um dos outros, como o `xmlprocessor`, não funciona.
- Um livro sem partidas não pergunta mais por um PGN ao ser remontado. *Importar PGN* faz um
  livro novo dele.
- O que uma lista fez num capítulo pode ser desfeito nele, e os desenhos que entraram no
  livro ficam. *Desfazer mudança do livro* desfaz a lista inteira, com os desenhos.

## Limites da etapa 14

- As medidas são de 600 diagramas separados para teste no ChessVisionOFF, todos já
  recortados: 572 lidos por inteiro. As páginas tortas, escuras, com ruído e em baixa resolução foram feitas por
  código, a partir de 100 deles:

  | Página | Tabuleiros certos em 100 | No ChessVisionOFF |
  |---|---|---|
  | Só o tabuleiro | 96 | 78 |
  | Com moldura e coordenadas | 98 | 96 |
  | Página com texto | 98 | 96 |
  | Torta, 2 graus | 97 | 97 |
  | Torta, 5 graus | 97 | 98 |
  | Em perspectiva | 91 | 85 |
  | Casas de 25 pixels | 95 | 94 |
  | Casas de 16 pixels | 89 | 86 |
  | Com ruído | 90 | 89 |
  | Papel escuro | 95 | 94 |
  | Torta, escura, com ruído e pequena | 86 | 87 |
  | De cabeça para baixo | 98 | 96 |

- Páginas digitalizadas de verdade, inteiras, não foram medidas: não há um conjunto delas com
  as posições conferidas.
- O leitor também foi medido com 636 diagramas digitais. Acertou 411 dos 420 desenhados pelo
  programa e 178 dos 216 feitos com 18 fontes de xadrez. Não lê a Chess Lucena nem a Chess
  Magnetic, e lê a Magnetic errado sem marcar dúvida.
- Um diagrama só é comparado com as fontes de xadrez instaladas no computador. O programa traz
  os perfis delas, que dizem que letra desenha cada peça, e não as fontes. Sem nenhuma
  instalada, os números são 571 dos 600, 412 dos 420 e 90 dos 216.
- Um diagrama sem coordenadas não diz de que lado é visto. O programa supõe as brancas
  embaixo e só supõe as pretas quando os peões e os reis mostram isso com clareza. Em 100
  diagramas de livro virados por código, 52 saíram certos, 44 saíram girados e 4 tinham outro
  erro. Dos 44, 12 tiveram um aviso. Nenhum dos 100 vistos pelas brancas foi girado. O que
  mais escapa são finais e problemas de mate, com poucas peças. A janela sempre diz que o lado
  foi suposto.
- Os pesos dessa conta vêm de 80 mil posições de partidas. Em 18 mil posições de livros, 79%
  das vistas pelas pretas são reconhecidas, e 2 em 10 mil das vistas pelas brancas seriam
  giradas. Em 6 mil problemas, são 32% e 15 em 10 mil.
- De uma imagem com mais de um tabuleiro, *Ler todos os diagramas do livro* lê todos. *Ler
  Diagrama de Imagem* lê um, avisa e oferece ler os outros. Foram medidas 120 páginas
  feitas por código, com seis diagramas de livro em cada uma. Os 720 tabuleiros foram achados,
  nenhum a mais:

  | Página com seis diagramas | Tabuleiros certos em 120 |
  |---|---|
  | Com texto | 116 |
  | Com texto e coordenadas | 110 |
  | Torta, 2 graus | 116 |
  | Casas de 20 pixels, com ruído | 104 |
  | Torta, escura e com ruído | 103 |
  | Só os tabuleiros, a 14 pixels um do outro | 115 |

- Quando a imagem mostra bem mais do que o tabuleiro, só ele é redesenhado. O resultado é outra
  imagem, com `_restored` no nome, e a original fica no livro. Ela não é um desenho vetorial:
  ampliada demais, perde a nitidez. O texto em volta não melhora. Uma página com poucos pixels é
  ampliada e pode ocupar várias vezes mais espaço do que a original.
- Numa página com vários diagramas, *Desfazer* devolve a página inteira, e não um diagrama dela.
- Um tabuleiro torto que o programa já redesenhou não deve ser lido de novo: a rede não conhece
  as peças do programa e pode errar.
- A leitura de um diagrama leva pouco mais de um segundo de processador, e até cinco quando
  a primeira tentativa deixa dúvida.
