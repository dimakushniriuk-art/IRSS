@echo off
setlocal
cd /d "%~dp0"
title IRSS - server
echo IRSS server (centralino di prova)
echo Il server NON apre una finestra grafica.
echo Resta aperta QUESTA finestra nera. Se la chiudi, il server si spegne.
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
  echo Il server e' gia' acceso. Lascia aperta quella finestra.
  echo Poi apri IRSS-cliente.bat e IRSS-tecnico.bat
  pause
  exit /b 0
)

echo Avvio del server su 127.0.0.1:4433
echo Quando compare "Centralino e relay in ascolto", il server e' acceso.
echo Poi apri IRSS-cliente.bat e IRSS-tecnico.bat
echo PIN cliente: 123456    PIN tecnico: 222222
echo.

"%~dp0irss-server.exe" avvia --ascolta 127.0.0.1:4433 --cert-server "%~dp0server.der" --radice "%~dp0ca\radice.anchor" --revoche "%~dp0ca\revoche.crl" --dati "%~dp0dati"
echo.
echo Server fermato.
pause
