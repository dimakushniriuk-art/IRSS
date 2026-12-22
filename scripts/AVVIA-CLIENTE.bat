@echo off
rem IRSS - avvio automatico del cliente dalla chiavetta (cartella IRSS-CLIENTE).
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0due-pc.ps1" -Azione cliente
if %errorlevel% neq 0 echo Cliente non partito: copia il messaggio rosso qui sopra.
echo.
pause
