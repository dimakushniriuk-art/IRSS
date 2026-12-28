@echo off
title TERS Industry - aggiorna PC e chiavette
rem TERS Industry - aggiorna i programmi sul PC e sulle chiavette gia' preparate.
rem Non formatta e non tocca le chiavi in TERS-INDUSTRY-SIM.
rem Le chiavette col nome vecchio (IRSS) non si convertono: vanno preparate di nuovo.
rem Questo file non cancella nulla.
rem Avviare questo file dalla cartella del pacchetto NUOVO.
rem Non aprire e non incollare aggiorna.ps1.
cd /d "%~dp0"
if not exist "%~dp0aggiorna.ps1" (
  echo Manca aggiorna.ps1 nella cartella del pacchetto.
  pause
  exit /b 1
)
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0aggiorna.ps1"
pause
