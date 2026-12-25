@echo off
setlocal
cd /d "%~dp0"
title TERS - tecnico
echo TERS tecnico
echo Non aprire ters-ui-tech.exe da solo: usa questo file.
echo.

if not exist "%~dp0ters-ui-tech.exe" (
  echo Manca ters-ui-tech.exe. Estrai TUTTO lo zip.
  pause
  exit /b 1
)

call "%~dp0_ters-comune.bat"
if errorlevel 1 (
  echo Preparazione non riuscita.
  pause
  exit /b 1
)

tasklist /FI "IMAGENAME eq ters-server.exe" | find /I "ters-server.exe" >nul
if errorlevel 1 (
  echo Accendo il server...
  start "TERS - server" "%~dp0TERS-server.bat"
)

echo Attendo il certificato del server...
set /a n=0
:attendi_server
if exist "%~dp0server.der" goto :server_ok
set /a n+=1
if %n% GEQ 30 (
  echo Il server non e' partito. Apri TERS-server.bat e leggi l'errore.
  pause
  exit /b 1
)
timeout /t 1 /nobreak >nul
goto :attendi_server

:server_ok
if not exist "%~dp0ters-tecnico.cfg" (
  echo Manca ters-tecnico.cfg dopo la preparazione.
  pause
  exit /b 1
)

echo Apro la finestra del tecnico.
echo PIN: 222222
start "TERS - tecnico" /D "%~dp0" "%~dp0ters-ui-tech.exe" finestra --config "%~dp0ters-tecnico.cfg"
exit /b 0
