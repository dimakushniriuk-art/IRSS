@echo off
rem TERS - configura completamente la chiavetta del TECNICO:
rem licenza, centralino, programma del tecnico e AVVIA-TECNICO.bat
rem (il centralino parte insieme al tecnico). Solo sviluppo.
rem ATTENZIONE: la chiavetta scelta viene FORMATTATA.
net session >nul 2>&1
if %errorlevel% neq 0 (
  powershell -NoProfile -Command "Start-Process -FilePath '%~f0' -Verb RunAs"
  exit /b
)
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0configura-chiavetta.ps1" -Ruolo tecnico
pause
