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

## D-005 — Núcleo de xadrez em Rust

- **Status:** aceita (2026-12-25)
- **Decisão:** o domínio de `sigil_chess` passa a ser compilado de
  `chessbook/rust/`. O pacote Python continua com os mesmos nomes públicos e
  repassa as chamadas a `sigil_chess._native`. As janelas em C++, os plugins, o
  contrato da ponte e o formato dos livros não mudam.
- **Compatibilidade:** `BRIDGE_SCHEMA` e `MARKUP.md` ficam como estão. Nomes
  privados (`_…`) dos módulos Python deixam de existir, e `layout/prose.py` foi
  removido.
  `translate_texts` perde os parâmetros `protect`, `restore` e `check`, que só
  `translate_documents` usava; hoje os dois são modos da mesma execução em Rust.
- **O que fica em Python:** dos plugins, as janelas e a conversa com o Sigil
  (`bk`): o que muda no texto de um capítulo, e o que é de quem entre os arquivos
  do livro, é do Rust. A conexão com os serviços de tradução, a memória em SQLite
  e a gravação do `.epub`, que ficavam aqui, saíram na D-007.
- **Glossário:** o arquivo continua escrito como literais do Python, mas quem o
  lê é o Rust (`translate/glossary_file.rs`). Só a lista de regras e o escopo
  são lidos; um erro no resto do arquivo não o recusa mais.
- **Consequência:** compilar o programa ou testar o núcleo exige o Rust; ver
  [BUILD.md](BUILD.md).

## D-006 — As janelas de xadrez chamam o Rust direto

- **Status:** encerrada pela D-009 (era aceita desde 2026-12-25)
- **Decisão:** o executável liga o núcleo como biblioteca C
  (`chessbook/rust/capi`), em vez de passar pelo Python embutido. A lógica que
  ainda estava nas janelas em C++ foi para o Rust: onde uma partida começa e
  termina no PGN, realce de sintaxe, lista de lances, filtros de importação,
  página de amostra, título do livro, triagem da análise, troca de imagens por
  diagramas e a posição que o capítulo mostra onde está o cursor.
- **O que fica em C++:** janelas, pintura, mouse, teclado e textos traduzíveis,
  que são Qt, e todo o Sigil original. Reescrever o Sigil em Rust encerraria o
  rebase com o upstream, que é a estratégia deste fork.
- **Alternativa rejeitada:** manter a chamada pelo Python. Ela fazia as janelas
  esperarem o interpretador e pararem quando ele não carregava.
- **Compatibilidade:** `bridge.py`, os plugins e `BRIDGE_SCHEMA` ficam como estão.
- **Consequência:** não existe mais programa sem o núcleo compilado. Com
  `CHESSBOOK_BUILD_CORE=OFF`, `CHESSBOOK_CORE_LIBRARY` indica uma biblioteca
  pronta.

## D-007 — Rede, memória de tradução e gravação do EPUB em Rust

- **Status:** aceita (2026-12-26); substitui a parte da D-005 que as deixava em
  Python
- **Decisão:** ficam em `chessbook/rust/io`, um módulo à parte do núcleo, que só
  `sigil_chess._native` usa: `ureq` faz os pedidos, `rusqlite` guarda a memória e
  `zip` grava o livro. O `Sigil.exe` não liga nada disso, porque não usa.
- **O que fica em Python:** as janelas dos plugins; a pasta de dados e os seus
  arquivos de texto (`translator.json`, `glossary.txt`, relatório de QA); e a
  pergunta sobre qual proxy usar, porque o Python sabe onde cada sistema o guarda.
- **Desde a etapa 11 da interface (2026-12-31):** o programa também usa este
  módulo, para traduzir sem plugin. Os arquivos da pasta de dados são os mesmos
  dos plugins, e o proxy vem de `io/src/proxy.rs`, que segue as regras do Python.
- **Compatibilidade:** os nomes públicos de `translation_service` e `write_epub`
  são os mesmos, e a memória já existente continua valendo. Uma falha do banco
  chega como `OSError`, não mais como `sqlite3.Error`. O texto de uma falha de
  rede é outro. Sumiram `NETWORK_ERRORS`, `MALFORMED_ANSWER`, `REQUEST_TIMEOUT` e
  `TranslationMemory.connection`, que nenhum plugin usava.
- **Arquivo `.epub`:** os itens não levam mais a data da gravação, então o mesmo
  livro gera sempre o mesmo arquivo.
- **Consequência:** compilar `_native` exige também um compilador C, por causa do
  SQLite e da criptografia do HTTPS. No Windows é o mesmo que o Rust já pede.

## D-008 — A interface inteira em Rust, com egui

- **Status:** aceita (2026-12-26), concluída pela D-009; substitui a parte da D-006
  que mantinha as janelas e o Sigil original em C++
- **Decisão:** um programa novo em `chessbook/studio`, com `egui`, cresce ao lado
  do atual, uma etapa por vez ([roteiro](studio/ROADMAP.md)). O C++ só sai
  quando o novo fizer tudo o que ele faz. A página do capítulo é desenhada pelo
  navegador do sistema (`wry`), porque não há em Rust um que mostre EPUB com a
  mesma fidelidade.
- **Alternativa rejeitada:** manter o Qt e comandá-lo pelo Rust. As ligações que
  existem (`cxx-qt`) não cobrem as janelas que o Sigil usa nem a
  pré-visualização, então parte do código continuaria em C++.
- **O que se perde:** a interface nova não recebe as mudanças do Sigil oficial;
  quem quiser uma delas tem de escrevê-la de novo. O programa atual continua
  recebendo-as até a troca. O visual muda, e a página pode sair um pouco
  diferente, porque o navegador passa a ser o do sistema.
- **Compatibilidade:** os livros são os mesmos. Um arquivo que ninguém editou é
  salvo com os mesmos bytes, mesmo fora do manifesto, que o Sigil descarta.
- **Consequência:** o programa novo exige Rust 1.95 e o WebView2, que já vem no
  Windows 11. Os plugins e o `Sigil.exe` continuam como estão.

## D-009 — O C++ sai do projeto

- **Status:** aceita (2026-12-30); encerra a D-006 e conclui a D-008
- **Decisão:** o programa em C++ e Qt, a biblioteca C que ele usava
  (`chessbook/rust/capi`) e tudo o que só servia para compilá-lo ou empacotá-lo saem.
  O ChessBook Studio passa a ser `chessbook/studio`. O último commit com o C++ é
  [`f52b3a29b`](https://github.com/DarcioAlberico/ChessBook-Studio/tree/f52b3a29b).
- **O que fica do Sigil:** o lançador dos plugins, em Python, com as duas bibliotecas
  que ele carrega (Gumbo e Hunspell, em C e C++, até a D-010); as traduções, os
  dicionários, os exemplos de recortes e buscas e os ícones.
- **Alternativa rejeitada:** manter os dois programas. Cada mudança teria de ser feita
  duas vezes, e o C++ já não era o que se usava para o que é novo.
- **O que se perde:** não há mais rebase com o Sigil. Uma correção de lá só entra se
  alguém a escrever aqui, a não ser no lançador dos plugins, que pode ser copiado de
  novo. O que o programa novo faz diferente está nos limites do
  [roteiro](studio/ROADMAP.md).
- **Compatibilidade:** os livros, os plugins, `BRIDGE_SCHEMA` e a pasta de preferências
  são os mesmos. Um `Sigil.exe` já compilado continua funcionando.

## D-010 — As bibliotecas do lançador em Rust

- **Status:** aceita (2026-12-31); completa a D-009
- **Decisão:** `sigilgumbo` e `hunspell`, que o lançador dos plugins carrega, passam a ser
  feitas de `chessbook/studio/launcher`, em Rust. Os arquivos têm os mesmos nomes e exportam
  as funções que o lançador chama, e nenhum arquivo em Python muda. O repositório deixa de
  ter C e C++. O último commit com eles é
  [`83e22d76b`](https://github.com/DarcioAlberico/ChessBook-Studio/tree/83e22d76b).
- **Gumbo:** é uma tradução do que o Sigil modificou, e não outro leitor de HTML. O Sigil o
  mudou para ler também XHTML, e os plugins dependem da árvore que sai dele.
- **Hunspell:** é uma casca sobre o dicionário que o programa já usa (`spellbook`).
- **Alternativa rejeitada:** usar o `html5ever`, que o programa já tem. Ele segue a norma, e
  a árvore de uma página com `<p/>` ou `<title/>` seria outra.
- **Compatibilidade:** as diferenças conhecidas estão nos limites da etapa 12 do
  [roteiro](studio/ROADMAP.md). Uma pasta do Sigil escolhida em *Gerenciar Extensões*
  continua com as bibliotecas dela.
- **O que se perde:** uma correção no Gumbo do Sigil precisa ser escrita aqui.

## D-011 — O xadrez não precisa mais de plugins

- **Status:** aceita (2026-12-31)
- **Decisão:** o que ainda só os plugins de xadrez em Python faziam passa para o programa,
  em Rust: pôr diagramas nas marcas `[[FEN: ...]]`, traduzir o livro numa lista de automação
  e recuperar um livro traduzido que perdeu as partidas. O instalador deixa de levar o
  `TranslateBook`.
- **O que fica em Python:** o lançador e o Python que vai junto, porque os plugins do Sigil e
  as funções de substituição do usuário são escritos em Python; e `sigil_chess`, a camada
  fina que os plugins e os testes chamam.
- **O que sai:** os seis plugins de `chessbook/plugins` e 21 módulos de `python3lib` que só
  o programa em C++ usava. O último commit com eles é o `9930fe9ae`.
- **Alternativa rejeitada:** traduzir com o serviço que estivesse disponível quando o
  escolhido não está. Uma lista roda sem ninguém olhando, e o texto iria para um serviço que
  o usuário não escolheu.
- **Compatibilidade:** uma lista de automação que chama um desses plugins continua valendo.
  `TranslateBook` sem idiomas usa os da última tradução feita na janela. Um plugin de fora que
  importe direto um dos módulos que saíram deixa de funcionar.

## D-012 — Diagramas digitalizados lidos pela rede do ChessVisionOFF

- **Status:** aceita (2027-01-01)
- **Decisão:** o programa lê diagramas digitalizados com a rede treinada do ChessVisionOFF. As
  contas dela, a procura do tabuleiro na página, a correção pelas regras do xadrez e a
  escolha do lado de cima foram reescritas em Rust, em `rust/core/src/vision/trained`, sem
  biblioteca nova.
- **Os pesos vão junto.** O autor das duas coisas autorizou, em 2027-01-01, levá-los no
  repositório público e no programa, sob a GPL-3.0-or-later. Eles entram em
  `network.f16`, com 4,2 MiB: só os números, em 16 bits, que dão as mesmas leituras dos de 32
  bits nos 600 diagramas de teste. O arquivo original traz também pastas da máquina em que
  foi treinado, que ficam de fora. A origem está em [LICENSES.md](LICENSES.md).
- **As fontes continuam.** A rede não conhece as peças que este programa desenha: errou os
  30 diagramas de teste em todos os modos de desenhar, quase sempre sem marcar dúvida. Por
  isso a comparação com as fontes vem primeiro, e fica com o que se parece com os desenhos do
  programa. O resto vai para a rede. Quando ela tem dúvida e as peças são quase iguais às de
  uma fonte conhecida, vale a fonte.
- **Por que não só as fontes:** de 600 diagramas de livros impressos, a comparação leu por
  inteiro 272 com os perfis de fontes do projeto, e a rede, 572. O programa original leu 569.
- **Um modelo a mais.** As peças de `vision/classic.rs`, no estilo da maioria dos livros, foram
  desenhadas para este projeto. Com elas entre os modelos, um livro comum não é tomado por um
  desenho do programa.
- **Nada é trocado sem conferir.** Em 14 dos 600 a rede errou sem marcar casa duvidosa. Por
  isso a lista não aprova mais nada sozinha, nem o que foi lido pelas fontes.
- **Testes:** usam a rede de verdade e tabuleiros desenhados por código. Nenhuma imagem de
  livro está no repositório.
- **Alternativas rejeitadas:** ler os pesos de uma pasta do usuário, que foi a primeira versão
  e deixava a ferramenta sem uso para quem não tem o ChessVisionOFF; uma biblioteca para
  rodar redes, que pesaria mais do que as poucas contas desta; e chamar o Python do
  ChessVisionOFF, que exigiria o PyTorch na máquina.
- **Compatibilidade:** quem trocava todas as imagens com um clique agora aprova uma a uma.
  `vision.read_diagram` ganha o campo `upside_down`. Os plugins continuam a ler pelas fontes.

## Como registrar uma nova quebra

1. Descreva o motivo e a alternativa rejeitada.
2. Diga qual consumidor antigo deixa de funcionar.
3. Adicione uma fixture antes/depois e teste de migração.
4. Atualize `CONTRACTS.md`, `CHANGELOG.md` e a matriz de release.

