@echo off
setlocal
cd /d "%~dp0"
title TERS - aggiorna
echo TERS: aggiorno server, cliente e tecnico
echo.

set "ZIP="
if exist "%~dp0TERS-prove.zip" set "ZIP=%~dp0TERS-prove.zip"
if not defined ZIP if exist "%USERPROFILE%\Downloads\TERS-prove.zip" set "ZIP=%USERPROFILE%\Downloads\TERS-prove.zip"

set "URL="
if exist "%~dp0aggiorna-url.txt" set /p URL=<"%~dp0aggiorna-url.txt"

if not defined ZIP if defined URL (
  echo Scarico %URL%
  set "ZIP=%TEMP%\TERS-prove.zip"
  powershell -NoProfile -ExecutionPolicy Bypass -Command "try { Invoke-WebRequest -UseBasicParsing -Uri '%URL%' -OutFile '%ZIP%' } catch { exit 1 }"
  if errorlevel 1 (
    echo Download non riuscito.
    set "ZIP="
  )
)

if not defined ZIP (
  echo Non trovo TERS-prove.zip.
  echo Metti il nuovo zip in questa cartella, oppure in Download, e riapri TERS-aggiorna.bat
  echo In alternativa chiedi in chat il link aggiornato.
  pause
  exit /b 1
)

echo Chiudo server, cliente e tecnico se sono aperti...
taskkill /IM ters-server.exe /F >nul 2>&1
taskkill /IM ters-ui-client.exe /F >nul 2>&1
taskkill /IM ters-ui-tech.exe /F >nul 2>&1

set "TMPD=%TEMP%\TERS-prove-nuovo"
if exist "%TMPD%" rmdir /S /Q "%TMPD%"
mkdir "%TMPD%"
powershell -NoProfile -ExecutionPolicy Bypass -Command "Expand-Archive -LiteralPath '%ZIP%' -DestinationPath '%TMPD%' -Force"
if errorlevel 1 (
  echo Estrazione non riuscita.
  pause
  exit /b 1
)

set "SRC=%TMPD%"
if exist "%TMPD%\TERS-prove\ters-server.exe" set "SRC=%TMPD%\TERS-prove"
if not exist "%SRC%\ters-server.exe" (
  echo Nello zip manca ters-server.exe.
  pause
  exit /b 1
)

echo Aggiorno i programmi e i file di avvio...
copy /Y "%SRC%\ters-server.exe" "%~dp0" >nul
copy /Y "%SRC%\ters-ui-client.exe" "%~dp0" >nul
copy /Y "%SRC%\ters-ui-tech.exe" "%~dp0" >nul
copy /Y "%SRC%\ters-ca-tool.exe" "%~dp0" >nul
copy /Y "%SRC%\TERS-server.bat" "%~dp0" >nul
copy /Y "%SRC%\TERS-cliente.bat" "%~dp0" >nul
copy /Y "%SRC%\TERS-tecnico.bat" "%~dp0" >nul
copy /Y "%SRC%\TERS-aggiorna.bat" "%~dp0" >nul
copy /Y "%SRC%\_ters-comune.bat" "%~dp0" >nul
if exist "%SRC%\ters-cliente.cfg" copy /Y "%SRC%\ters-cliente.cfg" "%~dp0" >nul
if exist "%SRC%\ters-tecnico.cfg" copy /Y "%SRC%\ters-tecnico.cfg" "%~dp0" >nul
if exist "%SRC%\LEGGIMI.txt" copy /Y "%SRC%\LEGGIMI.txt" "%~dp0" >nul
if exist "%SRC%\LEGGIMI-prove.txt" copy /Y "%SRC%\LEGGIMI-prove.txt" "%~dp0LEGGIMI.txt" >nul
if exist "%SRC%\aggiorna-url.txt" copy /Y "%SRC%\aggiorna-url.txt" "%~dp0" >nul

powershell -NoProfile -ExecutionPolicy Bypass -Command "Get-ChildItem -LiteralPath '%~dp0' -File | Unblock-File" >nul 2>&1

echo.
echo Aggiornamento fatto. CA, chiavi e dati di prova restano come prima.
echo Ora puoi riaprire TERS-server.bat, TERS-cliente.bat e TERS-tecnico.bat
pause
