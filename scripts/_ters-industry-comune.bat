@echo off
setlocal EnableDelayedExpansion
rem Preparazione comune: sblocco file, CA di sviluppo, chiavi simulate, file .cfg.
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -Command "Get-ChildItem -LiteralPath '%~dp0' -File | Unblock-File" >nul 2>&1

if not exist "%~dp0ters-industry-ca-tool.exe" (
  echo Manca ters-industry-ca-tool.exe. Estrai TUTTO lo zip in una cartella.
  exit /b 1
)

if not exist "%~dp0ca\radice.anchor" (
  echo Creo la CA di sviluppo...
  "%~dp0ters-industry-ca-tool.exe" init --ca "%~dp0ca" --dev
  if errorlevel 1 exit /b 1
)

"%~dp0ters-industry-ca-tool.exe" revoca --ca "%~dp0ca" >nul
if errorlevel 1 (
  echo Elenco di revoca non aggiornato.
  exit /b 1
)

if not exist "%~dp0chiave-cliente\TERS-INDUSTRY-SIM\machine.cert" (
  echo Creo la chiave simulata del cliente...
  "%~dp0ters-industry-ca-tool.exe" prepara-chiavetta --usb "%~dp0chiave-cliente" --seriale SIM-0001
  if errorlevel 1 exit /b 1
  "%~dp0ters-industry-ca-tool.exe" emetti-macchina --ca "%~dp0ca" --usb "%~dp0chiave-cliente" --macchina MAC-0001 --cliente "Cliente Prova"
  if errorlevel 1 exit /b 1
)

if not exist "%~dp0chiave-tecnico\TERS-INDUSTRY-SIM\technician.cert" (
  echo Creo la chiave simulata del tecnico...
  "%~dp0ters-industry-ca-tool.exe" prepara-chiavetta --usb "%~dp0chiave-tecnico" --seriale SIM-T1
  if errorlevel 1 exit /b 1
  "%~dp0ters-industry-ca-tool.exe" emetti-tecnico --ca "%~dp0ca" --usb "%~dp0chiave-tecnico" --nome "Mario Rossi" --ruolo "Tecnico TERS Industry" --clienti "Cliente Prova"
  if errorlevel 1 exit /b 1
)

if not exist "%~dp0dati" mkdir "%~dp0dati"

rem I programmi grafici cercano questi file accanto agli .exe.
> "%~dp0ters-industry-cliente.cfg" (
  echo server = 127.0.0.1:4433
  echo cert-server = server.der
  echo radice = ca\radice.anchor
  echo revoche = ca\revoche.crl
  echo chiave = chiave-cliente
  echo lingua = it
  echo lingua-ui = it
)
> "%~dp0ters-industry-tecnico.cfg" (
  echo server = 127.0.0.1:4433
  echo cert-server = server.der
  echo radice = ca\radice.anchor
  echo revoche = ca\revoche.crl
  echo chiave = chiave-tecnico
  echo lingua = it
  echo lingua-ui = it
)
> "%~dp0ters-industry-server.cfg" (
  echo ascolta = 127.0.0.1:4433
  echo cert-server = server.der
  echo radice = ca\radice.anchor
  echo revoche = ca\revoche.crl
  echo dati = dati
)
if not exist "%~dp0ters-industry-cliente.cfg" (
  echo Non riesco a scrivere ters-industry-cliente.cfg
  exit /b 1
)
if not exist "%~dp0ters-industry-tecnico.cfg" (
  echo Non riesco a scrivere ters-industry-tecnico.cfg
  exit /b 1
)
exit /b 0
