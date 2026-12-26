# ChessBook Studio

Editor de livros de xadrez em EPUB, derivado do [Sigil](https://sigil-ebook.com).
Você abre um PGN e recebe um livro diagramado, com capítulos, diagramas e
índices, que continua editável como qualquer EPUB.

![Um livro de xadrez aberto no editor: arquivos à esquerda, código no centro e página diagramada à direita](chessbook/images/editor.png)

Tudo o que o Sigil faz continua aqui. O xadrez fica no menu **Xadrez**, em um
painel com tabuleiro e lista de lances e em seis plugins.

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

O programa é compilado e usado no Windows 11. Linux e macOS são sistemas do Sigil,
mas o ChessBook Studio ainda não foi testado neles.

No Windows são necessários o Visual Studio com C++, CMake, Qt 6 com QtWebEngine,
Python 3.14 e [Rust](https://rustup.rs). Com tudo instalado:

```powershell
pwsh -File chessbook/tools/native_build.ps1 -BuildDirectory build-native -Generator 'Visual Studio 18 2026' -Architecture x64 -Build -Deploy
```

O programa fica em `build-native/bin/Sigil.exe`. Versões, caminhos fora do padrão
e problemas conhecidos estão em [BUILD.md](chessbook/BUILD.md).

## Desenvolver

| Pasta | Conteúdo |
|---|---|
| `chessbook/rust/` | O núcleo: toda a lógica de xadrez, em Rust |
| `src/Chess/` | As janelas de xadrez, em C++ e Qt |
| `src/Resource_Files/python3lib/sigil_chess/` | A camada em Python que os plugins usam |
| `chessbook/plugins/` | Os seis plugins |
| `chessbook/tests/`, `chessbook/tools/` | Testes e ferramentas |
| O resto de `src/`, `internal/`, `3rdparty/` | O Sigil |

O núcleo é testado sem compilar o programa:

```bash
py -3.14 -m venv chessbook/.venv
chessbook/.venv/Scripts/python -m pip install -e ".[dev]"
chessbook/.venv/Scripts/python chessbook/tools/build_core.py
chessbook/.venv/Scripts/python -m pytest
```

No Windows, um teste que abre janelas deve rodar em uma área de trabalho oculta,
para elas não aparecerem na tela:

```bash
chessbook/.venv/Scripts/python chessbook/tools/hidden_run.py --timeout 60 PROGRAMA ARGUMENTOS
```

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

- Hunspell, MiniZip, PCRE2 e zlib (`3rdparty/`)
- jQuery e jQuery.ScrollTo (`src/Resource_Files/javascript/`)
- MathJax (`src/Resource_Files/polyfills/`)
- Beautiful Soup 4, modificado (`src/Resource_Files/plugin_launchers/`)
- Gumbo e lexbor, modificados (`internal/`)
