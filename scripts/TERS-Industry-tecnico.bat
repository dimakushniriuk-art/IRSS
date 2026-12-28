@echo off
setlocal
cd /d "%~dp0"
title TERS Industry - tecnico
echo TERS Industry tecnico
echo Non aprire ters-industry-technician.exe da solo: usa questo file.
echo.

if not exist "%~dp0ters-industry-technician.exe" (
  echo Manca ters-industry-technician.exe. Estrai TUTTO lo zip.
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
if not exist "%~dp0ters-industry-tecnico.cfg" (
  echo Manca ters-industry-tecnico.cfg dopo la preparazione.
  pause
  exit /b 1
)

echo Apro la finestra del tecnico.
start "TERS Industry - tecnico" /D "%~dp0" "%~dp0ters-industry-technician.exe" finestra --config "%~dp0ters-industry-tecnico.cfg"
exit /b 0
