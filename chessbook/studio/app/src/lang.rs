//! The words of the interface, in the language of the system.

use std::collections::HashMap;

/// Sigil's own translation, which most of the words come from.
const PORTUGUESE: &str = include_str!("../../../../src/Resource_Files/ts/sigil_pt_BR.ts");

/// The translation of what this project adds to it.
const CHESS_PORTUGUESE: &str = include_str!("../../../../src/Resource_Files/ts/chessbook_pt_BR.ts");

/// What Sigil has no words for, or none in Portuguese, or only half of them.
const MORE_PORTUGUESE: &[(&str, &str)] = &[
    (
        "The document has been modified.\nDo you want to save your changes?",
        "O livro foi modificado.\nVocê quer salvar as alterações?",
    ),
    ("Styles", "Estilos"),
    ("Fonts", "Fontes"),
    ("Scripts", "Scripts"),
    ("Misc", "Outros"),
    ("Don't Save", "Não salvar"),
    ("Line %1, column %2", "Linha %1, coluna %2"),
    ("Saved: %1", "Salvo: %1"),
    ("Cannot save EPUB: %1", "Não foi possível salvar o EPUB: %1"),
    (
        "This file has no text or image to show.",
        "Este arquivo não tem texto nem imagem para mostrar.",
    ),
    ("Open a book to begin, or drop one here.", "Abra um livro para começar, ou solte um aqui."),
    ("Link outside the book: %1", "Link para fora do livro: %1"),
    ("The book has no file %1", "O livro não tem o arquivo %1"),
    ("The preview is not available: %1", "A pré-visualização não está disponível: %1"),
    ("Open a chapter to see its page.", "Abra um capítulo para ver a página."),
    ("Select All", "Selecionar tudo"),
    ("Delete Line", "Excluir linha"),
    ("Find and Replace...", "Localizar e substituir..."),
    ("Replace/Find Next", "Substituir e ir ao próximo"),
    ("Replace/Find Previous", "Substituir e ir ao anterior"),
    ("Replace All", "Substituir tudo"),
    ("Count All", "Contar"),
    ("Case Sensitive", "Diferenciar maiúsculas"),
    ("Regex", "Expressão regular"),
    ("Tabbed HTML Files", "Arquivos HTML das abas"),
    ("Tabbed CSS Files", "Arquivos CSS das abas"),
    ("Wrap", "Recomeçar ao chegar ao fim"),
    ("Text Only", "Só no texto, não nas tags"),
    ("Dot All", "Ponto vale quebra de linha"),
    ("Minimal Match", "Menor trecho possível"),
    ("Mode", "Modo"),
    ("Where to search", "Onde procurar"),
    ("Earlier searches", "Buscas anteriores"),
    ("Matches found: %1", "Ocorrências encontradas: %1"),
    ("Replacements made: %1", "Substituições feitas: %1"),
    ("No matches found", "Nada foi encontrado"),
    ("End of search", "Fim da busca"),
    ("The search began again.", "A busca recomeçou da outra ponta."),
    ("Go", "Ir"),
    ("Center", "Centralizar"),
    ("Capitalize", "Só a primeira maiúscula"),
    ("Text Direction LTR", "Direção: esquerda para a direita"),
    ("Text Direction RTL", "Direção: direita para a esquerda"),
    ("Text Direction Default", "Direção padrão do texto"),
    ("Remove Tag Pair", "Remover par de tags"),
    ("Closing Tag", "Fechar tag"),
    ("Back", "Voltar"),
    ("Bookmark Location", "Marcar este lugar"),
    ("Location bookmarked.", "Lugar marcado."),
    ("Formatting Buttons", "Botões de formatação"),
    ("That cannot be done at this position.", "Isso não pode ser feito nesta posição."),
    ("There is no clip with this number.", "Não há recorte com este número."),
    ("Clip Editor...", "Editor de recortes..."),
    ("Pasted clip entry %1.", "Recorte %1 colado."),
    (
        "No CSS style for %1 was found in the linked stylesheets.",
        "Nenhum estilo CSS para %1 foi achado nas folhas de estilo ligadas.",
    ),
    ("Dry Run Replace All", "Ensaiar a substituição de tudo"),
    ("Filter Replacements", "Escolher o que substituir"),
    ("Import...", "Importar..."),
    ("Export...", "Exportar..."),
    ("Imported", "Importados"),
    ("Duplicate", "Duplicar"),
    ("Unnamed Search", "Busca sem nome"),
    ("Insert ID", "Inserir ID"),
    ("Insert Link", "Inserir link"),
    ("This file already has this ID.", "Este arquivo já tem este ID."),
    ("Leave it empty to take it out.", "Deixe em branco para tirar."),
    ("Letters around each", "Letras em volta de cada uma"),
    ("Every one in the list", "Todas as da lista"),
    ("Chosen: %1 of %2", "Escolhidas: %1 de %2"),
    ("\\1 stands for the selected text.", "\\1 vale o texto selecionado."),
    ("With its own options", "Com opções próprias"),
    (
        "Another program changed the file since it was read. Press OK again to \
         write over what it did.",
        "Outro programa mudou o arquivo depois que ele foi lido. Aperte OK de novo para gravar \
         por cima do que ele fez.",
    ),
    ("Book", "Livro"),
    ("New EPUB 3", "Novo EPUB 3"),
    ("New EPUB 2", "Novo EPUB 2"),
    ("untitled.epub", "sem título.epub"),
    ("Add Blank Javascript", "Adicionar Javascript em branco"),
    ("Add Copy", "Adicionar cópia"),
    ("Rename...", "Renomear..."),
    ("Move...", "Mover..."),
    ("Move Up", "Mover para cima"),
    ("Move Down", "Mover para baixo"),
    ("Font Obfuscation", "Ocultação da fonte"),
    ("Selected HTML Files", "Arquivos HTML selecionados"),
    ("Selected CSS Files", "Arquivos CSS selecionados"),
    ("Name", "Nome"),
    ("Name of the first, which numbers the others", "Nome do primeiro, que numera os outros"),
    ("(top of the book)", "(raiz do livro)"),
    (
        "Some readers cannot open files with letters like these.",
        "Alguns leitores não abrem arquivos com letras como estas.",
    ),
    ("Don't Replace", "Não substituir"),
    ("Files added: %1", "Arquivos adicionados: %1"),
    (
        "The book already has these files. Do you want to replace them?",
        "O livro já tem estes arquivos. Você quer substituí-los?",
    ),
    (
        "Are you sure you want to delete the files listed below?\nThis action cannot be reversed.",
        "Você tem certeza de que quer excluir os arquivos listados abaixo?\n\
         Esta ação não pode ser desfeita.",
    ),
    ("These files still have links to them:", "Estes arquivos ainda têm links para eles:"),
    (
        "A filename cannot contains the character \"%1\".",
        "O nome de um arquivo não pode ter o caractere \"%1\".",
    ),
    ("The filename \"%1\" is already in use.", "Já há um arquivo com o nome \"%1\"."),
    ("The folder \"%1\" is not valid.", "A pasta \"%1\" não é válida."),
    ("The file %1 has to stay where it is.", "O arquivo %1 tem de ficar onde está."),
    (
        "Correct the package document (OPF) first: %1",
        "Corrija antes o documento do pacote (OPF): %1",
    ),
    (
        "The book has no identifier to hide its fonts with.",
        "O livro não tem um identificador com que ocultar as fontes.",
    ),
    ("Metadata", "Metadados"),
    ("Accessibility Summary", "Resumo de acessibilidade"),
    ("Title Type", "Tipo de título"),
    ("Collection Type", "Tipo de coleção"),
    ("Text Direction", "Direção do texto"),
    ("File As", "Ordenar como"),
    ("Date: Publication", "Data: publicação"),
    ("Date: Creation", "Data: criação"),
    ("Date: Modification", "Data: modificação"),
    ("Add", "Adicionar"),
    ("Add Entry", "Adicionar entrada"),
    ("Generate Table Of Contents", "Gerar sumário"),
    ("Table Of Contents generated.", "Sumário gerado."),
    ("Metadata edited.", "Metadados salvos no livro."),
    ("Include", "Incluir"),
    ("Up to level %1", "Até o nível %1"),
    ("Chosen one by one", "Escolhidos um a um"),
    ("Show TOC items only", "Mostrar só o que entra no sumário"),
    ("The chapters have no headings (h1 to h6).", "Os capítulos não têm títulos (h1 a h6)."),
    ("Move Left", "Mover para a esquerda"),
    ("Move Right", "Mover para a direita"),
    ("Target", "Destino"),
    ("(top of the file)", "(início do arquivo)"),
    ("ID in the file", "ID no arquivo"),
    ("Other File...", "Outro arquivo..."),
    ("The image cannot be read.", "A imagem não pode ser lida."),
    ("Choose an image first.", "Escolha antes uma imagem."),
    ("Cover image: %1", "Imagem de capa: %1"),
    ("The file %1 will be replaced.", "O arquivo %1 será substituído."),
    ("Insert Split Marker", "Inserir marcador de divisão"),
    ("There are no split markers in the chapters.", "Não há marcadores de divisão nos capítulos."),
    ("Merge", "Juntar"),
    (
        "One resource selected and there is no previous resource to merge into.",
        "Não há um capítulo antes deste com que juntá-lo.",
    ),
    ("The Nav document cannot be split or merged.", "O Nav não pode ser dividido nem juntado."),
    ("The book has no Nav document.", "O livro não tem um documento Nav."),
    ("Correct the mistakes in the code of %1 first.", "Corrija antes os erros no código de %1."),
    (
        "The package document (OPF) does not have the file %1.",
        "O documento do pacote (OPF) não tem o arquivo %1.",
    ),
    ("Error in the regular expression: %1", "Erro na expressão regular: %1"),
    ("Index Entries", "Entrada no índice"),
    ("Index Entry:", "Entrada no índice:"),
    ("Text to Include", "Texto a procurar"),
    (
        "Enter the index entry to create for the selected text.",
        "Escreva a entrada que o texto selecionado terá no índice.",
    ),
    ("Leave it empty to use the text itself.", "Deixe vazio para usar o próprio texto."),
    (
        "You cannot mark an index at this position.",
        "Este trecho não pode ser marcado para o índice.",
    ),
    (
        "No text of the book is in the index editor or marked for the index.",
        "Nenhum texto do livro está no editor de índice nem marcado para o índice.",
    ),
    (
        "Each line has a regular expression to look for and the entry it makes, where \"/\" \
         separates the levels. With no entry the expression itself is used.",
        "Cada linha tem uma expressão regular a procurar e a entrada que ela gera, em que \"/\" \
         separa os níveis. Sem entrada, vale a própria expressão.",
    ),
    ("The file cannot be added: %1", "O arquivo não pode ser adicionado: %1"),
    ("Spellcheck Editor", "Editor de ortografia"),
    ("Change All", "Alterar todas"),
    ("Filter", "Filtro"),
    ("Export All...", "Exportar tudo..."),
    ("Add Dictionary...", "Adicionar dicionário..."),
    ("Dictionaries", "Dicionários"),
    ("Dictionaries added: %1", "Dicionários adicionados: %1"),
    ("No dictionary for: %1", "Sem dicionário para: %1"),
    ("Misspelled words: %1 of %2", "Palavras com erro: %1 de %2"),
    ("No misspelled words found.", "Nenhuma palavra com erro encontrada."),
    ("The cursor is not in a misspelled word.", "O cursor não está numa palavra com erro."),
    ("Chapters changed: %1", "Capítulos alterados: %1"),
    ("There was nothing to change in the chapters.", "Não havia o que mudar nos capítulos."),
    (
        "Chapters with mistakes in their code: %1. See Tools, Well-Formed Check EPUB.",
        "Capítulos com erros no código: %1. Veja em Ferramentas a checagem de EPUB bem estruturado.",
    ),
    (
        "Each button sends that style sheet to the validator of the W3C, on the internet.",
        "Cada botão envia aquela folha de estilos ao validador do W3C, na internet.",
    ),
    ("Missing or multiple \"html\" tags", "Falta a tag \"html\" ou há mais de uma"),
    ("Missing or multiple \"head\" tags", "Falta a tag \"head\" ou há mais de uma"),
    ("Missing or multiple \"body\" tags", "Falta a tag \"body\" ou há mais de uma"),
    ("Missing or multiple \"xml declaration header\"", "Falta a declaração xml ou há mais de uma"),
    ("The code cannot be read as XML: %1", "O código não pode ser lido como XML: %1"),
    ("Illegal character in the text", "Caractere não permitido no texto"),
    (
        "An xml declaration must come before the \"html\" tag and DOCTYPE",
        "A declaração xml deve vir antes da tag \"html\" e do DOCTYPE",
    ),
    ("A DOCTYPE must come before the \"html\" tag", "O DOCTYPE deve vir antes da tag \"html\""),
    ("Tag name not properly delimited: \"%1\"", "Nome de tag mal delimitado: \"%1\""),
    (
        "Tag attribute not properly space delimited: \"%1\"",
        "Falta espaço antes do atributo da tag: \"%1\"",
    ),
    (
        "Missing or incorrect type=\"text/css\" in css link tag",
        "Falta type=\"text/css\" na tag link da folha de estilos, ou está errado",
    ),
    (
        "Improperly nested tags: parsing end tag \"%1\" but current parse path is \"%2\"",
        "Tags mal aninhadas: a tag de fechamento é \"%1\", mas o caminho aberto é \"%2\"",
    ),
    ("Void tag: %1 has an illegal ending tag", "Tag vazia: %1 não pode ter tag de fechamento"),
    (
        "Can not nest a \"p\" tag inside another \"p\" tag",
        "Uma tag \"p\" não pode ficar dentro de outra tag \"p\"",
    ),
    ("Tag \"%1\" found before \"html\"", "Tag \"%1\" encontrada antes de \"html\""),
    ("Tag \"%1\" found after \"body\"", "Tag \"%1\" encontrada depois de \"body\""),
    (
        "Attribute \"%1\" has unmatched quotes on attribute value",
        "O atributo \"%1\" tem aspas sem par no valor",
    ),
    (
        "Attribute \"%1\" has missing quotes surrounding the value",
        "O atributo \"%1\" está sem aspas em volta do valor",
    ),
    ("Info", "Informação"),
    ("Continue", "Continuar"),
    ("Site", "Local"),
    ("Round", "Rodada"),
    (
        "The engine's opinion, offered rather than applied. Tick what you want to keep.",
        "A opinião do motor, oferecida e não aplicada. Marque o que quer manter.",
    ),
    ("This game carries no positions to analyse.", "Esta partida não tem posições para analisar."),
    (
        "%1 position(s) to look at. Press Analyse to start.",
        "Posições a examinar: %1. Pressione Analisar para começar.",
    ),
    ("The book has no games to be built from.", "O livro não tem partidas com que ser montado."),
    (
        "%1 was not read in full; the original is kept as %2.",
        "%1 não foi lido por inteiro; o original fica guardado como %2.",
    ),
    (
        "The settings of the book could not be read (%1); the usual ones were used.",
        "Não foi possível ler as configurações do livro (%1); foram usadas as de costume.",
    ),
    ("Building the book...", "Montando o livro..."),
    ("Engines available: %1", "Motores disponíveis: %1"),
    (
        "The font is not on this machine, so there is no sample of it.",
        "A fonte não está nesta máquina, portanto não há amostra dela.",
    ),
    ("White castles kingside", "Brancas rocam no lado do rei"),
    ("White castles queenside", "Brancas rocam no lado da dama"),
    ("Black castles kingside", "Pretas rocam no lado do rei"),
    ("Black castles queenside", "Pretas rocam no lado da dama"),
    (
        "Draw a rectangle around the board to read it.",
        "Desenhe um retângulo em volta do tabuleiro para lê-lo.",
    ),
    ("The picture", "A imagem"),
    (
        "%1 square(s) marked in amber were not certain.",
        "Casas de leitura incerta, marcadas em âmbar: %1.",
    ),
    (
        "Image replaced by the diagram in %1 file(s).",
        "Imagem substituída pelo diagrama em %1 arquivo(s).",
    ),
    ("%1 uncertain square(s)", "casas incertas: %1"),
    ("The position is right", "A posição está certa"),
    ("Back to the list", "Voltar à lista"),
    ("Review...", "Conferir..."),
    (
        "%1 diagram(s) replaced across %2 file(s).\n\nThe original images are still in the book.",
        "Diagramas substituídos: %1, em %2 arquivo(s).\n\nAs imagens originais continuam no livro.",
    ),
    ("Classes in HTML Files", "Classes nos arquivos HTML"),
    ("Styles in CSS Files", "Estilos nos arquivos CSS"),
    ("Links in HTML Files", "Links nos arquivos HTML"),
    ("Characters in HTML Files", "Caracteres nos arquivos HTML"),
    ("*** Selector Parse Error ***", "*** Seletor não entendido ***"),
    ("Chess: Games", "Xadrez: partidas"),
    ("Chess: Diagrams", "Xadrez: diagramas"),
    ("Chess: Notation", "Xadrez: notação"),
    ("Chess: Fonts", "Xadrez: fontes"),
    ("Total: %1", "Total: %1"),
    (
        "Are you sure you want to delete the styles listed below?",
        "Você tem certeza de que quer excluir os estilos listados abaixo?",
    ),
    ("Styles deleted: %1", "Estilos excluídos: %1"),
    (
        "There are no unused image, video or audio files.",
        "Não há arquivos de imagem, vídeo ou áudio sem uso.",
    ),
    ("There are no unused stylesheet selectors.", "Não há seletores sem uso nas folhas de estilo."),
    ("Image Files", "Arquivos de imagem"),
    ("HTML Files", "Arquivos HTML"),
    ("Matched Selector", "Seletor correspondente"),
    ("Delete From Book", "Excluir do livro"),
    ("Save Report...", "Salvar relatório..."),
    // Sigil has two names for the checkpoints, and says "the last" of any.
    ("Restore Epub from previous Checkpoint", "Restaurar um ponto de verificação..."),
    ("Compare Epub against Previous Checkpoint", "Comparar com um ponto de verificação..."),
    ("Create Checkpoint for Epub", "Criar ponto de verificação"),
    ("Manage Checkpoint Repositories", "Gerenciar os livros com pontos de verificação..."),
    ("Edit Checkpoint Descriptions", "Editar as descrições dos pontos de verificação..."),
    ("Show Log of Checkpoints", "Mostrar o registro dos pontos de verificação"),
    ("Repository Log", "Registro dos pontos de verificação"),
    ("Files Only in Checkpoint", "Só no ponto de verificação"),
    ("Files Only in Current ePub", "Só no livro atual"),
    ("Modified since Checkpoint", "Modificados desde o ponto de verificação"),
    ("Checkpoint", "Ponto"),
    ("Current ePub", "Livro atual"),
    ("Restore", "Restaurar"),
    ("Compare", "Comparar"),
    ("Previous Change", "Mudança anterior"),
    ("Next Change", "Próxima mudança"),
    ("The book has no checkpoints yet.", "O livro ainda não tem pontos de verificação."),
    ("The book is as it was in %1.", "O livro está como era em %1."),
    (
        "Are you sure you want to remove every checkpoint of the books listed below?\n\
         This action cannot be reversed.",
        "Você tem certeza de que quer remover todos os pontos de verificação dos livros \
         listados abaixo?\nEsta ação não pode ser desfeita.",
    ),
    // Sigil says "Move" of files, and has these two languages wrong.
    ("Move played", "Lance"),
    ("Spanish", "Espanhol"),
    ("Dutch", "Holandês"),
    ("checkmate", "xeque-mate"),
    ("stalemate", "afogamento"),
    ("insufficient_material", "material insuficiente"),
    ("seventyfive_moves", "setenta e cinco lances"),
    ("Automation", "Automação"),
    ("finished", "terminou"),
    ("Output", "Saída"),
    ("Epub3 Tools", "Ferramentas de EPUB 3"),
    ("Run Plugin", "Executar"),
    ("Files deleted: %1", "Arquivos excluídos: %1"),
    ("Files renamed: %1", "Arquivos renomeados: %1"),
    ("Stylesheets reformatted.", "Folhas de estilo reformatadas."),
    (
        "These stylesheets have braces or comments that do not match, and were left as they are:",
        "Estas folhas de estilo têm chaves ou comentários sem par e ficaram como estavam:",
    ),
    ("N/A", "—"),
    ("Abort", "Abortar"),
    ("Keep", "Manter"),
    ("Code", "Código"),
    ("Choose...", "Escolher..."),
    ("Python Function Replace...", "Substituição por função em Python..."),
    ("There is no function called %1.", "Não há uma função chamada %1."),
    ("The function takes too long.", "A função demora demais."),
    (
        "Sigil was not found. Choose its folder in Manage Plugins.",
        "O Sigil não foi encontrado. Escolha a pasta dele em Gerenciar Extensões.",
    ),
    (
        "The folder %1 is not of Sigil: it has no plugin launcher.",
        "A pasta %1 não é do Sigil: ela não tem o lançador de extensões.",
    ),
    ("The Python %1 does not exist.", "O Python %1 não existe."),
    ("Folder of Sigil", "Pasta do Sigil"),
    ("Found by itself when empty", "Se ficar vazio, é encontrado sozinho"),
    (
        "Are you sure you want to remove the plugins listed below, for Sigil too?\nThis action \
         cannot be reversed.",
        "Tem certeza de que deseja remover as extensões abaixo, do Sigil também?\nEssa ação não \
         pode ser desfeita.",
    ),
    (
        "The automation list %1 will be removed, for Sigil too.\nThis action cannot be reversed.",
        "A lista de automação %1 será removida, do Sigil também.\nEssa ação não pode ser desfeita.",
    ),
    ("Quick Launch Lists", "Listas com botão de execução rápida"),
    ("Tools and plugins", "Ferramentas e extensões"),
    ("The list %1 is empty.", "A lista %1 está vazia."),
    (
        "Check the chess in the book: illegal moves, diagrams that do not match the line, broken \
         diagram links.",
        "Conferir o xadrez do livro: lances ilegais, diagramas que não batem com a linha, links \
         de diagrama quebrados.",
    ),
    (
        "Render every diagram again with the book's current settings.",
        "Desenhar de novo todos os diagramas com as configurações atuais do livro.",
    ),
    (
        "Rebuild the chapters, diagrams and indexes from the PGN the book carries.",
        "Refazer os capítulos, os diagramas e os índices a partir do PGN que o livro traz.",
    ),
    ("Exit code: %1 (0x%2)", "Código de saída: %1 (0x%2)"),
    (
        "access violation (memory corruption, often a Qt/DLL mismatch)",
        "violação de acesso (memória corrompida, muitas vezes por Qt/DLL incompatível)",
    ),
    (
        "fail-fast abort (e.g. a Qt widget created before QApplication)",
        "encerramento imediato (por exemplo, um widget do Qt criado antes da QApplication)",
    ),
    (
        "terminated by Ctrl+C or the console closing",
        "encerrado por Ctrl+C ou pelo fechamento do console",
    ),
    (
        "a DLL or entry point could not be found",
        "uma DLL ou um ponto de entrada não foi encontrado",
    ),
    ("unhandled .NET exception", "exceção do .NET não tratada"),
    ("Menu", "Menu"),
    ("Press the keys...", "Aperte as teclas..."),
    ("New keys...", "Novas teclas..."),
    ("Reset", "Voltar ao de costume"),
    ("These keys are now of: %1", "Estas teclas são agora de: %1"),
    ("No longer has keys: %1", "Ficou sem teclas: %1"),
    (
        "These lists will be deleted when you press OK: %1",
        "Estas listas serão excluídas quando você apertar OK: %1",
    ),
    ("Lists of your words", "Listas das suas palavras"),
    ("new words go here", "as novas vão para esta"),
    ("Name of the list", "Nome da lista"),
    ("Add List", "Adicionar lista"),
    ("Remove List", "Remover lista"),
    ("Teach new words to it", "Pôr nela as palavras novas"),
    ("Add Word", "Adicionar palavra"),
    ("Change Word", "Trocar palavra"),
    ("Remove Word", "Remover palavra"),
    ("As the system", "Como o sistema"),
    ("Light", "Claro"),
    ("Dark", "Escuro"),
    ("Comments", "Comentários"),
    ("Tags", "Tags"),
    ("Attributes", "Atributos"),
    ("Values", "Valores"),
    ("Entities", "Entidades"),
    ("Theme", "Tema"),
    ("Interface font", "Fonte da interface"),
    ("Source font", "Fonte do código"),
    ("Page font", "Fonte da página"),
    (
        "The page has this font only where the book does not say another.",
        "A página só tem esta fonte onde o livro não pede outra.",
    ),
    ("Dark page when the window is dark", "Página escura quando a janela é escura"),
    ("Wrap long lines in the source", "Quebrar as linhas longas do código"),
    ("Make Insertion Cursor Double Width", "Cursor de texto com o dobro da largura"),
    ("Colors of the source", "Cores do código"),
    ("Usual colors", "Cores de costume"),
    (
        "Allow scripts only for books that you trust.",
        "Permita scripts só em livros em que você confia.",
    ),
    (
        "Leave it empty for the language of the system.",
        "Deixe em branco para usar o idioma do sistema.",
    ),
    (
        "These letters are written as entities when a chapter is mended.",
        "Estas letras são escritas como entidades quando um capítulo é reparado.",
    ),
    ("Entity", "Entidade"),
    (
        "This is not an entity of one letter, such as &#160; or &mdash;.",
        "Isto não é a entidade de uma letra, como &#160; ou &mdash;.",
    ),
    ("Usual ones", "As de costume"),
    ("EPUB 3 has only the ones with numbers.", "O EPUB 3 só tem as que são números."),
    ("The usual one", "A de costume"),
    ("size", "tamanho"),
    ("Chapters mended: %1", "Capítulos reparados: %1"),
    ("Clip %1", "Recorte %1"),
    ("Run Plugin %1", "Executar a extensão %1"),
    ("Run Automate List %1", "Executar a lista de automação %1"),
    (
        "These keys are for writing. Use them with Ctrl or Alt.",
        "Estas teclas servem para escrever. Use-as com Ctrl ou Alt.",
    ),
    (
        "These keys always do the same in a text and cannot be changed.",
        "Estas teclas fazem sempre o mesmo num texto e não podem mudar.",
    ),
    ("Names, IDs and Types", "Nomes, ids e tipos dos arquivos"),
    ("Open Recent", "Abrir recente"),
    ("Close Book", "Fechar livro"),
    ("Clear List", "Limpar a lista"),
    ("The file %1 is no longer there.", "O arquivo %1 não está mais lá."),
    (
        "%1 is an editor of EPUB books and of chess books, made from Sigil.\nIt is free software under the GNU General Public License, version 3 or later.",
        "O %1 é um editor de livros EPUB e de livros de xadrez, feito a partir do Sigil.\nÉ software livre, sob a Licença Pública Geral GNU, versão 3 ou posterior.",
    ),
    ("Version %1", "Versão %1"),
    ("User Guide...", "Guia do usuário do Sigil..."),
    ("Sigil Website...", "Site do Sigil..."),
    ("Donate...", "Doação ao Sigil..."),
    ("Changed by another program: %1", "Alterado por outro programa: %1"),
    ("Files saved: %1", "Arquivos salvos: %1"),
    ("Make the page smaller", "Diminuir a página"),
    ("Page in its own size", "Página no tamanho normal"),
    ("Make the page larger", "Aumentar a página"),
    ("Print Page...", "Imprimir a página..."),
    ("Paste From Clipboard History...", "Colar algo copiado antes..."),
    ("Paste From Clipboard History", "Colar algo copiado antes"),
    ("Hide Find & Replace...", "Esconder a busca"),
    ("Load Design...", "Abrir desenho..."),
    ("Save Design...", "Salvar desenho..."),
    ("RegEx Rename...", "Renomear com expressão regular..."),
    ("RegEx Rename", "Renomear com expressão regular"),
    ("Save Files As...", "Salvar arquivos à parte..."),
    ("Open With", "Abrir com"),
    ("Other Application...", "Outro programa..."),
    ("Clear Editor List", "Limpar a lista de programas"),
    ("Aria Clip...", "Recorte ARIA..."),
    ("Role...", "Papel ARIA..."),
    (
        "You cannot insert an aria clip at this position.",
        "Não é possível inserir um recorte ARIA nesta posição.",
    ),
    (
        "You cannot insert an aria role at this position.",
        "Não é possível dar um papel ARIA nesta posição.",
    ),
    ("What the element %1 is for:", "Para que serve o elemento %1:"),
    ("No role can be used on this tag.", "Nenhum papel pode ser usado nesta tag."),
    ("What it is for:", "Para que serve:"),
    (
        "Rebase OPF Manifest IDs on Current Filenames",
        "Refazer os ids do OPF pelos nomes dos arquivos",
    ),
    ("OPF Manifest IDs Rebased.", "Os ids do OPF agora seguem os nomes dos arquivos."),
    ("Update OPF Manifest Media Types", "Atualizar os tipos de arquivo no OPF"),
    ("OPF Manifest Mimetypes Updated.", "Os tipos de arquivo no OPF foram atualizados."),
    ("Launch External Xhtml Editor", "Abrir no editor externo de XHTML"),
    ("Set your preferred external xhtml editor:", "Programa para editar os capítulos fora daqui:"),
    (
        "Number of clipboard history items to save (0 disables):",
        "Quantos textos copiados guardar para a próxima vez (0 não guarda nenhum):",
    ),
    ("Nothing was copied yet.", "Nada foi copiado ainda."),
    (
        "The number or the letter of each one pastes it.",
        "O número ou a letra de cada um cola o texto.",
    ),
    ("Create a Custom Empty Epub", "Criar um EPUB vazio personalizado"),
    ("Write the name of the new folder first.", "Escreva antes o nome da nova pasta."),
    ("It cannot have this name.", "Não pode ter este nome."),
    ("There is one with this name already.", "Já há um com este nome."),
    ("Add File", "Adicionar arquivo"),
    (
        "A marker says where the files of its kind go. It is not in the book.",
        "Um marcador (marker) diz para onde vão os arquivos do seu tipo. Ele não fica no livro.",
    ),
    ("Every new book is to be like this", "Todo livro novo será assim"),
    ("This file has no design of a book.", "Este arquivo não tem o desenho de um livro."),
    ("A single OPF file is required.", "É preciso haver um só arquivo OPF."),
    (
        "The folder of each file stays, and the extension is part of the name.",
        "A pasta de cada arquivo continua a mesma, e a extensão faz parte do nome.",
    ),
];

/// The locales there are words for, and what each language calls itself.
pub const LANGUAGES: [(&str, &str); 2] = [("en", "English"), ("pt_BR", "Português")];

/// Translates the English words the code uses, which are Sigil's without the
/// `&` of their keyboard mnemonics.
#[derive(Clone, Default)]
pub struct Words(HashMap<String, String>);

impl Words {
    /// The words for a locale such as `pt-BR`; English when it has none.
    pub fn new(locale: &str) -> Words {
        if !locale.to_ascii_lowercase().starts_with("pt") {
            return Words::default();
        }
        let mut words: HashMap<String, String> = MORE_PORTUGUESE
            .iter()
            .map(|(source, translation)| (source.to_string(), translation.to_string()))
            .collect();
        let sigil = messages(PORTUGUESE).into_iter().chain(messages(CHESS_PORTUGUESE));
        for (source, translation) in sigil {
            words.entry(source).or_insert(translation);
        }
        Words(words)
    }

    /// The same, if it is a language there are words for.
    pub fn known(locale: &str) -> Option<Words> {
        let language = locale.split(['-', '_']).next().unwrap_or_default().to_lowercase();
        let is_known = LANGUAGES.iter().any(|(code, _)| code.starts_with(&language));
        (is_known && !language.is_empty()).then(|| Words::new(locale))
    }

    pub fn system() -> Words {
        Words::new(&sys_locale::get_locale().unwrap_or_default())
    }

    /// The ones of a locale, or of the system if none is chosen.
    pub fn chosen(locale: &str) -> Words {
        if locale.is_empty() { Words::system() } else { Words::new(locale) }
    }

    pub fn get<'a>(&'a self, english: &'a str) -> &'a str {
        self.0.get(english).map_or(english, String::as_str)
    }

    /// The words with `value` where they say `%1`.
    pub fn with(&self, english: &str, value: &str) -> String {
        self.get(english).replace("%1", value)
    }
}

fn messages(source: &str) -> Vec<(String, String)> {
    let options = roxmltree::ParsingOptions { allow_dtd: true, ..Default::default() };
    let Ok(document) = roxmltree::Document::parse_with_options(source, options) else {
        return Vec::new();
    };
    let text = |message: roxmltree::Node, name| {
        let node = message.children().find(|child| child.has_tag_name(name))?;
        let text = node.text().filter(|text| !text.is_empty())?;
        (node.attribute("type") != Some("unfinished")).then(|| text.replace('&', ""))
    };
    document
        .descendants()
        .filter(|node| node.has_tag_name("message"))
        .filter_map(|message| Some((text(message, "source")?, text(message, "translation")?)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_words_come_from_sigil_and_from_here() {
        let words = Words::new("pt-BR");
        assert_eq!(words.get("Save As..."), "Salvar como...");
        assert_eq!(words.get("Styles"), "Estilos");
        assert_eq!(words.with("Saved: %1", "a.epub"), "Salvo: a.epub");
        assert_eq!(words.get("nothing like it"), "nothing like it");
        assert_eq!(Words::new("en-US").get("Save"), "Save");
    }
}
