@echo off
rem IRSS - avvio automatico del tecnico dalla chiavetta (cartella IRSS-TECNICO).
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0due-pc.ps1" -Azione tecnico
if %errorlevel% neq 0 echo Tecnico non partito: copia il messaggio rosso qui sopra.
echo.
pause
