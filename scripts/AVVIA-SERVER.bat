@echo off
setlocal
cd /d "%~dp0"
title TERS Industry - server

net session >nul 2>&1
if %errorlevel% neq 0 (
  powershell -NoProfile -Command "Start-Process -FilePath '%~f0' -Verb RunAs"
  exit /b
)

echo TERS Industry - server sul PC del tecnico
echo Si apre la finestra del server. Lasciala aperta.
echo.

if not exist "%~dp0ters-industry-server.exe" (
  echo Manca ters-industry-server.exe. Estrai TUTTO lo zip, non avviare i file da dentro lo zip.
  pause
  exit /b 1
)
if not exist "%~dp0ters-industry-ca-tool.exe" (
  echo Manca ters-industry-ca-tool.exe. Estrai TUTTO lo zip in una cartella.
  pause
  exit /b 1
)

powershell -NoProfile -ExecutionPolicy Bypass -Command "Get-ChildItem -LiteralPath '%~dp0' -File | Unblock-File" >nul 2>&1

if not exist "%~dp0ca\radice.anchor" (
  echo Creo la CA di sviluppo...
  "%~dp0ters-industry-ca-tool.exe" init --ca "%~dp0ca" --dev
  if errorlevel 1 (
    echo CA non creata.
    pause
    exit /b 1
  )
)

"%~dp0ters-industry-ca-tool.exe" revoca --ca "%~dp0ca" >nul
if errorlevel 1 (
  echo Elenco di revoca non aggiornato.
  pause
  exit /b 1
)

if not exist "%~dp0dati" mkdir "%~dp0dati"

> "%~dp0ters-industry-server.cfg" (
  echo ascolta = 0.0.0.0:4433
  echo cert-server = server.der
  echo radice = ca\radice.anchor
  echo revoche = ca\revoche.crl
  echo dati = dati
)

netsh advfirewall firewall delete rule name="TERS Industry centralino UDP" >nul 2>&1
netsh advfirewall firewall delete rule name="TERS Industry centralino TCP" >nul 2>&1
netsh advfirewall firewall delete rule name="TERS Industry telefono HTTPS" >nul 2>&1
netsh advfirewall firewall delete rule name="TERS Industry telefono media" >nul 2>&1
netsh advfirewall firewall add rule name="TERS Industry centralino UDP" dir=in action=allow protocol=UDP localport=4433 >nul
netsh advfirewall firewall add rule name="TERS Industry centralino TCP" dir=in action=allow protocol=TCP localport=4433 >nul
netsh advfirewall firewall add rule name="TERS Industry telefono HTTPS" dir=in action=allow protocol=TCP localport=8443 >nul
netsh advfirewall firewall add rule name="TERS Industry telefono media" dir=in action=allow protocol=UDP localport=3478 >nul

tasklist /FI "IMAGENAME eq ters-industry-server.exe" | find /I "ters-industry-server.exe" >nul
if not errorlevel 1 (
  echo Il server e' gia' acceso. Lascia aperta la finestra del server.
  goto :fine
)

echo Avvio del server...
start "TERS Industry - Server" /D "%~dp0" "%~dp0ters-industry-server.exe"

:fine
echo.
echo Quando la finestra dice che il centralino e' acceso, il server e' pronto.
echo La pagina del telefono e' su HTTPS, porta 8443. Sul telefono accetta
echo l'avviso del certificato di prova.
echo Poi usa le chiavette:
echo   tecnico:  TERS Industry\AVVIA-TECNICO.bat
echo   cliente:  TERS Industry\AVVIA-CLIENTE.bat
echo Le finestre attuali non chiedono PIN.
echo.
if exist "%~dp0indirizzo-server.txt" (
  echo Indirizzo scritto sulle chiavette:
  type "%~dp0indirizzo-server.txt"
  echo.
)
pause
exit /b 0
