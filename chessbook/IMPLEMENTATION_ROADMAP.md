# ChessBook Studio — Roadmap de implementação

> **Histórico.** Este documento acompanhou o programa em C++, que saiu do projeto na
> parte 10.6 da [interface em Rust](studio/ROADMAP.md). Os caminhos em `src/` que ele
> cita são os do último commit com aquele código,
> [`f52b3a29b`](https://github.com/DarcioAlberico/ChessBook-Studio/tree/f52b3a29b).

Este documento converte o estado atual do projeto em uma sequência de entrega
técnica. O objetivo é chegar a uma versão demonstrável, reproduzível e
empacotável sem bloquear o desenvolvimento do Sigil upstream.

## Estado inicial

- Núcleo Python funcional, com 961 testes passando e 2 testes ignorados.
- Cobertura atual: aproximadamente 91%; o CI exige 95%.
- Lint falha por uma diretiva `noqa` inválida em `tools/font_benchmark.py`.
- A integração C++/Qt6 ainda precisa de uma compilação real.
- Os workflows de Windows e AppImage não instalam explicitamente todas as
  dependências do ChessBook (`chess`, `numpy` e `fonttools`).
- O checkout contém alterações locais extensas sobre o snapshot upstream do
  Sigil; nenhuma alteração deve apagar trabalho existente.

## Fase 0 — Estabilização do CI e do repositório

### Objetivo

Fazer com que a validação automática represente o estado real do projeto.

### Entregas

1. Corrigir o `noqa` inválido em `chessbook/tools/font_benchmark.py`.
2. Escolher uma fonte única de dependências para desenvolvimento e release.
3. Adicionar `chess`, `numpy` e `fonttools` às listas usadas por Windows e
   AppImage; confirmar também o caminho macOS.
4. Adicionar um teste de diagnóstico que confirme a importação das dependências
   no ambiente empacotado.
5. Configurar o CI para publicar cobertura por módulo.
6. Separar artefatos temporários de cobertura, caches e builds do checkout.

### Critérios de aceite

- Ruff passa sem exceções.
- O job de testes passa em Python 3.11 e 3.14.
- O pipeline de dependências não gera avisos de pacote ausente.
- `diagnostics()` informa corretamente as dependências instaladas.

## Fase 1 — Cobertura e contrato da ponte

### Objetivo

Garantir que a fronteira C++/Python seja segura e previsível antes de depender
dela na interface gráfica.

### Entregas

1. Cobrir caminhos de erro de `bridge.py`:
   - JSON inválido;
   - função inexistente;
   - dependência ausente;
   - payload incompleto;
   - exceção interna.
2. Testar compatibilidade do campo `schema`.
3. Testar respostas sempre serializáveis em UTF-8.
4. Cobrir `engine/discovery.py` e `engine/uci.py` com engines falsas.
5. Cobrir exportações e falhas de filesystem.
6. Subir a cobertura mínima para 95% sem excluir código funcional.

### Critérios de aceite

- Cobertura total igual ou superior a 95%.
- Todos os endpoints públicos da ponte possuem pelo menos um teste de sucesso
  e um teste de falha.
- Nenhuma exceção Python atravessa a ponte sem resposta JSON estruturada.

## Fase 2 — Build nativo mínimo

**Status atual:** preparação concluída; compilação bloqueada neste host por
ausência de CMake, Qt6 e compilador C++ (MSVC/MinGW/Clang). O script de build
falha imediatamente com uma mensagem reproduzível até que essas ferramentas
sejam instaladas.

### Objetivo

Compilar e executar a integração C++/Qt6 em Windows, que é o ambiente principal
deste checkout.

### Entregas

1. Preparar ambiente reprodutível com CMake, Qt6, MSVC e Python embutido.
2. Configurar build limpo fora da árvore fonte.
3. Corrigir erros de compilação, MOC/UIC e link.
4. Confirmar o carregamento de:
   - `sigil_chess.bridge`;
   - `chessbook_*.qm`;
   - `javascript.qrc`;
   - recursos PGN.
5. Criar um smoke test manual automatizado:
   - abrir PGN;
   - validar FEN;
   - renderizar diagrama;
   - salvar o projeto.

### Critérios de aceite

- Build Release reproduzível em máquina limpa.
- Sigil inicia sem traceback Python.
- Um PGN abre como recurso editável.
- O diagnóstico de dependências funciona dentro do executável.

## Fase 3 — Fluxo mínimo de produto

**Status:** concluída no núcleo Python/layout. O fluxo PGN → EPUB foi validado
com `epubcheck 4.2.6` em 28 combinações, todas com zero erros e zero avisos.

### Objetivo

Entregar o caminho completo PGN → livro EPUB, sem depender de recursos
experimentais.

### Entregas

1. Importação de um ou vários arquivos PGN.
2. Visualização e edição básica da partida.
3. Validação de FEN, SAN, resultado e variações.
4. Inserção de diagramas SVG no XHTML.
5. Geração de capítulos e sumário.
6. Exportação de EPUB.
7. Relatório de erros por partida sem abortar todo o lote.

### Critérios de aceite

- Um arquivo com múltiplas partidas gera um EPUB válido.
- Partidas inválidas são reportadas individualmente.
- Não existem referências quebradas no OPF, spine, NAV ou recursos.
- O resultado passa pelo `epubcheck` sem erros.

## Fase 4 — Qualidade editorial

**Status:** concluída.

Os critérios editoriais foram cobertos por testes de aceitação para todos os
templates disponíveis, idiomas `en`, `pt`, `de`, `es` e `fr`, índices, modos
SVG/fonte/híbrido, fontes embutidas e fallback SVG. A matriz de exportação
validou 30 combinações com EPUBCheck 4.2.6, sem erros ou warnings.

### Objetivo

Transformar a saída funcional em um livro configurável e publicável.

### Entregas

1. Templates editoriais versionados.
2. Configuração de idioma, SAN/FAN e símbolos de anotação.
3. Perfis de fontes de xadrez e fallback Unicode.
4. Índices de jogadores, aberturas e posições.
5. Controle de capítulos, diagramas e numeração.
6. Matriz de validação com todos os templates e modos de diagrama.

### Critérios de aceite

- Todos os templates geram EPUB válido.
- O mesmo livro pode ser exportado em pelo menos português e inglês.
- Fontes ausentes não produzem um EPUB ilegível.
- A matriz de exportação é executável no CI ou em job noturno.

## Fase 5 — Engine e análise

**Status:** concluída.

O núcleo Python já cobre descoberta, handshake UCI, sessão persistente,
MultiPV, profundidade, tempo, hash, relatórios e falhas de engine. A camada
nativa foi completada com análise fora da thread da interface para posição e
partida, cancelamento seguro por invalidação de tarefa e encerramento ordenado
do processo UCI.

### Objetivo

Adicionar Stockfish sem bloquear a interface nem tornar a instalação obrigatória.

### Entregas

1. Descoberta de engines configuradas, no PATH e em diretório do usuário.
2. Handshake UCI com timeout.
3. Sessão persistente de engine.
4. Análise assíncrona fora da thread de UI.
5. MultiPV, profundidade, tempo e hash configuráveis.
6. Relatório de avaliação por lance.
7. Tratamento de engine ausente, encerrada ou incompatível.

### Critérios de aceite

- O aplicativo continua utilizável sem Stockfish.
- Uma engine travada não congela nem encerra o aplicativo.
- A análise pode ser cancelada.
- O resultado identifica claramente FEN, lado, profundidade e engine.

## Fase 6 — Visão computacional e OCR de diagramas

**Status:** concluída.

O pipeline local cobre localização do tabuleiro, células, templates vetoriais e
de fontes, orientação por coordenadas, lado a jogar por legenda, correção
manual, revisão em lote cancelável e validação antes da inserção. O benchmark
determinístico com 60 posições por cenário passou: 100% digital/PDF/300 dpi,
99,635% por casa e 86,67% por tabuleiro em 150 dpi, além de 100% nas fontes e
98,33% em moldura dupla.

### Objetivo

Reconhecer diagramas impressos ou digitais dentro do escopo definido pelo
produto, sem introduzir dependências pesadas.

### Entregas

1. Detecção de tabuleiro e células.
2. Classificação de peças usando templates/fontes.
3. Correção manual célula a célula.
4. Orientação, coordenadas e marcador de lado.
5. Processamento em lote com relatório de confiança.
6. Corpus fixo de regressão e benchmark determinístico.

### Critérios de aceite

- O benchmark não regrede em relação às metas definidas no SPEC.
- Imagens ambíguas são marcadas para revisão, não aceitas silenciosamente.
- O processamento ocorre fora da thread de UI.
- O resultado reconhecido pode ser validado antes de inserir no livro.

## Fase 7 — Empacotamento e release multiplataforma

**Status:** concluída no fluxo de engenharia e auditoria.

O build nativo Windows agora possui deployment Qt/Python reproduzível. Foram
adicionados manifesto de release com hashes SHA-256, smoke test por plataforma,
documentação de release e auditoria CI para Windows, Linux e macOS. As
pipelines específicas de AppImage, Inno Setup e bundles macOS continuam sendo
as produtoras dos artefatos; a auditoria comum verifica o conteúdo staged antes
da publicação.

### Objetivo

Produzir instaladores confiáveis e verificáveis.

### Entregas

1. Windows x64: instalador Inno Setup em máquina limpa.
2. Linux: AppImage com Python, NumPy e bibliotecas nativas funcionais.
3. macOS: bundle assinado/notarizado conforme a política do projeto.
4. Smoke tests pós-instalação em cada artefato.
5. Verificação de licenças de Sigil, python-chess, NumPy, Pillow e fontTools.
6. Geração de manifesto com versões e hashes das dependências.

### Critérios de aceite

- O aplicativo instalado funciona sem Python ou pacotes externos do sistema.
- PGN, SVG, exportação EPUB e diagnóstico funcionam em cada plataforma.
- A lista de dependências empacotadas coincide com a lista declarada.
- O artefato final pode ser reproduzido pelo CI.

## Fase 8 — Preparação para upstream e manutenção

**Status:** concluída.

Foi criada a fronteira machine-readable do upstream, a auditoria de rebase
periódico, o contrato versionado C++/Python, o registro de decisões de formato,
changelog, matriz de release e procedimento de rollback. A suíte também valida
que os artefatos de manutenção existem e que as alterações atuais permanecem
dentro da fronteira documentada.

### Objetivo

Reduzir o custo de acompanhar novas versões do Sigil.

### Entregas

1. Manter alterações no upstream limitadas aos pontos documentados no roadmap.
2. Isolar novos recursos em diretórios próprios sempre que possível.
3. Adicionar teste de rebase periódico contra `upstream-tracking`.
4. Documentar contratos entre C++, Python, plugins e templates.
5. Registrar decisões incompatíveis antes de alterar o formato EPUB ou JSON.

### Critérios de aceite

- Um rebase contra o upstream não exige resolver conflitos em massa.
- O contrato da ponte tem versão explícita.
- Cada release possui changelog, matriz de testes e instruções de rollback.

## Ordem recomendada para as próximas semanas

1. Corrigir dependências dos workflows.
2. Corrigir Ruff.
3. Aumentar cobertura para 95%.
4. Montar ambiente C++/Qt6 e obter o primeiro build limpo.
5. Executar o fluxo PGN → EPUB dentro do aplicativo.
6. Só depois investir em OCR, engine avançada e refinamentos editoriais.

## Riscos principais

| Risco | Impacto | Mitigação |
|---|---|---|
| Dependências ausentes no instalador | Recursos falham apenas no usuário final | Manifesto único e smoke test pós-instalação |
| Ponte síncrona em operação longa | Interface congelada | `QtConcurrent`/worker e cancelamento |
| Diferenças entre Python 3.11 e 3.14 | Falhas específicas no CI/release | Testes em ambas as versões |
| NumPy e bibliotecas nativas | AppImage/macOS quebrado | Teste de importação e operação real de arrays |
| Conflitos com upstream Sigil | Rebases caros | Isolar arquivos novos e limitar patches |
| OCR produz posição plausível, mas errada | Livro editorialmente incorreto | Confiança, revisão manual e corpus de regressão |
