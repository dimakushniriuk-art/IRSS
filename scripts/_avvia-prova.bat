@echo off
rem TERS Industry - parte comune dei passi 5-8: chiede le lettere delle chiavette e avvia
rem prova-windows.ps1 con le opzioni ricevute (%*). Non va lanciato da solo.
cd /d "%~dp0"
echo.
echo Chiavette USB programmate con i passi 2 e 3? Scrivi la lettera (es. E).
echo Invio senza scrivere nulla = chiavi simulate in cartelle (nessuna chiavetta).
set "LC="
set "LT="
set "EXTRA="
set /p "LC=Lettera della chiavetta del CLIENTE: "
if not "%LC%"=="" set /p "LT=Lettera della chiavetta del TECNICO: "
if not "%LC%"=="" (
  if not exist "%LC%:\TERS-INDUSTRY-SIM\machine.cert" ( echo La chiavetta %LC%: non e' una chiave del cliente: rifai il passo 2. & pause & exit /b 1 )
  set "EXTRA=-ChiaveCliente %LC%:\"
)
if not "%LT%"=="" (
  if not exist "%LT%:\TERS-INDUSTRY-SIM\technician.cert" ( echo La chiavetta %LT%: non e' una chiave del tecnico: rifai il passo 3. & pause & exit /b 1 )
  call set "EXTRA=%%EXTRA%% -ChiaveTecnico %LT%:\"
)
powershell -NoProfile -ExecutionPolicy Bypass -File "%~dp0prova-windows.ps1" %* %EXTRA%
if %errorlevel% neq 0 echo La prova non e' partita: copia il messaggio rosso qui sopra.
echo.
echo Questa finestra puo' restare aperta: contiene le istruzioni. A fine prova: 9-chiudi-tutto.
pause
