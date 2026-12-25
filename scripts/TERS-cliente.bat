@echo off
setlocal
cd /d "%~dp0"
title TERS - cliente
echo TERS cliente
echo Non aprire ters-ui-client.exe da solo: usa questo file.
echo.

if not exist "%~dp0ters-ui-client.exe" (
  echo Manca ters-ui-client.exe. Estrai TUTTO lo zip.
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
if not exist "%~dp0ters-cliente.cfg" (
  echo Manca ters-cliente.cfg dopo la preparazione.
  pause
  exit /b 1
)

echo Apro la finestra del cliente.
echo PIN: 123456
start "TERS - cliente" /D "%~dp0" "%~dp0ters-ui-client.exe" finestra --config "%~dp0ters-cliente.cfg"
exit /b 0
