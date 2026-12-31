# ChessBook Studio

Editor de livros de xadrez em EPUB, derivado do [Sigil](https://sigil-ebook.com).
Você abre um PGN e recebe um livro diagramado, com capítulos, diagramas e
índices, que continua editável como qualquer EPUB.

O programa é escrito em Rust e faz o que o Sigil faz com um EPUB, com as
diferenças que o [roteiro](chessbook/studio/ROADMAP.md) lista. O xadrez fica no
menu **Xadrez** e em um painel com tabuleiro e lista de lances. Os plugins do Sigil
rodam nele.

> Este projeto não é o Sigil oficial nem é mantido pela equipe dele. Ainda não há
> instalador publicado: para usar, compile a partir do código.

## O que ele faz

- **PGN para livro.** Importa partidas com variantes, comentários e símbolos, em
  nove modelos editoriais. Um lance que não pôde ser lido é avisado, não
  descartado em silêncio.
- **Diagramas.** Em SVG ou em fonte de xadrez, inseridos à mão, a cada tantos
  lances ou onde o PGN pede.
- **Notação.** Letras das peças em quinze idiomas, ou figurinas.
- **Índices.** Jogadores, aberturas (ECO), partidas, finais, temas e posições.
- **Reconstrução.** O livro guarda o PGN de origem e pode ser refeito com outro
  modelo ou outra notação.
- **Leitura de diagramas.** Transforma a imagem de um diagrama impresso em FEN,
  com revisão antes de aceitar.
- **Tradução.** Traduz a prosa do livro ou os comentários de um PGN sem tocar em
  lances e diagramas, com glossário e memória de tradução.
- **Análise.** Usa um motor UCI instalado no computador, como o Stockfish.
  Nenhum motor vem junto.
- **Validação e relatórios.** Procura lances ilegais, diagramas que não batem com
  a partida e resultados contraditórios.
- **Exportação.** EPUB, HTML, PDF e PGN.

## Documentação

| Para | Leia |
|---|---|
| Fazer o primeiro livro, do PGN ao EPUB | [Tutorial](chessbook/TUTORIAL.md) |
| Saber o que cada comando faz | [Guia](chessbook/GUIDE.md) |
| Escolher fontes de xadrez | [Fontes](chessbook/FONTS.md) (em inglês) |
| Ver o que mudou | [Changelog](chessbook/CHANGELOG.md) |
| Compilar e testar | [Compilação](chessbook/BUILD.md) (em inglês) |
| Entender a arquitetura | [Especificação](chessbook/SPEC.md) e [decisões](chessbook/DECISIONS.md) |

O que vem do Sigil está no
[guia do usuário do Sigil](https://sigil-ebook.com/sigil-user-guide) (em inglês).

## Compilar

São necessários o [Rust](https://rustup.rs) 1.95 ou mais novo e um compilador C, que
no Windows vem com o Visual Studio:

```bash
cd chessbook/studio
cargo run --release -- livro.epub
```

Os instaladores para Windows, Linux e Mac, com o Python dos plugins junto, são feitos
como explica o [README do programa](chessbook/studio/README.md).

## Desenvolver

| Pasta | Conteúdo |
|---|---|
| `chessbook/rust/` | O núcleo: toda a lógica de xadrez |
| `chessbook/studio/` | O programa: o livro, a janela, as bibliotecas do lançador dos plugins e os instaladores |
| `src/Resource_Files/python3lib/sigil_chess/` | O núcleo para os plugins e os scripts, em Python |
| `chessbook/plugins/` | Os seis plugins |
| `chessbook/tests/`, `chessbook/tools/` | Testes e ferramentas do núcleo em Python |
| O resto de `src/` | O que vem do Sigil: o lançador dos plugins, as traduções, os dicionários e os ícones |

Os comandos de teste estão em [BUILD.md](chessbook/BUILD.md). No Windows, um teste que
abre janelas deve rodar em uma área de trabalho oculta, para elas não aparecerem na
tela:

```bash
python chessbook/tools/hidden_run.py --timeout 60 PROGRAMA ARGUMENTOS
```

O programa anterior, em C++ e Qt, saiu do projeto. O último commit com ele é
[`f52b3a29b`](https://github.com/DarcioAlberico/ChessBook-Studio/tree/f52b3a29b).

## Problemas e sugestões

Use as [issues deste repositório](https://github.com/DarcioAlberico/ChessBook-Studio/issues).
Só leve ao [Sigil](https://github.com/Sigil-Ebook/Sigil) um problema que também
aconteça no Sigil oficial.

## Licença

GPL, versão 3 ou posterior, a mesma do Sigil: veja [COPYING.txt](COPYING.txt). As
bibliotecas e fontes acrescentadas aqui estão em
[LICENSES.md](chessbook/LICENSES.md).

O ChessBook Studio existe graças ao trabalho da
[equipe do Sigil](https://github.com/Sigil-Ebook/Sigil). Dele vêm também estes
componentes, cada um com a sua licença na própria pasta:

- Beautiful Soup 4, modificado (`src/Resource_Files/plugin_launchers/`)
- Gumbo, modificado e reescrito em Rust (`chessbook/studio/launcher/gumbo/`)
- Os dicionários, as traduções e os ícones (`src/Resource_Files/`)
