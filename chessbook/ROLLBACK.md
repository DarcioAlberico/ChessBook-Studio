# Rollback de release

## Instalação local

1. Feche o Sigil e preserve o EPUB aberto.
2. Instale o artefato da última versão conhecida como boa.
3. Reabra uma cópia do EPUB, execute a validação e confirme o diagnóstico de
   dependências.
4. Não apague a pasta de preferências sem fazer backup de `sigil.ini`,
   `plugins` e `workspace`.

## Regressão de contrato

1. Identifique a versão de `BRIDGE_SCHEMA` e o primeiro commit ruim.
2. Reverta para o artefato anterior; não faça downgrade sobrescrevendo o
   arquivo original do usuário.
3. Preserve o changelog e registre a causa em `DECISIONS.md`.
4. Se houve alteração de EPUB, exporte novamente a partir da cópia original;
   não tente corrigir o container já salvo por substituição manual.

## Release automatizada

O rollback é a promoção do último artefato aprovado no armazenamento de CI,
seguida da execução da matriz mínima em `RELEASE_MATRIX.md`. A operação não
remove branches, tags, dados do usuário ou artefatos históricos.

