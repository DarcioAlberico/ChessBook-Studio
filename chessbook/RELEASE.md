# Release e verificação dos pacotes

Os pacotes são feitos por `chessbook/studio/installer/package.py`, em cada sistema. O
[README do programa](studio/README.md) diz o que é preciso ter instalado.

```bash
python chessbook/studio/installer/package.py
```

O resultado fica em `chessbook/studio/dist`. Antes de fazer o pacote, o Python que vai
dentro dele confere se tem tudo de que as extensões precisam
(`installer/check.py`); se faltar algo, o pacote não é feito.

O workflow `chessbook-studio.yml` faz os pacotes de Windows, Linux e Mac a cada mudança,
instala, abre um livro, confere e desinstala. Eles ficam guardados por 14 dias.

Para publicar, gere a lista dos arquivos, com tamanho e SHA-256, a partir da pasta que
foi empacotada:

```bash
python chessbook/tools/release_manifest.py "chessbook/studio/dist/ChessBook Studio" \
  --target windows --version 0.1.0
```

## Critérios de release

- O pacote contém o Python e não depende do Python do sistema nem do Sigil.
- O manifesto é gerado a partir do pacote, não da árvore fonte.
- `chessbook/LICENSES.md` acompanha a revisão de licenças.
- O benchmark de visão usa 60 posições por cenário e deve terminar com código 0.
- A [matriz mínima](RELEASE_MATRIX.md) tem resultado registrado.
