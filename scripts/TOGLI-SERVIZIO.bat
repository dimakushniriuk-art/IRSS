@echo off
title TERS Industry - togli il servizio
rem TERS Industry - toglie servizio e programma da questo PC del cliente.
rem Non tocca la chiavetta, i rapporti e i file ricevuti.
net session >nul 2>&1
if %errorlevel% neq 0 (
  powershell -NoProfile -Command "Start-Process -FilePath '%~f0' -Verb RunAs"
  exit /b
)
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0servizio\installa-servizio-cliente.ps1" -Azione togli
pause
