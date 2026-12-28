@echo off
setlocal
cd /d "%~dp0"
title TERS Industry - cliente
echo TERS Industry cliente
echo Non aprire ters-industry-client.exe da solo: usa questo file.
echo.

if not exist "%~dp0ters-industry-client.exe" (
  echo Manca ters-industry-client.exe. Estrai TUTTO lo zip.
  pause
  exit /b 1
)

call "%~dp0_ters-industry-comune.bat"
if errorlevel 1 (
  echo Preparazione non riuscita.
  pause
  exit /b 1
)

tasklist /FI "IMAGENAME eq ters-industry-server.exe" | find /I "ters-industry-server.exe" >nul
if errorlevel 1 (
  echo Accendo il server...
  start "TERS Industry - server" "%~dp0TERS-Industry-server.bat"
)

echo Attendo il certificato del server...
set /a n=0
:attendi_server
if exist "%~dp0server.der" goto :server_ok
set /a n+=1
if %n% GEQ 30 (
  echo Il server non e' partito. Apri TERS-Industry-server.bat e leggi l'errore.
  pause
  exit /b 1
)
timeout /t 1 /nobreak >nul
goto :attendi_server

:server_ok
if not exist "%~dp0ters-industry-cliente.cfg" (
  echo Manca ters-industry-cliente.cfg dopo la preparazione.
  pause
  exit /b 1
)

echo Apro la finestra del cliente.
start "TERS Industry - cliente" /D "%~dp0" "%~dp0ters-industry-client.exe" finestra --config "%~dp0ters-industry-cliente.cfg"
exit /b 0
