# Compila o xmllint.exe do libxml2 que vai no instalador do Windows (spec 0017, ADR 0014).
#
# Baixa o código-fonte oficial do GNOME, confere o SHA-256 fixado abaixo e compila com CMake e
# MSVC: estático, CRT estático, sem iconv, zlib, lzma, ICU nem rede (a NF-e é UTF-8, e o app
# chama o xmllint com --nonet). Saída, ignorada pelo git:
#   crates/app/binaries/xmllint-x86_64-pc-windows-msvc.exe  (externalBin do Tauri)
#   crates/app/binaries/libxml2-Copyright.txt               (aviso da licença MIT)
# Já compilado na mesma versão, não faz nada. Chamado por `just xmllint-instalador`.
#
# Para atualizar: troque $versao e $sha256 (o .sha256sum publicado ao lado do .tar.xz) e a versão
# do libxml2 no devbox.json, que o CI usa nos testes de XSD.

$ErrorActionPreference = 'Stop'
$ProgressPreference = 'SilentlyContinue'

$versao = '2.15.4'
$sha256 = '98087fd181d9070724f3fbc65c7377db03038eb92bd882374daff44940138821'

$app = Split-Path -Parent $PSScriptRoot
$destino = Join-Path $app 'binaries'
$exe = Join-Path $destino 'xmllint-x86_64-pc-windows-msvc.exe'
$licenca = Join-Path $destino 'libxml2-Copyright.txt'
$marca = Join-Path $destino 'libxml2-versao.txt'

if ((Test-Path $exe) -and (Test-Path $licenca) -and (Test-Path $marca) -and ((Get-Content $marca -Raw).Trim() -eq $versao)) {
    Write-Host "xmllint $versao já compilado em $exe"
    exit 0
}

$serie = ($versao.Split('.')[0..1]) -join '.'
$url = "https://download.gnome.org/sources/libxml2/$serie/libxml2-$versao.tar.xz"
$trabalho = Join-Path $destino 'libxml2'
if (Test-Path $trabalho) { Remove-Item -Recurse -Force $trabalho }
New-Item -ItemType Directory -Force $trabalho | Out-Null
$arquivo = Join-Path $trabalho "libxml2-$versao.tar.xz"

Write-Host "Baixando $url"
Invoke-WebRequest -Uri $url -OutFile $arquivo -UseBasicParsing
# SHA-256 pelo .NET: no runner windows-2025 do GitHub, o Windows PowerShell chamado pelo `just` não
# achou o Get-FileHash (ele é uma função do módulo Microsoft.PowerShell.Utility, e não um cmdlet do .dll).
$fluxo = [System.IO.File]::OpenRead($arquivo)
try {
    $bytes = [System.Security.Cryptography.SHA256]::Create().ComputeHash($fluxo)
} finally {
    $fluxo.Dispose()
}
$obtido = -join ($bytes | ForEach-Object { $_.ToString('x2') })
if ($obtido -ne $sha256) {
    throw "SHA-256 do libxml2 $versao não confere: esperado $sha256, obtido $obtido"
}

# O tar do CMake abre .tar.xz; o tar.exe do Windows nem sempre.
Push-Location $trabalho
try {
    cmake -E tar xf $arquivo
    if ($LASTEXITCODE -ne 0) { throw 'falha ao extrair o libxml2' }
} finally {
    Pop-Location
}
$fonte = Join-Path $trabalho "libxml2-$versao"
$build = Join-Path $trabalho 'build'

# Gerador do Visual Studio mais novo instalado: o padrão do CMake pode ser o Ninja (o do Strawberry
# Perl é), que exigiria o ambiente do vcvars.
$vswhere = Join-Path ${env:ProgramFiles(x86)} 'Microsoft Visual Studio\Installer\vswhere.exe'
if (-not (Test-Path $vswhere)) { throw 'Visual Studio (MSVC) não encontrado' }
$vsVersao = & $vswhere -latest -products * -requires Microsoft.VisualStudio.Component.VC.Tools.x86.x64 -property installationVersion
if (-not $vsVersao) { throw 'Visual Studio com as ferramentas de C++ (MSVC) não encontrado' }
# O nome do gerador ("Visual Studio 17 2022", "Visual Studio 18 2026") vem da lista do próprio
# CMake: o catalog_productLineVersion do vswhere dá "18", e não o ano, no Visual Studio 2026.
$vsMaior = $vsVersao.Split('.')[0]
$gerador = cmake --help |
    ForEach-Object { if ($_ -match "^\*?\s*(Visual Studio $vsMaior \d{4})\b") { $Matches[1] } } |
    Select-Object -First 1
if (-not $gerador) { throw "o CMake não tem gerador para o Visual Studio $vsMaior (atualize o CMake)" }
Write-Host "Gerador do CMake: $gerador"

$opcoes = @(
    '-S', $fonte, '-B', $build, '-G', $gerador, '-A', 'x64',
    '-DBUILD_SHARED_LIBS=OFF',
    '-DCMAKE_POLICY_DEFAULT_CMP0091=NEW',
    '-DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded',
    '-DLIBXML2_WITH_PROGRAMS=ON',
    '-DLIBXML2_WITH_ICONV=OFF',
    '-DLIBXML2_WITH_ICU=OFF',
    '-DLIBXML2_WITH_ZLIB=OFF',
    '-DLIBXML2_WITH_LZMA=OFF',
    '-DLIBXML2_WITH_HTTP=OFF',
    '-DLIBXML2_WITH_PYTHON=OFF',
    '-DLIBXML2_WITH_READLINE=OFF',
    '-DLIBXML2_WITH_HISTORY=OFF',
    '-DLIBXML2_WITH_TESTS=OFF'
)
cmake @opcoes
if ($LASTEXITCODE -ne 0) { throw 'falha ao configurar o libxml2 (precisa do CMake e do MSVC)' }
cmake --build $build --config Release --target xmllint
if ($LASTEXITCODE -ne 0) { throw 'falha ao compilar o xmllint' }

Copy-Item (Join-Path $build 'Release\xmllint.exe') $exe -Force
Copy-Item (Join-Path $fonte 'Copyright') $licenca -Force
& $exe --version
if ($LASTEXITCODE -ne 0) { throw 'o xmllint compilado não executa' }
Set-Content -Path $marca -Value $versao -Encoding ascii
Remove-Item -Recurse -Force $trabalho
Write-Host "xmllint $versao compilado em $exe"
