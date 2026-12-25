param(
    [string]$TargetDir = (Join-Path $PSScriptRoot 'target')
)

$ErrorActionPreference = 'Stop'
$projectDir = $PSScriptRoot

Push-Location $projectDir
try {
    $cargo = Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'
    if (-not (Test-Path -LiteralPath $cargo)) {
        $cargo = 'cargo'
    }
    & $cargo build --release --locked --workspace --target-dir $TargetDir
    if ($LASTEXITCODE -ne 0) {
        throw "Сборка завершилась с ошибкой (код $LASTEXITCODE)."
    }

    $installDir = Join-Path $projectDir 'dist'
    New-Item -ItemType Directory -Path $installDir -Force | Out-Null
    $sourceExe = Join-Path $TargetDir 'release\upin.exe'
    $installedExe = Join-Path $installDir 'upin.exe'
    $sourceDll = Join-Path $TargetDir 'release\upin_hook.dll'
    $installedDll = Join-Path $installDir 'upin_hook.dll'

    $running = Get-Process -Name upin -ErrorAction SilentlyContinue
    if ($running) {
        Write-Host 'Останавливаю запущенный UPin...'
        $running | Stop-Process -Force
        Start-Sleep -Milliseconds 500
    }

    try {
        Copy-Item -LiteralPath $sourceExe -Destination $installedExe -Force
    } catch {
        throw "Не удалось обновить upin.exe: $($_.Exception.Message). Закройте UPin и повторите."
    }
    try {
        Copy-Item -LiteralPath $sourceDll -Destination $installedDll -Force
    } catch {
        try {
            $staleDir = Join-Path $TargetDir 'stale'
            New-Item -ItemType Directory -Path $staleDir -Force | Out-Null
            $staleDll = Join-Path $staleDir ("upin_hook.old.{0}.dll" -f [guid]::NewGuid().ToString('N'))
            if (Test-Path -LiteralPath $installedDll) {
                Move-Item -LiteralPath $installedDll -Destination $staleDll -ErrorAction Stop
            }
            Copy-Item -LiteralPath $sourceDll -Destination $installedDll -Force -ErrorAction Stop
        } catch {
            throw "Не удалось установить upin_hook.dll: $($_.Exception.Message)."
        }
    }

    $uninstaller = Join-Path $projectDir 'uninstall.cmd'
    if (-not (Test-Path -LiteralPath $uninstaller)) {
        throw "Не найден $uninstaller."
    }
    Copy-Item -LiteralPath $uninstaller -Destination (Join-Path $installDir 'uninstall.cmd') -Force

    $desktopDir = [Environment]::GetFolderPath('Desktop')
    $shortcutPath = Join-Path $desktopDir 'UPin.lnk'
    $shell = New-Object -ComObject WScript.Shell
    $shortcut = $shell.CreateShortcut($shortcutPath)
    $shortcut.TargetPath = $installedExe
    $shortcut.WorkingDirectory = $installDir
    $shortcut.IconLocation = "$installedExe,0"
    $shortcut.Description = 'UPin — закрепить окно поверх других (Ctrl+Alt+P)'
    $shortcut.Save()

    Write-Host "Установлено: $installedExe"
    Write-Host "Хук меню заголовка: $installedDll"
    Write-Host "Ярлык на рабочем столе: $shortcutPath"
    Write-Host 'Запускайте ярлык UPin на рабочем столе или exe из папки dist.'
} finally {
    Pop-Location
}
