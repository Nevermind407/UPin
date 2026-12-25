@echo off
chcp 65001 >nul
setlocal EnableExtensions DisableDelayedExpansion
title Удаление UPin

set "ROOT=%~dp0"
if "%ROOT:~-1%"=="\" set "ROOT=%ROOT:~0,-1%"

if not exist "%ROOT%\upin.exe" goto missing
if not exist "%ROOT%\upin_hook.dll" goto missing

echo.
echo UPin будет удалён.
echo.
echo Папка:
echo   %ROOT%
echo.
echo Вместе с программой будут удалены настройки в %APPDATA%\UPin,
echo запись автозапуска и ярлык UPin на рабочем столе.
echo Внимание: исходники и все остальные файлы этой папки тоже будут удалены.
echo.
choice /c YN /n /m "Удалить UPin? [Y - да, N - нет] "
if errorlevel 2 exit /b 0

taskkill /IM upin.exe >nul 2>&1
ping -n 2 127.0.0.1 >nul
taskkill /IM upin.exe /F >nul 2>&1

reg delete "HKCU\Software\Microsoft\Windows\CurrentVersion\Run" /v "UPin" /f >nul 2>&1
if exist "%APPDATA%\UPin" rmdir /s /q "%APPDATA%\UPin" >nul 2>&1
del /f /q "%USERPROFILE%\Desktop\UPin.lnk" >nul 2>&1
del /f /q "%ROOT%\UPin.lnk" >nul 2>&1

echo.
echo Удаляю папку...
set "UPIN_UNINSTALL_ROOT=%ROOT%"
cd /d "%TEMP%"
start "" /min powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -Command "$root=$env:UPIN_UNINSTALL_ROOT; Start-Sleep -Milliseconds 800; for($i=0;$i -lt 60;$i++){ try { Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction Stop; break } catch { Start-Sleep -Milliseconds 250 } }"
exit /b 0

:missing
echo.
echo uninstall.cmd должен находиться в папке UPin рядом с upin.exe и upin_hook.dll.
echo Удаление отменено.
pause
exit /b 1
