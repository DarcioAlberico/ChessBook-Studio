//! The words of the interface, in the language of the system.

use std::collections::HashMap;
use std::io::Read as _;

use flate2::read::DeflateDecoder;

use crate::rtl;

mod told;

/// What each of Sigil's translations says, packed by `build.rs`.
const PACKED: &[(&str, &[u8])] = &include!(concat!(env!("OUT_DIR"), "/languages.rs"));

/// What the user sees most of what Sigil has no words for. The texts of each
/// language are in the order of the English ones.
const MORE: &str = include_str!("more_words.txt");

const UNDOABLE: &str = "Edit, Undo Book Change takes it back while the book is open.";

/// What Sigil has no words for, or none in Portuguese, or only half of them.
const MORE_PORTUGUESE: &[(&str, &str)] = &[
    (UNDOABLE, "Editar, Desfazer mudança do livro, volta atrás enquanto o livro estiver aberto."),
    ("Undo Book Change", "Desfazer mudança do livro"),
    ("Redo Book Change", "Refazer mudança do livro"),
    ("There is no change of the book to undo.", "Não há mudança do livro para desfazer."),
    ("There is no change of the book to do again.", "Não há mudança do livro para refazer."),
    (
        "The last change of the book was undone. Files: %1",
        "A última mudança do livro foi desfeita. Arquivos: %1",
    ),
    (
        "The change of the book was done again. Files: %1",
        "A mudança do livro foi refeita. Arquivos: %1",
    ),
    (
        "These files were changed since then, and will lose what was changed in them. \
         Do you want to go on?",
        "Estes arquivos foram alterados depois disso e perderão o que foi alterado neles. \
         Quer continuar?",
    ),
    (
        "To have a PDF, choose to save as PDF in the dialog to print.",
        "Para ter um PDF, escolha salvar como PDF na janela de impressão.",
    ),
    (
        "Shows the first game with this design in your web browser.",
        "Mostra a primeira partida com este estilo no navegador.",
    ),
    ("Python did not answer.", "O Python não respondeu."),
    ("The chess plugins cannot work: %1", "As extensões de xadrez não podem funcionar: %1"),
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
    ("View Image...", "Ver imagem..."),
    ("Selected files: %1", "Arquivos escolhidos: %1"),
    ("Linked now in %1 of them", "Hoje em %1 deles"),
    (
        "The last ones prevail over the first. The files left out lose their links.",
        "As últimas valem sobre as primeiras. As que ficam sem marca perdem o vínculo.",
    ),
    (
        "They run in this order. The files left out lose their links.",
        "Eles rodam nesta ordem. Os que ficam sem marca perdem o vínculo.",
    ),
    ("Used In", "Usado em"),
    ("Resize", "Redimensionar"),
    ("Image copied.", "Imagem copiada."),
    ("Left edge", "Borda esquerda"),
    ("Top edge", "Borda de cima"),
    ("Keep the proportions", "Manter as proporções"),
    (
        "Drag over the part of the image that is to stay.",
        "Arraste sobre a parte da imagem que deve ficar.",
    ),
    ("An animated image cannot be changed here.", "Uma imagem animada não pode ser alterada aqui."),
    (
        "The cursor is not in the tag of an image of the book.",
        "O cursor não está na tag de uma imagem do livro.",
    ),
    ("The book has no table of contents.", "O livro não tem sumário."),
    ("Add To Clips...", "Adicionar aos recortes..."),
    ("Toggle Line Wrap Mode", "Quebrar ou não as linhas longas"),
    ("TOC entries renumbered.", "Entradas do sumário renumeradas."),
    ("The chapter was mended.", "O capítulo foi reparado."),
    ("There was nothing to change in the chapter.", "Não havia nada a mudar no capítulo."),
    ("Cycle Custom CSS", "Trocar o CSS próprio da página"),
    (
        "Write a style sheet for the page in %1 to have it used here.",
        "Escreva uma folha de estilo para a página em %1 para usá-la aqui.",
    ),
    ("The page has no style of yours.", "A página está sem o seu estilo."),
    ("Style of the page: %1", "Estilo da página: %1"),
    ("The book has no NCX.", "O livro não tem um NCX."),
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
        "%1 diagram(s) replaced across %2 file(s).\n\nThe original images are still in the book. Undo in a file puts its images back, one at a time.",
        "Diagramas substituídos: %1, em %2 arquivo(s).\n\nAs imagens originais continuam no livro. Desfazer, em cada arquivo, devolve as imagens dele, uma por vez.",
    ),
    ("Replace the Approved", "Substituir os aprovados"),
    ("Leave This One", "Deixar este como está"),
    (
        "Least certain first. Compare each with its image and correct it: only what you approve is replaced.",
        "Primeiro os menos certos. Compare cada um com a imagem e corrija: só o que você aprovar é substituído.",
    ),
    (
        "%1 of %2 images read, %3 with something doubtful. %4 approved for replacement, freeing about %5 KB.",
        "Imagens lidas: %1 de %2, com alguma dúvida: %3. Aprovados para substituir: %4, liberando cerca de %5 KB.",
    ),
    (
        "Read by the trained network with %2 at the bottom, %3 per cent confident.",
        "Lido pela rede treinada com %2 embaixo, %3 por cento de confiança.",
    ),
    ("The picture is upside down", "A imagem está de cabeça para baixo"),
    (
        "this diagram carries no coordinates, so White at the bottom was assumed",
        "este diagrama não tem coordenadas; supus as brancas embaixo",
    ),
    (
        "this diagram carries no coordinates, so which way round it is was guessed from where the pieces stand",
        "este diagrama não tem coordenadas; o lado de que é visto foi suposto pelo lugar das peças",
    ),
    (
        "only one side has pieces on this board, so which way round it is cannot be guessed; White at the bottom was assumed",
        "só um lado tem peças neste tabuleiro, e não se pode saber de que lado é visto; supus as brancas embaixo",
    ),
    (
        "the position read from this diagram is not legal and could not be repaired; check the squares marked uncertain",
        "a posição lida deste diagrama não é legal e não pôde ser corrigida; confira as casas marcadas como incertas",
    ),
    ("no template set matched this diagram", "nenhuma fonte de xadrez se parece com este diagrama"),
    (
        "no chessboard pattern was found in this image",
        "nenhum tabuleiro foi encontrado nesta imagem",
    ),
    (
        "the position read from this diagram is not legal; check it",
        "a posição lida deste diagrama não é legal; confira",
    ),
    (
        "it is not certain that this picture is the right way up",
        "não é certo que esta imagem esteja de cabeça para cima",
    ),
    (
        "the pieces stand as if this board were the other way round; check it",
        "as peças estão como se o tabuleiro fosse visto do outro lado; confira",
    ),
    (
        "this picture shows more than one board, and only one of them was read",
        "esta imagem mostra mais de um tabuleiro, e só um deles foi lido",
    ),
    ("the rest of the image stays", "o resto da imagem fica"),
    ("Show the whole image", "Mostrar a imagem inteira"),
    (
        "Draw only the board anew and keep the rest of the image",
        "Redesenhar só o tabuleiro e manter o resto da imagem",
    ),
    ("Read Every Board of This Image", "Ler todos os tabuleiros desta imagem"),
    (
        "Board drawn anew in the image, in %1 file(s).",
        "Tabuleiro redesenhado na imagem, em %1 arquivo(s).",
    ),
    (
        "the rank and file labels disagree about which way round this diagram is; check it before using the position",
        "as letras e os números não concordam sobre o lado de que o diagrama é visto; confira antes de usar a posição",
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
    ("It came with the program.", "Ela veio com o programa."),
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
    (
        "Put a diagram where each [[FEN: ...]] mark of the chapters is.",
        "Pôr um diagrama no lugar de cada marca [[FEN: ...]] dos capítulos.",
    ),
    (
        "Translate the prose of the book. Say from which language into which and, if you want, by \
         which service: google, ollama, deepl or google-cloud.",
        "Traduzir a prosa do livro. Diga de que idioma para qual e, se quiser, por qual serviço: \
         google, ollama, deepl ou google-cloud.",
    ),
    ("[Languages here, as in: en pt]", "[Idiomas aqui, como em: en pt]"),
    ("Say from which language into which, as in: %1", "Diga de que idioma para qual, como em: %1"),
    (
        "The service %1 cannot be used now. These can: %2",
        "O serviço %1 não pode ser usado agora. Estes podem: %2",
    ),
    ("The translation was cancelled.", "A tradução foi cancelada."),
    ("Put Diagrams in [[FEN: ...]] Marks", "Pôr Diagramas nas Marcas [[FEN: ...]]"),
    (
        "There is no [[FEN: ...]] mark in the chapters.",
        "Não há nenhuma marca [[FEN: ...]] nos capítulos.",
    ),
    (
        "The book has lost its games, and was repaired from its chapters. Values of the headers: \
         %1, diagrams: %2.",
        "O livro perdeu as partidas e foi recuperado a partir dos capítulos. Valores dos \
         cabeçalhos: %1, diagramas: %2.",
    ),
    ("Diagrams put in place: %1", "Diagramas colocados: %1"),
    (
        "These marks do not have a position that can be read, and were left as they are:",
        "Estas marcas não têm uma posição que se possa ler e ficaram como estavam:",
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
    ("Ollama, on this computer (%1)", "Ollama, neste computador (%1)"),
    ("DeepL, with your key", "DeepL, com a sua chave"),
    ("Google Cloud Translation, with your key", "Google Cloud Translation, com a sua chave"),
    ("Google Translate, free and without a key", "Google Tradutor, grátis e sem chave"),
    ("Let the service guess", "Deixar o serviço adivinhar"),
    ("Preparing the translation...", "Preparando a tradução..."),
    (
        "The service asked to wait. It is asked again in %1 s.",
        "O serviço pediu para esperar. Novo pedido em %1 s.",
    ),
    (
        "The service did not answer (%2). It is asked again in %1 s.",
        "O serviço não respondeu (%2). Novo pedido em %1 s.",
    ),
    (
        "Cancel changes nothing. What was translated until then is kept, and is not asked for again the next time.",
        "Cancelar não muda nada. O que já foi traduzido fica guardado e não é pedido de novo na próxima vez.",
    ),
    (
        "Translates the prose of the book. The moves, the diagrams, the names of the players and the code stay as they are.",
        "Traduz o texto do livro. Os lances, os diagramas, os nomes dos jogadores e o código ficam como estão.",
    ),
    (
        "The book says its language is %1, but it is written in the letters of %2.",
        "O livro diz que está em %1, mas está escrito com as letras de %2.",
    ),
    ("Only the selected chapters (%1)", "Só os capítulos selecionados (%1)"),
    (
        "Translates the comments of the games into another file. The moves stay as they are, in English notation.",
        "Traduz os comentários das partidas em outro arquivo. Os lances ficam como estão, em notação inglesa.",
    ),
    ("Games: %1", "Partidas: %1"),
    (
        "%1 part(s) of the file could not be read, and will not be in the translated one. The first: %2",
        "%1 parte(s) do arquivo não puderam ser lidas e não estarão no traduzido. A primeira: %2",
    ),
    ("Translate from:", "Traduzir de:"),
    ("Translate into:", "Traduzir para:"),
    ("Service:", "Serviço:"),
    (
        "In a short text, such as a comment, the service often guesses wrong.",
        "Em textos curtos, como um comentário, o serviço erra bastante ao adivinhar.",
    ),
    (
        "Change the letters of the pieces in the prose (%1 to %2)",
        "Trocar as letras das peças no texto (%1 por %2)",
    ),
    (
        "The moves of the games do not change here: their letters are chosen in Book Style.",
        "Os lances das partidas não mudam aqui: as letras deles são escolhidas em Estilo do livro.",
    ),
    (
        "The text is sent to this service over the internet.",
        "O texto é enviado a este serviço pela internet.",
    ),
    (
        "The settings of the services could not be read: %1",
        "Não foi possível ler os ajustes dos serviços: %1",
    ),
    ("Keys and glossary", "Chaves e glossário"),
    ("Glossary and Keys...", "Glossário e chaves..."),
    ("Glossary", "Glossário"),
    ("Translation services", "Serviços de tradução"),
    (
        "Your own words for the translation, and the keys of the services.",
        "As suas palavras para a tradução e as chaves dos serviços.",
    ),
    ("Replace in the translation", "Trocar na tradução"),
    ("Replace before translating", "Trocar antes de traduzir"),
    ("Only warn in the report", "Só avisar no relatório"),
    (
        "Here you say how a word is to be in the translation. The moves are not touched.",
        "Aqui você diz como uma palavra deve ficar na tradução. Os lances não mudam.",
    ),
    ("Show the words of the program too", "Mostrar também as palavras do programa"),
    ("Word", "Palavra"),
    ("Replace by", "Trocar por"),
    ("What to do", "O que fazer"),
    ("Languages", "Idiomas"),
    (
        "Into which language, as pt; from which into which, as en>pt; or * for all of them.",
        "Para qual idioma, como pt; de qual para qual, como en>pt; ou * para todos.",
    ),
    ("Your words: %1", "Suas palavras: %1"),
    (
        "Say which word is to be replaced by \"%1\".",
        "Diga qual palavra deve ser trocada por \"%1\".",
    ),
    (
        "Google Translate needs no key. The others are offered when they have one, or when Ollama is running.",
        "O Google Tradutor não precisa de chave. Os outros aparecem quando têm a chave deles, ou quando o Ollama está rodando.",
    ),
    ("DeepL key:", "Chave do DeepL:"),
    ("Google Cloud key:", "Chave do Google Cloud:"),
    ("Address of Ollama:", "Endereço do Ollama:"),
    ("Model of Ollama:", "Modelo do Ollama:"),
    ("Show the keys", "Mostrar as chaves"),
    (
        "The keys are kept on this computer, in a file that anyone who uses your account can read.",
        "As chaves ficam neste computador, num arquivo que qualquer pessoa que use a sua conta consegue ler.",
    ),
    (
        "This file could not be read, and is left as it is: %1",
        "Não foi possível ler este arquivo, e ele fica como está: %1",
    ),
    ("Open the folder of these files", "Abrir a pasta destes arquivos"),
    (
        "Another program changed %1 while this window was open. Nothing was saved: close it and open it again.",
        "Outro programa alterou %1 enquanto esta janela estava aberta. Nada foi salvo: feche a janela e abra de novo.",
    ),
    ("Glossary and keys saved.", "Glossário e chaves salvos."),
    ("Save Book as PDF", "Salvar livro como PDF"),
    ("Save...", "Salvar..."),
    ("Paper:", "Papel:"),
    ("Book (16 × 23 cm)", "Livro (16 × 23 cm)"),
    ("Book (6 × 9 in)", "Livro (15,2 × 22,9 cm)"),
    ("Letter (8.5 × 11 in)", "Carta (21,6 × 27,9 cm)"),
    ("A4 (21 × 29.7 cm)", "A4 (21 × 29,7 cm)"),
    ("A5 (14.8 × 21 cm)", "A5 (14,8 × 21 cm)"),
    ("B5 (17.6 × 25 cm)", "B5 (17,6 × 25 cm)"),
    ("Number the pages", "Numerar as páginas"),
    ("Problems found: %1", "Problemas encontrados: %1"),
    ("Begin each chapter on a new page", "Começar cada capítulo em página nova"),
    ("Open the PDF when it is ready", "Abrir o PDF quando ficar pronto"),
    (
        "The headings and the table of contents become the bookmarks of the PDF.",
        "Os títulos e o sumário viram os marcadores do PDF.",
    ),
    (
        "A PDF is being written. Wait for it to be ready.",
        "Um PDF está sendo gravado. Espere ele ficar pronto.",
    ),
    ("Writing the PDF...", "Gravando o PDF..."),
    ("PDF saved to %1.", "PDF salvo em %1."),
    ("The PDF was not written. Try again.", "O PDF não foi gravado. Tente de novo."),
    (
        "Different texts: %1. Translated now: %2, from memory: %3, left as they were: %4, to be checked: %5.",
        "Textos diferentes: %1. Traduzidos agora: %2, da memória: %3, deixados como estavam: %4, para conferir: %5.",
    ),
    (
        "Not in the letters of the language they are translated from, and left as they were: %1.",
        "Sem as letras do idioma de origem, e deixados como estavam: %1.",
    ),
    ("The service stopped answering: %1", "O serviço parou de responder: %1"),
    ("The most common reason: %1", "O motivo mais comum: %1"),
    ("These settings could not be read: %1", "Não foi possível ler estes ajustes: %1"),
    ("What to check is in %1.", "O que conferir está em %1."),
    ("There is no prose to translate.", "Não há texto para traduzir."),
    (
        "The service stopped answering, and the book was not changed: %1\nWhat was translated is kept, and is not asked for again the next time.",
        "O serviço parou de responder, e o livro não foi alterado: %1\nO que foi traduzido fica guardado e não é pedido de novo na próxima vez.",
    ),
    (
        "Nothing was saved. What was translated is kept: translate again to choose where to save it.",
        "Nada foi salvo. O que foi traduzido fica guardado: traduza de novo para escolher onde salvar.",
    ),
    ("Translated games saved to %1.", "Partidas traduzidas salvas em %1."),
    ("Translate Book", "Traduzir livro"),
    ("Translate PGN", "Traduzir PGN"),
    ("Translate PGN...", "Traduzir PGN..."),
    ("Translate", "Traduzir"),
    ("Could not translate: %1", "Não foi possível traduzir: %1"),
    ("Choose two different languages.", "Escolha dois idiomas diferentes."),
    (
        "Book translated in memory. Save it to keep the translation.",
        "Livro traduzido na memória. Salve para manter a tradução.",
    ),
    ("Brazilian Portuguese", "Português do Brasil"),
    ("European Portuguese", "Português de Portugal"),
];

/// What is as good as a text of Sigil that says it a little differently.
const ALIKE: &[(&str, &str)] = &[
    ("Add Dictionary...", "Add Dictionary"),
    ("Browse...", "Browse"),
    ("Clip %1", "Clip 1"),
    ("Entities", "Entities:"),
    ("Export All...", "Export All"),
    ("Export...", "Export"),
    ("Filter", "Filter:"),
    ("Find and Replace...", "Find  Replace..."),
    ("Fonts", "Fonts:"),
    ("Hide Find & Replace...", "Hide Find  Replace..."),
    ("Import...", "Import"),
    ("Move...", "Move"),
    ("Other Application...", "Other Application"),
    ("Paste From Clipboard History", "Edit/Paste From Clipboard History..."),
    ("Paste From Clipboard History...", "Edit/Paste From Clipboard History..."),
    ("Python Function Replace...", "Python Function Replace"),
    ("RegEx Rename...", "RegEx Rename"),
    ("Rename...", "Rename"),
    ("Run Automate List %1", "Run Automate List 1"),
    ("Run Plugin %1", "Run Plugin 1"),
    ("Styles", "Stylesheet"),
    ("The filename \"%1\" is already in use.", "The filename \"%1\" is already in use.\n"),
    ("Up to level %1", "Up to level"),
];

/// The locales there are words for, and what each language calls itself.
pub const LANGUAGES: [(&str, &str); 20] = [
    ("ar", "العربية"),
    ("ca", "Català"),
    ("cs", "Čeština"),
    ("de", "Deutsch"),
    ("en", "English"),
    ("es", "Español"),
    ("fi", "Suomi"),
    ("fr", "Français"),
    ("it", "Italiano"),
    ("ja", "日本語"),
    ("ko", "한국어"),
    ("nl", "Nederlands"),
    ("pl", "Polski"),
    ("pt_BR", "Português"),
    ("ru", "Русский"),
    ("sr", "Српски"),
    ("tr", "Türkçe"),
    ("uk", "Українська"),
    ("zh_CN", "简体中文"),
    ("zh_TW", "繁體中文"),
];

/// The one of [`LANGUAGES`] that a locale such as `pt-PT` or `zh-Hant-HK` has.
pub fn nearest(locale: &str) -> Option<&'static str> {
    let locale = locale.replace('-', "_").to_lowercase();
    let mut parts = locale.split('_');
    let language = parts.next()?;
    let is_traditional = parts.any(|part| ["hant", "tw", "hk", "mo"].contains(&part));
    let mut codes = LANGUAGES.iter().map(|(code, _)| *code);
    match language {
        "zh" if is_traditional => Some("zh_TW"),
        "zh" => Some("zh_CN"),
        _ => codes.find(|code| code.split('_').next() == Some(language)),
    }
}

/// The translation of a text of Sigil, made to say one of [`ALIKE`].
fn shaped(text: &str, alike: &str, translation: &str) -> String {
    let mut words = translation.trim_end();
    if alike.contains('/') {
        words = words.rsplit(['/', '／']).next().unwrap_or(words);
    }
    if alike.ends_with(':') {
        words = words.trim_end_matches([':', '：', ' ', '\u{a0}']);
    }
    let mut words = words.trim_end_matches(['.', '…']).to_string();
    if text.contains("%1") && alike.ends_with('1') {
        words = words.replace('1', "%1");
    } else if text.ends_with(" %1") {
        words += " %1";
    }
    let end = if text.ends_with("...") {
        "..."
    } else if text.ends_with('.') {
        "."
    } else {
        ""
    };
    words + end
}

/// Translates the English words the code uses, which are Sigil's without the
/// `&` of their keyboard mnemonics.
#[derive(Clone, Default)]
pub struct Words {
    shown: HashMap<String, String>,
    /// The ones that a book has otherwise than the window shows them.
    written: HashMap<String, String>,
    /// Whether what the chess core says has words too.
    knows_core: bool,
}

/// What [`MORE`] says in a language.
fn more(code: &str) -> impl Iterator<Item = &'static str> {
    let sections = MORE.split("\n\n").map(|section| section.trim().lines());
    let mut sections = sections.filter(move |lines| {
        lines.clone().next().is_some_and(|line| line.trim_matches(['[', ']']) == code)
    });
    sections.next().into_iter().flatten().skip(1)
}

impl Words {
    /// The words for a locale such as `pt-BR`; English when it has none.
    pub fn new(locale: &str) -> Words {
        let nearest = nearest(locale);
        let Some((code, packed)) = PACKED.iter().find(|(code, _)| Some(*code) == nearest) else {
            return Words::default();
        };
        let mut words = unpacked(packed);
        for (text, alike) in ALIKE {
            if !words.contains_key(*text)
                && let Some(translation) = words.get(*alike)
            {
                words.insert(text.to_string(), shaped(text, alike, translation));
            }
        }
        let own = more("en").zip(more(code));
        words.extend(own.map(|(text, own)| (text.to_string(), own.to_string())));
        if *code == "pt_BR" {
            let more = MORE_PORTUGUESE.iter();
            words.extend(more.map(|(text, own)| (text.to_string(), own.to_string())));
        }
        if *code != "ar" {
            let knows_core = *code == "pt_BR";
            return Words { shown: words, written: HashMap::new(), knows_core };
        }
        let shown = words.iter().map(|(text, own)| (text.clone(), rtl::drawn(own))).collect();
        Words { shown, written: words, knows_core: false }
    }

    /// The same, if it is a language there are words for.
    pub fn known(locale: &str) -> Option<Words> {
        nearest(locale).map(|_| Words::new(locale))
    }

    pub fn system() -> Words {
        Words::new(&sys_locale::get_locale().unwrap_or_default())
    }

    /// The ones of a locale, or of the system if none is chosen.
    pub fn chosen(locale: &str) -> Words {
        if locale.is_empty() { Words::system() } else { Words::new(locale) }
    }

    pub fn get<'a>(&'a self, english: &'a str) -> &'a str {
        self.shown.get(english).map_or(english, String::as_str)
    }

    /// The same, for the text of a book and not for the window.
    pub fn written<'a>(&'a self, english: &'a str) -> &'a str {
        self.written.get(english).map_or_else(|| self.get(english), String::as_str)
    }

    /// A question of Sigil's about what there it cannot take back, and here can.
    pub fn undoable(&self, question: &str) -> String {
        let asked = self.get(question);
        let asked = asked.split_once('\n').map_or(asked, |(asked, _)| asked);
        format!("{asked}\n{}", self.get(UNDOABLE))
    }

    /// What the chess core or the reader of XML said, which has values in the
    /// middle of it, in the words of the language if it has them.
    pub fn told(&self, said: &str) -> String {
        let known = self.get(said);
        if known == said && self.knows_core { told::told(said) } else { known.to_string() }
    }

    /// The words with `value` where they say `%1`.
    pub fn with(&self, english: &str, value: &str) -> String {
        self.get(english).replace("%1", value)
    }
}

fn unpacked(packed: &[u8]) -> HashMap<String, String> {
    let mut text = String::new();
    if DeflateDecoder::new(packed).read_to_string(&mut text).is_err() {
        return HashMap::new();
    }
    let mut parts = text.split('\0').map(str::to_string);
    std::iter::from_fn(|| Some((parts.next()?, parts.next()?))).collect()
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

    #[test]
    fn every_language_of_sigil_has_its_words() {
        let of_sigil: Vec<&str> = PACKED.iter().map(|(code, _)| *code).collect();
        assert_eq!(of_sigil, LANGUAGES.map(|(code, _)| code));
        for (code, _) in LANGUAGES.iter().filter(|(code, _)| *code != "en") {
            let words = Words::new(code);
            assert!(words.shown.len() > 2500, "{code} has {}", words.shown.len());
            // Not every translation is whole.
            let alike = ALIKE.iter().filter(|(text, _)| words.get(text) != *text);
            assert!(alike.count() > ALIKE.len() - 4, "{code}");
            for text in ALIKE.iter().map(|(text, _)| *text).chain(more("en")) {
                let own = words.get(text);
                assert_eq!(own.contains("%1"), text.contains("%1"), "{code}: {own}");
                assert_eq!(own.contains("%2"), text.contains("%2"), "{code}: {own}");
            }
            // A few are the same words in the other language.
            let said = more("en").filter(|text| words.get(text) != *text);
            assert!(said.count() > 35, "{code}");
            assert!(*code == "pt_BR" || more(code).count() == more("en").count(), "{code}");
        }
    }

    #[test]
    fn a_locale_has_the_nearest_language() {
        for (locale, code) in [
            ("pt-PT", Some("pt_BR")),
            ("de_AT", Some("de")),
            ("zh-Hant-HK", Some("zh_TW")),
            ("zh", Some("zh_CN")),
            ("en-GB", Some("en")),
            ("e", None),
            ("eo", None),
            ("", None),
        ] {
            assert_eq!(nearest(locale), code, "{locale}");
        }
    }

    #[test]
    fn a_text_is_made_of_one_that_is_alike() {
        let words = Words::new("de");
        assert_eq!(words.get("Rename..."), "Umbenennen...");
        assert_eq!(Words::new("ja").get("Insert"), "挿入");
        assert_eq!(words.with("Run Plugin %1", "3").matches('3').count(), 1);
    }

    #[test]
    fn a_book_has_arabic_as_it_is_written() {
        let words = Words::new("ar");
        assert_eq!(words.get("Close Book"), "الكتاب إغلاق");
        assert_eq!(words.written("Close Book"), "إغلاق الكتاب");
        assert_eq!(Words::new("fr").written("Close Book"), "Fermer le livre");
    }
}
