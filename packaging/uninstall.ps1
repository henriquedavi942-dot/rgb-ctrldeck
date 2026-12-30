param(
    [switch]$PurgeConfig
)

$ErrorActionPreference = 'Stop'

$installDir = Join-Path $env:LOCALAPPDATA 'RGB CtrlDeck'
$configDir = Join-Path $env:LOCALAPPDATA 'RGB95'
$programsDir = Join-Path $env:APPDATA 'Microsoft\Windows\Start Menu\Programs'
$runKeyPath = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Run'

Write-Host "Encerrando RGB CtrlDeck (ui/engine/helpers)..."
Stop-Process -Name 'rgb95-ui', 'rgb95-engine' -Force -ErrorAction SilentlyContinue
foreach ($helper in @('rgb95-sensor-helper', 'rgb95-ram-helper')) {
    if (Get-Process -Name $helper -ErrorAction SilentlyContinue) {
        try {
            Stop-Process -Name $helper -Force -ErrorAction Stop
        } catch {
            Write-Warning "Nao foi possivel encerrar $helper (pode estar elevado). Feche manualmente ou execute como administrador."
        }
    }
}
Start-Sleep -Seconds 1

foreach ($task in @('RGB95-SensorHelper', 'RGB95-RamHelper')) {
    schtasks /Delete /TN $task /F 2>$null | Out-Null
    if ($LASTEXITCODE -ne 0) {
        $check = schtasks /Query /TN $task 2>$null
        if ($LASTEXITCODE -eq 0 -and $check) {
            Write-Warning "Tarefa agendada $task ainda existe (exige administrador para remover)."
        }
    }
}

foreach ($lnk in @('RGB CtrlDeck.lnk', 'RGB CtrlDeck (Interface).lnk')) {
    $p = Join-Path $programsDir $lnk
    if (Test-Path -LiteralPath $p) {
        Remove-Item -LiteralPath $p -Force
    }
}

foreach ($valName in @('RGBCtrlDeck', 'RGB95')) {
    $runProp = Get-ItemProperty -Path $runKeyPath -Name $valName -ErrorAction SilentlyContinue
    if ($runProp) {
        Remove-ItemProperty -Path $runKeyPath -Name $valName -ErrorAction SilentlyContinue
        Write-Host "Entrada $valName removida de HKCU Run."
    }
}

if (Test-Path -LiteralPath $installDir) {
    Remove-Item -LiteralPath $installDir -Recurse -Force
    Write-Host "Pasta removida: $installDir"
}

if ($PurgeConfig) {
    if (Test-Path -LiteralPath $configDir) {
        Remove-Item -LiteralPath $configDir -Recurse -Force
        Write-Host "Configuracoes removidas: $configDir"
    }
} else {
    Write-Host "Configuracoes preservadas em: $configDir (use -PurgeConfig para remover)."
}

Write-Host "Desinstalacao concluida."
