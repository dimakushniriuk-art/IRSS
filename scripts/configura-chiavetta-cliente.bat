@echo off
rem TERS Industry - configura completamente la chiavetta del CLIENTE:
rem licenza, programma del cliente e AVVIA-CLIENTE.bat (solo sviluppo).
rem ATTENZIONE: la chiavetta scelta viene FORMATTATA.
net session >nul 2>&1
if %errorlevel% neq 0 (
  powershell -NoProfile -Command "Start-Process -FilePath '%~f0' -Verb RunAs"
  exit /b
)
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0configura-chiavetta.ps1" -Ruolo cliente
pause
