@echo off
setlocal
cd /d "%~dp0"
title IRSS - tecnico
echo IRSS tecnico
echo Non aprire irss-ui-tech.exe da solo: usa questo file.
echo.

if not exist "%~dp0irss-ui-tech.exe" (
  echo Manca irss-ui-tech.exe. Estrai TUTTO lo zip.
  pause
  exit /b 1
)

call "%~dp0_irss-comune.bat"
if errorlevel 1 (
  echo Preparazione non riuscita.
  pause
  exit /b 1
)

tasklist /FI "IMAGENAME eq irss-server.exe" | find /I "irss-server.exe" >nul
if errorlevel 1 (
  echo Accendo il server in una finestra nera...
  start "IRSS - server" "%~dp0IRSS-server.bat"
)

echo Attendo il certificato del server...
set /a n=0
:attendi_server
if exist "%~dp0server.der" goto :server_ok
set /a n+=1
if %n% GEQ 30 (
  echo Il server non e' partito. Apri IRSS-server.bat e leggi l'errore.
  pause
  exit /b 1
)
timeout /t 1 /nobreak >nul
goto :attendi_server

:server_ok
if not exist "%~dp0irss-tecnico.cfg" (
  echo Manca irss-tecnico.cfg dopo la preparazione.
  pause
  exit /b 1
)

echo Apro la finestra del tecnico.
echo PIN: 222222
start "IRSS - tecnico" /D "%~dp0" "%~dp0irss-ui-tech.exe" finestra --config "%~dp0irss-tecnico.cfg"
exit /b 0
