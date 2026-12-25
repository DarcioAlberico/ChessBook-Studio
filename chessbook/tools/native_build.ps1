[CmdletBinding()]
param(
    [string]$BuildDirectory = "build-native",
    [string]$Generator = "Ninja",
    [string]$Architecture = "x64",
    [string]$CMakePath = "",
    [string]$Qt6Dir = "",
    [ValidateSet("Debug", "Release", "RelWithDebInfo")]
    [string]$Configuration = "Release",
    [switch]$Build,
    [switch]$Deploy
)

$ErrorActionPreference = "Stop"

$repositoryRoot = (Resolve-Path (Join-Path $PSScriptRoot "../..")).Path
$buildPath = [IO.Path]::GetFullPath((Join-Path $repositoryRoot $BuildDirectory))

function Require-Command([string]$Name, [string]$Hint) {
    if (-not (Get-Command $Name -ErrorAction SilentlyContinue)) {
        throw "$Name não foi encontrado. $Hint"
    }
}

if ($CMakePath) {
    if (-not (Test-Path -LiteralPath $CMakePath -PathType Leaf)) {
        throw "CMakePath não aponta para um executável: $CMakePath"
    }
    $cmake = (Resolve-Path -LiteralPath $CMakePath).Path
}
else {
    $cmakeCommand = Get-Command "cmake" -ErrorAction SilentlyContinue
    if ($cmakeCommand) {
        $cmake = $cmakeCommand.Source
    }
    else {
        $visualStudioCMake = Get-ChildItem `
            "C:\Program Files (x86)\Microsoft Visual Studio" `
            -Filter "cmake.exe" -Recurse -File -ErrorAction SilentlyContinue |
            Where-Object { $_.FullName -match "CommonExtensions\\Microsoft\\CMake" } |
            Select-Object -First 1
        if (-not $visualStudioCMake) {
            throw "cmake não foi encontrado. Instale CMake 3.18 ou superior."
        }
        $cmake = $visualStudioCMake.FullName
        Write-Host "CMake detectado: $cmake"
    }
}

if ($Generator -eq "Ninja") {
    Require-Command "ninja" "Instale Ninja ou escolha um gerador disponível com -Generator."
}

if (-not $env:Qt6_DIR -and -not $env:CMAKE_PREFIX_PATH) {
    if ($Qt6Dir) {
        $env:Qt6_DIR = $Qt6Dir
    }
    else {
        $qtCandidate = Get-ChildItem "C:\Qt" -Directory -ErrorAction SilentlyContinue |
            ForEach-Object { Join-Path $_.FullName "msvc2022_64\lib\cmake\Qt6" } |
            Where-Object { Test-Path -LiteralPath $_ -PathType Container } |
            Select-Object -First 1
        if ($qtCandidate) {
            $env:Qt6_DIR = $qtCandidate
            Write-Host "Qt6 detectado: $env:Qt6_DIR"
        }
        else {
            Write-Warning "Qt6_DIR/CMAKE_PREFIX_PATH não está definido; o CMake tentará localizar o Qt6 pelo ambiente."
        }
    }
}

New-Item -ItemType Directory -Force -Path $buildPath | Out-Null

$configureArguments = @(
    "-S", $repositoryRoot,
    "-B", $buildPath,
    "-G", $Generator,
    "-DCMAKE_BUILD_TYPE=$Configuration",
    "-DPKG_SYSTEM_PYTHON=1"
)
if ($Generator -like "Visual Studio*") {
    $configureArguments += @("-A", $Architecture)
}
if ($env:Qt6_DIR) {
    $configureArguments += "-DQt6_DIR=$env:Qt6_DIR"
}

Write-Host "Configurando ChessBook Studio em $buildPath"
& $cmake @configureArguments
if ($LASTEXITCODE -ne 0) {
    throw "A configuração CMake falhou com código $LASTEXITCODE."
}

if ($Build) {
    Write-Host "Compilando configuração $Configuration"
    & $cmake --build $buildPath --config $Configuration --parallel
    if ($LASTEXITCODE -ne 0) {
        throw "A compilação nativa falhou com código $LASTEXITCODE."
    }
    Write-Host "Build concluído: $buildPath"
}
else {
    Write-Host "Configuração concluída. Use -Build para compilar."
}

if ($Deploy) {
    $executable = Join-Path $buildPath "bin/Sigil.exe"
    if (-not (Test-Path -LiteralPath $executable -PathType Leaf)) {
        throw "Sigil.exe não existe em $executable. Use -Build antes de -Deploy."
    }

    $qtRoot = Split-Path (Split-Path (Split-Path $env:Qt6_DIR -Parent) -Parent) -Parent
    $windeployqt = Join-Path $qtRoot "bin/windeployqt.exe"
    if (-not (Test-Path -LiteralPath $windeployqt -PathType Leaf)) {
        throw "windeployqt não foi encontrado em $windeployqt."
    }

    Write-Host "Copiando runtime Qt para $buildPath/bin"
    & $windeployqt --release --no-translations --no-compiler-runtime `
        --dir (Join-Path $buildPath "bin") `
        --libdir (Join-Path $buildPath "bin") $executable
    if ($LASTEXITCODE -ne 0) {
        throw "O deployment Qt falhou com código $LASTEXITCODE."
    }

    # The normal Windows installer target also stages these files.  A raw
    # windeployqt pass only handles Qt DLLs, so a development deployment must
    # copy the application resources explicitly or the first launch has no
    # icon theme and reports hundreds of missing :/main/*.svg resources.
    $packageRoot = Join-Path $buildPath "bin"
    $iconThemeRoot = Join-Path $packageRoot "iconthemes"
    New-Item -ItemType Directory -Force -Path $iconThemeRoot | Out-Null
    foreach ($resourceName in @("main.rcc", "fluent.rcc", "material.rcc")) {
        $resourceCandidates = @(
            (Join-Path $buildPath $resourceName),
            (Join-Path (Join-Path $buildPath "src") $resourceName)
        )
        $resource = $resourceCandidates |
            Where-Object { Test-Path -LiteralPath $_ -PathType Leaf } |
            Select-Object -First 1
        if (-not $resource) {
            throw "Recurso binário Qt não encontrado: $resourceName"
        }
        Copy-Item -LiteralPath $resource -Destination (Join-Path $iconThemeRoot $resourceName) -Force
    }

    $resourceDirectories = @(
        @{ Source = (Join-Path $repositoryRoot "src/Resource_Files/python3lib"); Destination = (Join-Path $packageRoot "python3lib") },
        @{ Source = (Join-Path $repositoryRoot "src/Resource_Files/plugin_launchers/python"); Destination = (Join-Path $packageRoot "plugin_launchers/python") },
        @{ Source = (Join-Path $repositoryRoot "src/Resource_Files/dictionaries"); Destination = (Join-Path $packageRoot "hunspell_dictionaries") },
        @{ Source = (Join-Path $repositoryRoot "src/Resource_Files/examples"); Destination = (Join-Path $packageRoot "examples") }
    )
    foreach ($resourceDirectory in $resourceDirectories) {
        if (Test-Path -LiteralPath $resourceDirectory.Source -PathType Container) {
            New-Item -ItemType Directory -Force -Path $resourceDirectory.Destination | Out-Null
            Get-ChildItem -LiteralPath $resourceDirectory.Source -Force |
                Copy-Item -Destination $resourceDirectory.Destination -Recurse -Force
        }
    }

    $translationSources = @(
        (Join-Path $buildPath "src"),
        (Join-Path $buildPath "translations")
    )
    $translationFiles = $translationSources |
        Where-Object { Test-Path -LiteralPath $_ -PathType Container } |
        ForEach-Object { Get-ChildItem -LiteralPath $_ -Filter '*.qm' -File -ErrorAction SilentlyContinue }
    if ($translationFiles) {
        $translationDestination = Join-Path $packageRoot "translations"
        New-Item -ItemType Directory -Force -Path $translationDestination | Out-Null
        $translationFiles | Copy-Item -Destination $translationDestination -Force
    }
    Write-Host "Recursos do pacote copiados para $packageRoot"

    $cache = Join-Path $buildPath "CMakeCache.txt"
    $pythonLine = Select-String -LiteralPath $cache -Pattern '^_?Python3_EXECUTABLE(?::[^=]+)?=(.*)$' |
        Select-Object -First 1
    if ($pythonLine) {
        $pythonExe = $pythonLine.Matches[0].Groups[1].Value
        $pythonDir = Split-Path $pythonExe -Parent
        $pythonDll = Get-ChildItem $pythonDir -Filter "python*.dll" -File -ErrorAction SilentlyContinue |
            Where-Object { $_.Name -match '^python\d+\.dll$' } |
            Sort-Object { $_.BaseName.Length } -Descending |
            Select-Object -First 1
        if ($pythonDll) {
            $pythonDestination = Join-Path (Join-Path $buildPath "bin") $pythonDll.Name
            if (-not (Test-Path -LiteralPath $pythonDestination -PathType Leaf)) {
                Copy-Item -LiteralPath $pythonDll.FullName -Destination $pythonDestination -Force
                Write-Host "Copiado runtime Python: $($pythonDll.FullName)"
            }
            else {
                Write-Host "Runtime Python já está no destino: $pythonDestination"
            }
            # The compiled chess core uses the stable ABI, which is this DLL.
            Copy-Item -LiteralPath (Join-Path $pythonDir "python3.dll") `
                -Destination (Join-Path $buildPath "bin") -Force

            # The embedded interpreter is isolated and cannot see the host
            # installation's Lib directory. A development deployment therefore
            # needs the standard library and native stdlib extensions beside
            # the executable; otherwise even `import traceback` fails before
            # Sigil can display the real Python exception.
            $pythonRoot = Split-Path $pythonExe -Parent
            foreach ($runtimeDirectory in @("Lib", "DLLs")) {
                $sourceDirectory = Join-Path $pythonRoot $runtimeDirectory
                $destinationDirectory = Join-Path (Join-Path $buildPath "bin") $runtimeDirectory
                if (Test-Path -LiteralPath $sourceDirectory -PathType Container) {
                    Copy-Item -LiteralPath $sourceDirectory -Destination $destinationDirectory `
                        -Recurse -Force
                    Write-Host "Copiado runtime Python: $sourceDirectory"
                    # PySide6 6.11.0 with Python 3.14 crashes every plugin
                    # dialog left open for a few seconds (access violation in
                    # PyObject_Malloc); 6.11.2 fixed it. The host installation
                    # is what gets copied, so check it here, at the source.
                    $pysideInfo = Get-ChildItem -LiteralPath (Join-Path $destinationDirectory "site-packages") `
                        -Filter "pyside6-*.dist-info" -Directory -ErrorAction SilentlyContinue |
                        Select-Object -First 1
                    if ($pysideInfo -and $pysideInfo.Name -match "pyside6-(\d+)\.(\d+)\.(\d+)") {
                        $pysideVersion = [Version]::new([int]$Matches[1], [int]$Matches[2], [int]$Matches[3])
                        if ($pysideVersion -lt [Version]::new(6, 11, 2)) {
                            Write-Warning ("PySide6 {0} no Python de origem: os diálogos dos plugins " +
                                "caem com Python 3.14 (corrigido em 6.11.2). Atualize com " +
                                "'python -m pip install --upgrade PySide6>=6.11.2' e repita o deploy.") -f $pysideVersion
                        }
                    }
                }
                else {
                    Write-Warning "Diretório Python não encontrado: $sourceDirectory"
                }
            }
        }
        else {
            Write-Warning "DLL do Python não foi encontrada ao lado de $pythonExe"
        }
    }
}
