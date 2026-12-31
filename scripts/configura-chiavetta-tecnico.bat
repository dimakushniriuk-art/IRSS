@echo off
rem TERS Industry - configura completamente la chiavetta del TECNICO:
rem licenza, programma del tecnico e AVVIA-TECNICO.bat.
rem Il centralino resta sul PC del tecnico. Solo sviluppo.
rem ATTENZIONE: la chiavetta scelta viene FORMATTATA.
net session >nul 2>&1
if %errorlevel% neq 0 (
  powershell -NoProfile -Command "Start-Process -FilePath '%~f0' -Verb RunAs"
  exit /b
)
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0configura-chiavetta.ps1" -Ruolo tecnico
pause
