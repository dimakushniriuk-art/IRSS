@echo off
setlocal
cd /d "%~dp0"
title TERS - server
echo TERS server (centralino di prova)
echo Si apre la finestra TERS - Server.
echo Lasciala aperta: se la chiudi, il server si spegne.
echo.

if not exist "%~dp0ters-server.exe" (
  echo Manca ters-server.exe. Estrai TUTTO lo zip, non avviare i file da dentro lo zip.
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
if not errorlevel 1 (
  echo Il server e' gia' acceso. Lascia aperta la finestra TERS - Server.
  echo Poi apri TERS-cliente.bat e TERS-tecnico.bat
  pause
  exit /b 0
)

echo Avvio del server su 127.0.0.1:4433
echo Quando la finestra dice "Centralino acceso", il server e' acceso.
echo Poi apri TERS-cliente.bat e TERS-tecnico.bat
echo PIN cliente: 123456    PIN tecnico: 222222
echo.

start "TERS - Server" /D "%~dp0" "%~dp0ters-server.exe"
exit /b 0
