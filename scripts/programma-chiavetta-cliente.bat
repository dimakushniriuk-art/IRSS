@echo off
rem TERS Industry - programma una chiavetta USB come chiave simulata del CLIENTE (solo sviluppo).
rem Chiede i permessi di amministratore (servono per formattare), poi avvia lo script.
net session >nul 2>&1
if %errorlevel% neq 0 (
  powershell -NoProfile -Command "Start-Process -FilePath '%~f0' -Verb RunAs"
  exit /b
)
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0programma-chiavetta.ps1" -Ruolo cliente
pause
