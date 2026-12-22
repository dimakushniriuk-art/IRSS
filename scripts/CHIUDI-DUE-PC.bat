@echo off
rem IRSS - chiude centralino, cliente e tecnico della prova su due PC.
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0due-pc.ps1" -Azione chiudi
echo.
pause
