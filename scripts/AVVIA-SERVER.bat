@echo off
rem IRSS - avvia il centralino di prova su questo PC (di solito il PC del tecnico).
rem Chiede i permessi di amministratore per aprire la porta UDP 4433 nel firewall.
net session >nul 2>&1
if %errorlevel% neq 0 (
  powershell -NoProfile -Command "Start-Process -FilePath '%~f0' -Verb RunAs"
  exit /b
)
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0due-pc.ps1" -Azione server
if %errorlevel% neq 0 echo Centralino non partito: copia il messaggio rosso qui sopra.
echo.
pause
