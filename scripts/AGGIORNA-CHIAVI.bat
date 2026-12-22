@echo off
rem IRSS - ricopia indirizzo, certificato e revoche sulle chiavette inserite.
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0due-pc.ps1" -Azione aggiorna
if %errorlevel% neq 0 echo Aggiornamento non riuscito: copia il messaggio rosso qui sopra.
echo.
pause
