@echo off
setlocal
cd /d "%~dp0"
title TERS Industry - aggiorna
echo TERS Industry: aggiorno server, cliente e tecnico
echo.

set "ZIP="
if exist "%~dp0TERS-Industry-prove.zip" set "ZIP=%~dp0TERS-Industry-prove.zip"
if not defined ZIP if exist "%USERPROFILE%\Downloads\TERS-Industry-prove.zip" set "ZIP=%USERPROFILE%\Downloads\TERS-Industry-prove.zip"

set "URL="
if exist "%~dp0aggiorna-url.txt" set /p URL=<"%~dp0aggiorna-url.txt"

if not defined ZIP if defined URL (
  echo Scarico %URL%
  set "ZIP=%TEMP%\TERS-Industry-prove.zip"
  powershell -NoProfile -ExecutionPolicy Bypass -Command "try { Invoke-WebRequest -UseBasicParsing -Uri '%URL%' -OutFile '%ZIP%' } catch { exit 1 }"
  if errorlevel 1 (
    echo Download non riuscito.
    set "ZIP="
  )
)

if not defined ZIP (
  echo Non trovo TERS-Industry-prove.zip.
  echo Metti il nuovo zip in questa cartella, oppure in Download, e riapri TERS-Industry-aggiorna.bat
  echo In alternativa chiedi in chat il link aggiornato.
  pause
  exit /b 1
)

echo Chiudo server, cliente e tecnico se sono aperti...
taskkill /IM ters-industry-server.exe /F >nul 2>&1
taskkill /IM ters-industry-client.exe /F >nul 2>&1
taskkill /IM ters-industry-technician.exe /F >nul 2>&1

set "TMPD=%TEMP%\TERS-Industry-prove-nuovo"
if exist "%TMPD%" rmdir /S /Q "%TMPD%"
mkdir "%TMPD%"
powershell -NoProfile -ExecutionPolicy Bypass -Command "Expand-Archive -LiteralPath '%ZIP%' -DestinationPath '%TMPD%' -Force"
if errorlevel 1 (
  echo Estrazione non riuscita.
  pause
  exit /b 1
)

set "SRC=%TMPD%"
if exist "%TMPD%\TERS-Industry-prove\ters-industry-server.exe" set "SRC=%TMPD%\TERS-Industry-prove"
if not exist "%SRC%\ters-industry-server.exe" (
  echo Nello zip manca ters-industry-server.exe.
  pause
  exit /b 1
)

echo Aggiorno i programmi e i file di avvio...
copy /Y "%SRC%\ters-industry-server.exe" "%~dp0" >nul
copy /Y "%SRC%\ters-industry-client.exe" "%~dp0" >nul
copy /Y "%SRC%\ters-industry-technician.exe" "%~dp0" >nul
copy /Y "%SRC%\ters-industry-ca-tool.exe" "%~dp0" >nul
copy /Y "%SRC%\TERS-Industry-server.bat" "%~dp0" >nul
copy /Y "%SRC%\TERS-Industry-cliente.bat" "%~dp0" >nul
copy /Y "%SRC%\TERS-Industry-tecnico.bat" "%~dp0" >nul
copy /Y "%SRC%\TERS-Industry-aggiorna.bat" "%~dp0" >nul
copy /Y "%SRC%\_ters-industry-comune.bat" "%~dp0" >nul
copy /Y "%SRC%\pin-prova.ps1" "%~dp0" >nul
if not exist "%~dp0pin-prova.ps1" (
  echo Manca pin-prova.ps1 nello zip nuovo.
  pause
  exit /b 1
)
if exist "%SRC%\ters-industry-cliente.cfg" copy /Y "%SRC%\ters-industry-cliente.cfg" "%~dp0" >nul
if exist "%SRC%\ters-industry-tecnico.cfg" copy /Y "%SRC%\ters-industry-tecnico.cfg" "%~dp0" >nul
if exist "%SRC%\LEGGIMI.txt" copy /Y "%SRC%\LEGGIMI.txt" "%~dp0" >nul
if exist "%SRC%\LEGGIMI-prove.txt" copy /Y "%SRC%\LEGGIMI-prove.txt" "%~dp0LEGGIMI.txt" >nul
if exist "%SRC%\aggiorna-url.txt" copy /Y "%SRC%\aggiorna-url.txt" "%~dp0" >nul

powershell -NoProfile -ExecutionPolicy Bypass -Command "Get-ChildItem -LiteralPath '%~dp0' -File | Unblock-File" >nul 2>&1

echo.
echo Aggiornamento fatto. CA, chiavi e dati di prova restano come prima.
echo Ora puoi riaprire TERS-Industry-server.bat, TERS-Industry-cliente.bat e TERS-Industry-tecnico.bat
pause
