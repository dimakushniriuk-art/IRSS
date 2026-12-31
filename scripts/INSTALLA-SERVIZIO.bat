@echo off
title TERS Industry - installa il servizio
rem TERS Industry - installa o aggiorna il servizio su questo PC del cliente.
rem Serve solo se il tecnico deve usare anche le finestre di amministratore.
net session >nul 2>&1
if %errorlevel% neq 0 (
  powershell -NoProfile -Command "Start-Process -FilePath '%~f0' -Verb RunAs"
  exit /b
)
cd /d "%~dp0"
if not exist "%~dp0servizio\installa-servizio-cliente.ps1" (
  echo Manca servizio\installa-servizio-cliente.ps1 sulla chiavetta.
  pause
  exit /b 1
)
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0servizio\installa-servizio-cliente.ps1" -Azione prima
pause
