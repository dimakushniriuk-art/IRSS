@echo off
setlocal
cd /d "%~dp0"
title IRSS - tecnico
echo IRSS tecnico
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
  echo Accendo il server...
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
> "%~dp0irss-tecnico.cfg" (
  echo server = 127.0.0.1:4433
  echo cert-server = server.der
  echo radice = ca\radice.anchor
  echo revoche = ca\revoche.crl
  echo chiave = chiave-tecnico
)

echo Apro la finestra del tecnico.
echo PIN: 222222
start "IRSS - tecnico" /D "%~dp0" "%~dp0irss-ui-tech.exe" finestra --config "%~dp0irss-tecnico.cfg"
exit /b 0
