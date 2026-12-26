# Roteiro da interface em Rust

O programa novo (`chessbook/studio`) cresce ao lado do Sigil atual, que continua
sendo o que se usa até o novo fazer tudo o que ele faz. A decisão e o que ela
custa estão na [D-008](../DECISIONS.md).

Cada etapa termina com o programa funcionando e com os seus testes. Uma janela só
sai do C++ quando a etapa 10 fecha.

| Etapa | O que entra | O que substitui em `src/` | Estado |
|---|---|---|---|
| 1. Abrir, editar, ver e salvar | Navegador do livro, abas, realce de sintaxe, pré-visualização da página, salvar e salvar como | parte de `MainWindow`, `BookBrowser`, `TabManager`, `PreviewWindow`, `ImportEPUB`, `ExportEPUB` | feita |
| 2. Editor de código | Editor próprio, que só desenha as linhas visíveis; números de linha; localizar e substituir; cursor e página sincronizados | parte de `CodeViewEditor`, `FindReplace`, `SearchOperations` | feita |
| 3. Arquivos do livro | Adicionar, renomear, mover e excluir com os links corrigidos; ordem de leitura; criar livro novo; fontes ocultadas | `BookBrowser`, `OPFModel`, `SourceUpdates`, `ResourceObjects`, `FontObfuscation` | |
| 4. Livro | Metadados, sumário, semântica, índice, capa, dividir e juntar capítulos | `MetaEditor`, `EditTOC`, `HeadingSelector`, `AddSemantics`, `IndexEditor` | |
| 5. Xadrez | Tabuleiro, lista de lances, assistente de importação de PGN, inserir diagrama, motor, análise, reconhecimento | `src/Chess` | |
| 6. Correção | Verificação do código, reparo de XHTML, validação, ortografia | `Parsers`, `CleanSource`, `SpellcheckEditor`, `ValidationResultsView` | |
| 7. Formatação e buscas salvas | Botões de formatação, edição por tags, ir ao link ou ao estilo, clipes, buscas salvas, escolher o que substituir, caracteres especiais | `ClipEditor`, `SearchEditor`, `SelectCharacter` | |
| 8. Relatórios e histórico | Relatórios, pontos de restauração, comparação | `Reports`, `ManageRepos`, `ChgViewer` | |
| 9. Plugins e automação | Execução dos plugins em Python que já existem | `PluginRunner`, `EmbedPython`, `AutomateEditor` | |
| 10. Troca | Preferências, atalhos, todos os idiomas, instalador, macOS e Linux; o C++ sai | o resto de `src/` | |

## Limites da etapa 1

- No Linux ainda não há pré-visualização: a do sistema precisa do GTK, que não
  convive com a janela.
- Quando um menu ou uma pergunta passa por cima da página, ela some até ele fechar.
- Fontes ocultadas (ofuscadas) são salvas intactas, mas a página não as mostra.
- Nenhum script do livro roda e nada é buscado na internet; ainda não há como
  permitir, como o Sigil permite nas preferências.

## Limites da etapa 2

- Procurar só nos arquivos selecionados depende de selecionar vários, o que chega
  com a etapa 3. Usar uma função em Python como substituição chega com a 9.
- As expressões regulares não são as do PCRE. `\w`, `\d` e semelhantes valem
  sempre para todas as letras, sem a opção que o Sigil tem para isso, e comandos
  como `(*SKIP)` não existem.
- As linhas quebram sempre na largura da janela; desligar isso é preferência da
  etapa 10.
- Um leitor de tela lê o texto e a posição do cursor, mas não consegue movê-lo.
