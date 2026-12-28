@echo off
title TERS Industry - preparazione delle due chiavette
rem TERS Industry - prepara le due chiavette: tecnico e cliente.
rem Ogni chiavetta riceve la chiave, il programma e il .bat di avvio.
rem ATTENZIONE: le chiavette scelte vengono FORMATTATE.
rem Avviare questo file. Non aprire e non incollare configura-chiavetta.ps1.
net session >nul 2>&1
if %errorlevel% neq 0 (
  powershell -NoProfile -Command "Start-Process -FilePath '%~f0' -Verb RunAs"
  exit /b
)
cd /d "%~dp0"
if not exist "%~dp0configura-chiavetta.ps1" (
  echo Manca configura-chiavetta.ps1 nella cartella del pacchetto.
  pause
  exit /b 1
)
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0configura-chiavetta.ps1" -Ruolo entrambe
pause
