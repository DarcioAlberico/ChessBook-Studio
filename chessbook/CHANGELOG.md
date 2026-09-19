# Changelog — ChessBook Studio

## Próxima versão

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

