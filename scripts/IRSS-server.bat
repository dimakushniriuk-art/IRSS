@echo off
setlocal
cd /d "%~dp0"
title IRSS - server
echo IRSS server (centralino di prova)
echo Si apre la finestra IRSS - Server.
echo Lasciala aperta: se la chiudi, il server si spegne.
echo.

if not exist "%~dp0irss-server.exe" (
  echo Manca irss-server.exe. Estrai TUTTO lo zip, non avviare i file da dentro lo zip.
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
if not errorlevel 1 (
  echo Il server e' gia' acceso. Lascia aperta la finestra IRSS - Server.
  echo Poi apri IRSS-cliente.bat e IRSS-tecnico.bat
  pause
  exit /b 0
)

echo Avvio del server su 127.0.0.1:4433
echo Quando la finestra dice "Centralino acceso", il server e' acceso.
echo Poi apri IRSS-cliente.bat e IRSS-tecnico.bat
echo PIN cliente: 123456    PIN tecnico: 222222
echo.

start "IRSS - Server" /D "%~dp0" "%~dp0irss-server.exe"
exit /b 0
