@echo off
setlocal
cd /d "%~dp0"
title IRSS - aggiorna
echo IRSS: aggiorno server, cliente e tecnico
echo.

set "ZIP="
if exist "%~dp0IRSS-prove.zip" set "ZIP=%~dp0IRSS-prove.zip"
if not defined ZIP if exist "%USERPROFILE%\Downloads\IRSS-prove.zip" set "ZIP=%USERPROFILE%\Downloads\IRSS-prove.zip"

set "URL="
if exist "%~dp0aggiorna-url.txt" set /p URL=<"%~dp0aggiorna-url.txt"

if not defined ZIP if defined URL (
  echo Scarico %URL%
  set "ZIP=%TEMP%\IRSS-prove.zip"
  powershell -NoProfile -ExecutionPolicy Bypass -Command "try { Invoke-WebRequest -UseBasicParsing -Uri '%URL%' -OutFile '%ZIP%' } catch { exit 1 }"
  if errorlevel 1 (
    echo Download non riuscito.
    set "ZIP="
  )
)

if not defined ZIP (
  echo Non trovo IRSS-prove.zip.
  echo Metti il nuovo zip in questa cartella, oppure in Download, e riapri IRSS-aggiorna.bat
  echo In alternativa chiedi in chat il link aggiornato.
  pause
  exit /b 1
)

echo Chiudo server, cliente e tecnico se sono aperti...
taskkill /IM irss-server.exe /F >nul 2>&1
taskkill /IM irss-ui-client.exe /F >nul 2>&1
taskkill /IM irss-ui-tech.exe /F >nul 2>&1

set "TMPD=%TEMP%\IRSS-prove-nuovo"
if exist "%TMPD%" rmdir /S /Q "%TMPD%"
mkdir "%TMPD%"
powershell -NoProfile -ExecutionPolicy Bypass -Command "Expand-Archive -LiteralPath '%ZIP%' -DestinationPath '%TMPD%' -Force"
if errorlevel 1 (
  echo Estrazione non riuscita.
  pause
  exit /b 1
)

set "SRC=%TMPD%"
if exist "%TMPD%\IRSS-prove\irss-server.exe" set "SRC=%TMPD%\IRSS-prove"
if not exist "%SRC%\irss-server.exe" (
  echo Nello zip manca irss-server.exe.
  pause
  exit /b 1
)

echo Aggiorno i programmi e i file di avvio...
copy /Y "%SRC%\irss-server.exe" "%~dp0" >nul
copy /Y "%SRC%\irss-ui-client.exe" "%~dp0" >nul
copy /Y "%SRC%\irss-ui-tech.exe" "%~dp0" >nul
copy /Y "%SRC%\irss-ca-tool.exe" "%~dp0" >nul
copy /Y "%SRC%\IRSS-server.bat" "%~dp0" >nul
copy /Y "%SRC%\IRSS-cliente.bat" "%~dp0" >nul
copy /Y "%SRC%\IRSS-tecnico.bat" "%~dp0" >nul
copy /Y "%SRC%\IRSS-aggiorna.bat" "%~dp0" >nul
copy /Y "%SRC%\_irss-comune.bat" "%~dp0" >nul
copy /Y "%SRC%\pin-prova.ps1" "%~dp0" >nul
if not exist "%~dp0pin-prova.ps1" (
  echo Manca pin-prova.ps1 nello zip nuovo.
  pause
  exit /b 1
)
if exist "%SRC%\irss-cliente.cfg" copy /Y "%SRC%\irss-cliente.cfg" "%~dp0" >nul
if exist "%SRC%\irss-tecnico.cfg" copy /Y "%SRC%\irss-tecnico.cfg" "%~dp0" >nul
if exist "%SRC%\LEGGIMI.txt" copy /Y "%SRC%\LEGGIMI.txt" "%~dp0" >nul
if exist "%SRC%\LEGGIMI-prove.txt" copy /Y "%SRC%\LEGGIMI-prove.txt" "%~dp0LEGGIMI.txt" >nul
if exist "%SRC%\aggiorna-url.txt" copy /Y "%SRC%\aggiorna-url.txt" "%~dp0" >nul

powershell -NoProfile -ExecutionPolicy Bypass -Command "Get-ChildItem -LiteralPath '%~dp0' -File | Unblock-File" >nul 2>&1

echo.
echo Aggiornamento fatto. CA, chiavi e dati di prova restano come prima.
echo Ora puoi riaprire IRSS-server.bat, IRSS-cliente.bat e IRSS-tecnico.bat
pause
