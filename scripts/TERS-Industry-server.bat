@echo off
setlocal
cd /d "%~dp0"
title TERS Industry - server
echo TERS Industry server (centralino di prova)
echo Si apre la finestra TERS Industry - Server.
echo Lasciala aperta: se la chiudi, il server si spegne.
echo.

if not exist "%~dp0ters-industry-server.exe" (
  echo Manca ters-industry-server.exe. Estrai TUTTO lo zip, non avviare i file da dentro lo zip.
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
if not errorlevel 1 (
  echo Il server e' gia' acceso. Lascia aperta la finestra TERS Industry - Server.
  echo Poi apri TERS-Industry-cliente.bat e TERS-Industry-tecnico.bat
  pause
  exit /b 0
)

echo Avvio del server su 127.0.0.1:4433
echo Quando la finestra dice "Centralino acceso", il server e' acceso.
echo Poi apri TERS-Industry-cliente.bat e TERS-Industry-tecnico.bat
echo Le finestre attuali non chiedono PIN.
echo.

start "TERS Industry - Server" /D "%~dp0" "%~dp0ters-industry-server.exe"
exit /b 0
