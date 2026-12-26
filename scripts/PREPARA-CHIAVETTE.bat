@echo off
rem IRSS - prepara le due chiavette: tecnico e cliente.
rem Ogni chiavetta riceve la chiave, il programma e il .bat di avvio.
rem ATTENZIONE: le chiavette scelte vengono FORMATTATE.
net session >nul 2>&1
if %errorlevel% neq 0 (
  powershell -NoProfile -Command "Start-Process -FilePath '%~f0' -Verb RunAs"
  exit /b
)
cd /d "%~dp0"
echo IRSS - preparazione delle due chiavette
echo Servono due chiavette USB che si possono cancellare.
echo Prima il TECNICO, poi il CLIENTE.
echo.
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0configura-chiavetta.ps1" -Ruolo entrambe
pause
