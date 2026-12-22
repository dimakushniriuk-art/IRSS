@echo off
rem IRSS - prepara le due chiavette gia' programmate per la prova su due PC.
rem Inserisci cliente e tecnico in QUESTO PC, poi doppio clic.
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0due-pc.ps1" -Azione prepara
if %errorlevel% neq 0 echo Preparazione non riuscita: copia il messaggio rosso qui sopra.
echo.
pause
