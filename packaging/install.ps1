param(
    [switch]$AutoStart
)

$ErrorActionPreference = 'Stop'

$sourceDir = $PSScriptRoot
$installDir = Join-Path $env:LOCALAPPDATA 'RGB CtrlDeck'
$programsDir = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
$runKeyPath = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'

$binaries = @(
    'rgb-ctrldeck-engine.exe',
    'rgb-ctrldeck-ui.exe',
    'rgb-ctrldeck-cli.exe',
    'rgb-ctrldeck-sensor-helper.exe',
    'rgb-ctrldeck-ram-helper.exe'
)

foreach ($bin in $binaries) {
    $src = Join-Path $sourceDir $bin
    if (-not (Test-Path -LiteralPath $src)) {
        throw "Executavel ausente no pacote: $bin"
    }
}

Write-Host "Encerrando instancia aberta antes de atualizar..."
Stop-Process -Name 'rgb-ctrldeck-ui', 'rgb-ctrldeck-engine' -Force -ErrorAction SilentlyContinue
Start-Sleep -Seconds 1

Write-Host "Instalando RGB CtrlDeck em: $installDir"
New-Item -ItemType Directory -Path $installDir -Force | Out-Null

foreach ($bin in $binaries) {
    Copy-Item -LiteralPath (Join-Path $sourceDir $bin) -Destination (Join-Path $installDir $bin) -Force
}

foreach ($extra in @('README.md', 'LICENSE', 'CHANGELOG.md', 'app.ico', 'NOTICE.txt')) {
    $src = Join-Path $sourceDir $extra
    if (Test-Path -LiteralPath $src) {
        Copy-Item -LiteralPath $src -Destination (Join-Path $installDir $extra) -Force
    }
}

Get-ChildItem -Path $sourceDir -Filter 'OFL-*.txt' -File -ErrorAction SilentlyContinue | ForEach-Object {
    Copy-Item -LiteralPath $_.FullName -Destination (Join-Path $installDir $_.Name) -Force
}

$iconPath = Join-Path $installDir 'app.ico'
$wsh = New-Object -ComObject WScript.Shell

$engineShortcut = $wsh.CreateShortcut((Join-Path $programsDir 'RGB CtrlDeck.lnk'))
$engineShortcut.TargetPath = Join-Path $installDir 'rgb-ctrldeck-engine.exe'
$engineShortcut.WorkingDirectory = $installDir
$engineShortcut.Description = 'RGB CtrlDeck (motor em segundo plano na bandeja)'
if (Test-Path -LiteralPath $iconPath) {
    $engineShortcut.IconLocation = "$iconPath,0"
}
$engineShortcut.Save()

$uiShortcut = $wsh.CreateShortcut((Join-Path $programsDir 'RGB CtrlDeck (Interface).lnk'))
$uiShortcut.TargetPath = Join-Path $installDir 'rgb-ctrldeck-ui.exe'
$uiShortcut.WorkingDirectory = $installDir
$uiShortcut.Description = 'RGB CtrlDeck (interface grafica)'
if (Test-Path -LiteralPath $iconPath) {
    $uiShortcut.IconLocation = "$iconPath,0"
}
$uiShortcut.Save()

if ($AutoStart) {
    $cmd = "`"$(Join-Path $installDir 'rgb-ctrldeck-engine.exe')`""
    Set-ItemProperty -Path $runKeyPath -Name 'RGBCtrlDeck' -Value $cmd
    Remove-ItemProperty -Path $runKeyPath -Name 'RGB95' -ErrorAction SilentlyContinue
    Write-Host "Inicializacao automatica habilitada em HKCU Run (RGBCtrlDeck)."
} else {
    Write-Host "Inicializacao automatica NAO alterada (use -AutoStart se desejar)."
}

Write-Host "Instalacao concluida. Atalhos criados no Menu Iniciar."
Write-Host "Dica: feche SignalRGB, DRGBmod e Jungle Leopard Display antes de iniciar (nao desinstale — mantenha como plano B)."
