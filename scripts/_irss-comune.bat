@echo off
rem Preparazione comune: sblocco file, CA di sviluppo, chiavi simulate.
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -Command "Get-ChildItem -LiteralPath '%~dp0' -File | Unblock-File" >nul 2>&1

if not exist "%~dp0irss-ca-tool.exe" (
  echo Manca irss-ca-tool.exe. Estrai TUTTO lo zip in una cartella.
  exit /b 1
)

if not exist "%~dp0ca\radice.anchor" (
  echo Creo la CA di sviluppo...
  "%~dp0irss-ca-tool.exe" init --ca "%~dp0ca" --dev
  if errorlevel 1 exit /b 1
)

"%~dp0irss-ca-tool.exe" revoca --ca "%~dp0ca" >nul
if errorlevel 1 (
  echo Elenco di revoca non aggiornato.
  exit /b 1
)

if not exist "%~dp0chiave-cliente\IRSS-SIM\machine.cert" (
  echo Creo la chiave simulata del cliente...
  "%~dp0irss-ca-tool.exe" prepara-chiavetta --usb "%~dp0chiave-cliente" --seriale SIM-0001 --pin 123456
  if errorlevel 1 exit /b 1
  "%~dp0irss-ca-tool.exe" emetti-macchina --ca "%~dp0ca" --usb "%~dp0chiave-cliente" --pin 123456 --macchina MAC-0001 --cliente "Cliente Prova"
  if errorlevel 1 exit /b 1
)

if not exist "%~dp0chiave-tecnico\IRSS-SIM\technician.cert" (
  echo Creo la chiave simulata del tecnico...
  "%~dp0irss-ca-tool.exe" prepara-chiavetta --usb "%~dp0chiave-tecnico" --seriale SIM-T1 --pin 222222
  if errorlevel 1 exit /b 1
  "%~dp0irss-ca-tool.exe" emetti-tecnico --ca "%~dp0ca" --usb "%~dp0chiave-tecnico" --pin 222222 --nome "Mario Rossi" --ruolo "Tecnico IRSS" --clienti "Cliente Prova"
  if errorlevel 1 exit /b 1
)

if not exist "%~dp0dati" mkdir "%~dp0dati"
exit /b 0
