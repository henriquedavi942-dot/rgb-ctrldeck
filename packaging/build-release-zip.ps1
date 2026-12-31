$ErrorActionPreference = 'Stop'

$repoRoot = Split-Path -Parent $PSScriptRoot
$cargoToml = Get-Content -LiteralPath (Join-Path $repoRoot 'Cargo.toml') -Raw
if ($cargoToml -match '(?m)^version\s*=\s*"([^"]+)"') {
    $version = $Matches[1]
} else {
    throw 'Nao foi possivel ler version de Cargo.toml.'
}

$releaseDir = Join-Path $repoRoot 'target\release'
$distDir = Join-Path $repoRoot 'dist'
$stageDir = Join-Path $distDir "RGB-CtrlDeck-v$version-win64"
$zipPath = Join-Path $distDir "RGB-CtrlDeck-v$version-win64.zip"
$shaPath = "$zipPath.sha256"

$binaries = @(
    'rgb-ctrldeck-engine.exe',
    'rgb-ctrldeck-ui.exe',
    'rgb-ctrldeck-cli.exe',
    'rgb-ctrldeck-sensor-helper.exe',
    'rgb-ctrldeck-ram-helper.exe'
)

foreach ($bin in $binaries) {
    $src = Join-Path $releaseDir $bin
    if (-not (Test-Path -LiteralPath $src)) {
        throw "Binario release ausente: $src. Execute cargo build --release --workspace primeiro."
    }
}

New-Item -ItemType Directory -Path $distDir -Force | Out-Null
if (Test-Path -LiteralPath $stageDir) {
    Remove-Item -LiteralPath $stageDir -Recurse -Force
}
if (Test-Path -LiteralPath $zipPath) {
    Remove-Item -LiteralPath $zipPath -Force
}
New-Item -ItemType Directory -Path $stageDir -Force | Out-Null

foreach ($bin in $binaries) {
    Copy-Item -LiteralPath (Join-Path $releaseDir $bin) -Destination (Join-Path $stageDir $bin) -Force
}

$extraMap = @{
    'README.md'                         = 'README.md'
    'LICENSE'                           = 'LICENSE'
    'CHANGELOG.md'                      = 'CHANGELOG.md'
    'assets\brand\app.ico'              = 'app.ico'
    'crates\ui\assets\fonts\NOTICE.txt' = 'NOTICE.txt'
    'packaging\install.ps1'             = 'install.ps1'
    'packaging\uninstall.ps1'           = 'uninstall.ps1'
}

foreach ($entry in $extraMap.GetEnumerator()) {
    $src = Join-Path $repoRoot $entry.Key
    if (Test-Path -LiteralPath $src) {
        Copy-Item -LiteralPath $src -Destination (Join-Path $stageDir $entry.Value) -Force
    } else {
        throw "Arquivo obrigatorio ausente no pacote: $($entry.Key)"
    }
}

Get-ChildItem -Path (Join-Path $repoRoot 'crates\ui\assets\fonts') -Filter 'OFL-*.txt' -File | ForEach-Object {
    Copy-Item -LiteralPath $_.FullName -Destination (Join-Path $stageDir $_.Name) -Force
}

Compress-Archive -Path (Join-Path $stageDir '*') -DestinationPath $zipPath -CompressionLevel Optimal -Force
Remove-Item -LiteralPath $stageDir -Recurse -Force

$hash = (Get-FileHash -LiteralPath $zipPath -Algorithm SHA256).Hash.ToLowerInvariant()
$zipName = Split-Path -Leaf $zipPath
"$hash  $zipName" | Set-Content -LiteralPath $shaPath -Encoding ascii

$zipSizeMB = [math]::Round((Get-Item -LiteralPath $zipPath).Length / 1MB, 2)
Write-Host "PACOTE: $zipPath ($zipSizeMB MB)"
Write-Host "SHA256: $hash"
Write-Host "HASH FILE: $shaPath"
