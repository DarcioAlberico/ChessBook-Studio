# Release e verificação de artefatos

As pipelines upstream continuam responsáveis por construir os artefatos de
Windows/Inno Setup, Linux/AppImage e macOS. O ChessBook Studio acrescenta dois
passos obrigatórios de auditoria para cada artefato:

1. gerar `release-manifest.json` com a lista de arquivos, tamanhos e SHA-256;
2. executar o smoke test, que falha se o runtime Python/Qt ou os módulos
   `sigil_chess` não estiverem dentro do artefato.

## Windows

```powershell
pwsh -File chessbook/tools/native_build.ps1 `
  -BuildDirectory build-native-vs `
  -Generator "Visual Studio 18 2026" `
  -Architecture x64 `
  -Build `
  -Deploy

chessbook/.venv/Scripts/python.exe chessbook/tools/release_manifest.py `
  build-native-vs/bin --target windows --version 2.8.1
chessbook/.venv/Scripts/python.exe chessbook/tools/release_smoke.py `
  build-native-vs/bin --target windows
```

O instalador Inno Setup é produzido pelo target `makeinstaller` da pipeline
Windows. O smoke test deve ser executado sobre a pasta staged antes de gerar o
instalador.

## Linux e macOS

As pipelines existentes `build_appimage2.yml`, `linux-build.yml`,
`mac-build.yml` e `mac_arm64-build.yml` fazem o build nativo e o empacotamento.
Depois de montar o AppDir ou o bundle `.app`, execute o mesmo `release_manifest.py`
e `release_smoke.py` com `--target linux` ou `--target macos`.

## Critérios de release

- O artefato contém o Python embutido e não depende de Python do sistema.
- `chess`, `numpy`, `fontTools`, Pillow e `sigil_chess` estão no runtime.
- O manifesto é gerado a partir do artefato final, não da árvore fonte.
- `chessbook/LICENSES.md` acompanha a revisão de licenças.
- O benchmark de visão usa 60 posições por cenário e deve terminar com código 0.
