@echo off
rem TERS Industry - passo 4 (facoltativo): scarica e prepara i modelli di traduzione della chat.
rem Serve Python 3 (https://www.python.org/downloads/windows/) e Internet.
rem I modelli vanno in %USERPROFILE%\TERS-Industry-prova\modelli-traduzione, dove
rem prova-windows.ps1 li trova da solo. Usa prepara-modelli-traduzione.py.
cd /d "%~dp0"
set "PY=py -3"
where py >nul 2>&1 || set "PY=python"
%PY% --version >nul 2>&1
if %errorlevel% neq 0 (
  echo Python non trovato. Installalo da https://www.python.org/downloads/windows/
  echo spuntando "Add python.exe to PATH", poi rilancia questo file.
  pause
  exit /b 1
)
echo == Installo le librerie Python necessarie (numpy, sentencepiece, safetensors, huggingface_hub)
%PY% -m pip install --user numpy sentencepiece safetensors huggingface_hub
if %errorlevel% neq 0 ( echo Installazione non riuscita. & pause & exit /b 1 )
echo.
echo Invio = italiano, inglese e tedesco (it-en en-it it-de de-it en-de de-en, consigliato)
echo TUTTE = tutte le 15 lingue (molti GB, molto tempo)
set "COPPIE="
set /p "COPPIE=Scelta: "
if /i "%COPPIE%"=="TUTTE" (
  %PY% "%~dp0prepara-modelli-traduzione.py" "%USERPROFILE%\TERS-Industry-prova\modelli-traduzione"
) else (
  %PY% "%~dp0prepara-modelli-traduzione.py" "%USERPROFILE%\TERS-Industry-prova\modelli-traduzione" it-en en-it it-de de-it en-de de-en
)
if %errorlevel% neq 0 ( echo Preparazione non riuscita: copia il messaggio qui sopra. & pause & exit /b 1 )
echo.
echo Modelli pronti in %USERPROFILE%\TERS-Industry-prova\modelli-traduzione
pause
