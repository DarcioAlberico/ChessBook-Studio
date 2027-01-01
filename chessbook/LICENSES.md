# Licenças — o que este programa distribui, e sob que direito

> Fase 7, item 8 · atualizado em 2027-01-01

Este documento cobre o que os pacotes do programa levam. O que veio do Sigil está sob
a licença dele, em [COPYING.txt](../COPYING.txt).

Três perguntas diferentes se confundem com facilidade e são separadas aqui:

1. **O que o instalador carrega** — código de terceiros embarcado no produto.
2. **O que o produto pode ler da máquina do usuário** — instalado por ele, não
   por nós, e nunca redistribuído.
3. **O que vai dentro de um livro que o usuário publica** — a única das três em
   que a responsabilidade é dele e não nossa, e por isso a única em que o
   programa **avisa** em vez de decidir.

---

## 1. O que o instalador carrega

### O programa

| Componente | Licença | Nota |
|---|---|---|
| Sigil (o lançador dos plugins, as traduções e os ícones) | **GPL-3.0-or-later** | [COPYING.txt](../COPYING.txt) |
| ChessBook Studio | **GPL-3.0-or-later** | obrigatório: é obra derivada |

**Consequência que não dá para contornar.** Qualquer distribuição deste
programa obriga a publicar o código-fonte sob GPLv3. Isso não impede cobrar
pelo software; impede um produto proprietário fechado. A decisão está registrada
no [ROADMAP](ROADMAP.md), "Sequência recomendada de decisões de produto".

### Bibliotecas Python empacotadas

Versões conforme
[requirements.txt](studio/installer/requirements.txt).

| Pacote | Versão | Licença | Compatível com GPLv3 |
|---|---|---|---|
| `chess` (python-chess) | 1.11.2 | **GPL-3.0-or-later** | sim (mesma licença) |
| `pillow` | 12.0.0 | HPND (MIT-like) | sim |
| `chardet` | 3.0.4 | LGPL-2.1-or-later | sim |
| `lxml`, `html5lib`, `regex`, `css-parser`, `cssselect`, `certifi`, `dulwich`, `six`, `urllib3`, `webencodings` | — | BSD/MIT/Apache/MPL | sim |
| `PySide6` (Essentials e Addons) | 6.11.2 | LGPL-3.0 | sim |

`python-chess` ser GPLv3 é vantagem e não problema: o Sigil já é GPLv3, então
não há incompatibilidade a resolver. Se ele fosse AGPL ou proprietário, o núcleo
deste produto teria de ser outro.

### Bibliotecas Rust

Entram compiladas no programa e em `sigil_chess/_native`. As versões estão travadas em
[Cargo.lock](rust/Cargo.lock); a lista completa, com as dependências delas, sai
de `cargo tree`.

| Biblioteca | Versão | Licença |
|---|---|---|
| `regex` | 1.13.2 | MIT ou Apache-2.0 |
| `fancy-regex` | 0.22.0 | MIT |
| `serde`, `serde_json` | 1.0 | MIT ou Apache-2.0 |
| `indexmap` | 2.15.0 | MIT ou Apache-2.0 |
| `unicase` | 2.10.0 | MIT ou Apache-2.0 |
| `unicode-normalization` | 0.1.26 | (MIT ou Apache-2.0) e Unicode-3.0 |
| `unicode-general-category` | 1.1.0 | Apache-2.0 |
| `sha1`, `sha2` | 0.11 | MIT ou Apache-2.0 |
| `subsetter` | 0.2.6 | MIT ou Apache-2.0 |
| `skrifa` | 0.50.0 | MIT ou Apache-2.0 |
| `image` | 0.25.10 | MIT ou Apache-2.0 |
| `pyo3` | 0.30.1 | MIT ou Apache-2.0 |
| `ureq` | 3.6.0 | MIT ou Apache-2.0 |
| `rustls` | 0.23.49 | Apache-2.0, ISC ou MIT |
| `aws-lc-rs`, `aws-lc-sys` | 1.20.0, 0.48.0 | ISC, Apache-2.0, MIT e BSD-3-Clause |
| `webpki-roots` | 1.0.12 | CDLA-Permissive-2.0 |
| `rusqlite` | 0.43.0 | MIT; o SQLite que vem dentro é de domínio público |
| `zip` | 9.10.1 | MIT |

Todas são compatíveis com a GPLv3. Também entra compilada uma cópia reduzida da
fonte Aileron (CC0), usada só para ler as coordenadas dos diagramas.

O código em `rust/core/src/vision/trained` reescreve em Rust partes do ChessVisionOFF, do
mesmo autor deste programa: a procura do tabuleiro, as contas da rede e a correção pelas
regras. Ele entra aqui sob a GPL-3.0-or-later, como o resto.

### A rede que lê diagramas digitalizados

| Componente | Licença | Nota |
|---|---|---|
| Pesos da rede `cnn-gray-64-linear` (`rust/core/src/vision/trained/network.f16`) | **GPL-3.0-or-later** | treinados no ChessVisionOFF pelo autor deste programa, que autorizou a distribuição em 2027-01-01 |

- **De onde vêm.** Do arquivo `models/piece_classifier.pt` do ChessVisionOFF (SHA-256
  `fccd0097537319a228ca48112967cd2698af76af61116b7b7ec32d42a1de10fd`). A rede foi treinada
  com diagramas recortados de livros de xadrez impressos.
- **O que entra aqui.** Só os números da rede, em 4,2 MiB (SHA-256
  `a0118a0537f06505191eae099694ef85285cb77f5aafa149a55919276b9599d4`). Nenhuma imagem,
  recorte, página, nome de livro ou caminho de pasta vai junto.
- **Como refazer.** `python chessbook/tools/pack_network.py piece_classifier.pt`. Só essa
  ferramenta precisa do PyTorch, que não é distribuído.

Os desenhos de peças em `rust/core/src/vision/classic.rs` são deste projeto, sob a mesma
licença. Eles servem de modelo para a leitura e para os testes.

### Bibliotecas da interface

Entram compiladas em `chessbook-studio`, além de parte das de cima. As versões
estão travadas em [studio/Cargo.lock](studio/Cargo.lock).

| Biblioteca | Versão | Licença |
|---|---|---|
| `eframe`, `egui` | 0.38.1 | MIT ou Apache-2.0 |
| `epaint_default_fonts` | 0.38.1 | MIT ou Apache-2.0; as fontes, OFL-1.1, MIT e Ubuntu Font Licence 1.0 |
| `wry` | 0.58.2 | Apache-2.0 ou MIT |
| `webview2-com` (só no Windows) | 0.39.1 | MIT |
| `windows-core` (só no Windows) | 0.62.2 | MIT ou Apache-2.0 |
| `rfd` | 0.18.0 | MIT |
| `resvg`, `usvg` | 0.50.0 | Apache-2.0 ou MIT |
| `tiny-skia` | 0.12.0 | BSD-3-Clause |
| `fontdb` | 0.24.0 | MIT |
| `encoding_rs` | 0.8.44 | (Apache-2.0 ou MIT) e BSD-3-Clause |
| `html5ever`, `markup5ever` | 0.40.1, 0.40.0 | MIT ou Apache-2.0 |
| `spellbook` | 0.4.2 | MPL-2.0 |
| `roxmltree` | 0.21.3 | MIT ou Apache-2.0 |
| `sys-locale` | 0.3.2 | MIT ou Apache-2.0 |
| `time` | 0.3.55 | MIT ou Apache-2.0 |
| `uuid` | 1.30.0 | Apache-2.0 ou MIT |
| `unicode-segmentation` | 1.14.0 | MIT ou Apache-2.0 |

As dependências delas, na compilação para Windows, usam licenças permissivas
compatíveis com a GPLv3 (MIT, Apache-2.0, BSD, ISC, Zlib, Unicode-3.0, BSL-1.0).
A `spellbook` é a exceção: a MPL-2.0 vale por arquivo e também é compatível com a
GPLv3. O código dela é usado sem mudanças.

Os dicionários de alemão, espanhol, francês e inglês que já vêm com o Sigil entram
dentro do programa. As licenças deles (GPL, LGPL e MPL, conforme o idioma) estão em
[About.txt](../src/Resource_Files/dictionaries/About.txt).

### O instalador

Leva o Python (PSF-2.0, com as licenças do que vem dentro dele), as bibliotecas do
lançador das extensões e os pacotes de Python da tabela acima. O PySide6 é usado sob a
LGPL-3.0: as bibliotecas do Qt são arquivos separados, que podem ser trocados.

As bibliotecas do lançador são deste projeto e têm os nomes das que o Sigil usa.
`sigilgumbo` é uma tradução para Rust do Gumbo, escrito em C por Jonathan Tang no Google
e modificado pela equipe do Sigil, e continua sob a
[Apache-2.0](studio/launcher/gumbo/LICENSE). `hunspell` não tem código do Hunspell: ela
usa a `spellbook` da tabela acima.

A pasta `licenses` do programa instalado tem os textos, inclusive os de cada biblioteca
Rust. Os dos pacotes Python ficam com eles, em `site-packages`.

Os pacotes para Linux e Mac levam o mesmo, com o Python do projeto
python-build-standalone. No Linux, a página do capítulo usa o GTK e o WebKitGTK
(LGPL-2.1) do sistema, que não vão no pacote.

### Fontes

**Nenhuma fonte de xadrez é embarcada no instalador.** Ver
[FONTS.md](FONTS.md#licensing) para a situação de cada família. O programa lê as
fontes **instaladas na máquina** e só embute num livro a que o autor pedir — o
que nos leva à seção 3.

Uma fonte de texto OFL para o corpo do livro (Source Serif 4 ou Charis SIL)
está prevista e **ainda não foi empacotada**.

---

## 2. O que o programa usa da máquina do usuário

| Componente | Licença | Como é usado |
|---|---|---|
| Stockfish (ou outro motor UCI) | GPL-3.0-or-later | **Não é embarcado.** Descoberto no `PATH` ou apontado pelo usuário; roda como processo separado e conversa por UCI. Ver [ROADMAP](ROADMAP.md), Fase 6. |
| Fontes de xadrez instaladas | de cada autor | Lidas para gerar diagramas e preview |
| epubcheck | Apache-2.0 | Só nas ferramentas de teste; não vai no instalador |

Stockfish **poderia** ser embarcado — é GPLv3 e compatível. Não é, porque um
conjunto de binários multiplataforma pesa mais que tudo o que este programa
distribui junto, e quem quer análise de motor em geral já tem um. É uma decisão
de tamanho, não de licença.

Rodar um programa GPLv3 como processo separado, conversando por um protocolo
documentado, não cria obra derivada.

---

## 3. O que o autor põe dentro do livro dele

Aqui a responsabilidade é do autor, e o papel do programa é **avisar**, não
decidir.

| O que o livro pode carregar | Quem responde |
|---|---|
| Diagramas SVG gerados | O conjunto de peças vetoriais é deste projeto, GPLv3-compatível, e o SVG gerado é do autor |
| Fonte de xadrez embutida | **O autor.** O programa embute a que o livro pede e não julga a licença |
| PGN preservado em `chess/games/` | Do autor, ou de quem ele copiou |

O validador de xadrez (§8.1) reporta **fonte proprietária embutida sem licença
declarada** como aviso, e o campo `license` de cada perfil de fonte é metadado
que o autor declara — não é uma trava, e não pretende ser: um programa que
decidisse por conta própria quais fontes um editor pode usar estaria errado com
mais frequência do que certo.

---

## Como reproduzir esta lista

As versões vêm do arquivo de requisitos, não da memória:

```
grep -v '^#' chessbook/studio/installer/requirements.txt
```

E o que o Python dos plugins realmente carregou, na máquina onde o programa
está rodando, aparece em **Xadrez > Diagnóstico** — que é a resposta que vale
quando as duas discordam.
