# TERS - configura completamente una chiavetta USB: licenza, programmi e avvio.
# SOLO SVILUPPO: chiave simulata (file copiabile), CA di sviluppo sul PC.
#
# Si avvia con configura-chiavetta-cliente.bat o configura-chiavetta-tecnico.bat.
# Cosa fa:
#   1. mostra SOLO le chiavette USB (mai i dischi interni);
#   2. chiede quale formattare e, per conferma, di riscrivere la lettera;
#   3. formatta (exFAT) e crea la chiave + certificato (licenza);
#   4. copia i programmi, i file di fiducia e lo script di avvio.
# Cliente: ters-ui-client + AVVIA-CLIENTE.bat
# Tecnico: ters-server + ters-ui-tech + AVVIA-TECNICO.bat
#          (AVVIA-TECNICO.bat avvia il centralino e poi il programma del tecnico).
#
# Prove senza formattare:
#   -SoloElenco
#   -CartellaProva DIR -Ruolo cliente|tecnico
param(
    [ValidateSet("", "cliente", "tecnico")]
    [string]$Ruolo = "",
    [switch]$SoloElenco,
    [string]$CartellaProva = ""
)
$ErrorActionPreference = "Stop"
$B = $PSScriptRoot
$D = Join-Path $env:USERPROFILE "TERS-prova"
New-Item -ItemType Directory -Force $D | Out-Null
$Registro = Join-Path $D "registro-chiavette.log"
$PinCliente = "123456"
$PinTecnico = "222222"
$MaxGB = 256
$ServerAscolto = "127.0.0.1:4433"

function ScriviUtf8SenzaBom([string]$percorso, [string]$testo) {
    $utf8 = New-Object System.Text.UTF8Encoding $false
    [System.IO.File]::WriteAllText($percorso, $testo, $utf8)
}

function Scrivi([string]$testo) {
    $riga = "{0:yyyy-MM-dd HH:mm:ss}  {1}" -f (Get-Date), $testo
    Add-Content -Path $Registro -Value $riga -Encoding UTF8
    Write-Host $testo
}

function EseguiDa([string]$cartella, [string]$exe, [string[]]$argomenti) {
    $ErrorActionPreference = "Continue"
    $out = & (Join-Path $cartella $exe) @argomenti 2>&1 | Out-String
    $codice = $LASTEXITCODE
    $ErrorActionPreference = "Stop"
    Scrivi ("  {0} {1}: codice {2}" -f $exe, $argomenti[0], $codice)
    if ($codice -ne 0) { throw "$exe $($argomenti[0]) non riuscito:`n$out" }
    return $out
}

function Chiavette {
    $sistema = $env:SystemDrive.TrimEnd(':')
    $elenco = @()
    foreach ($disco in Get-Disk | Where-Object { $_.BusType -eq 'USB' -and -not $_.IsSystem -and -not $_.IsBoot }) {
        foreach ($p in Get-Partition -DiskNumber $disco.Number -ErrorAction SilentlyContinue) {
            if (-not $p.DriveLetter -or [string]$p.DriveLetter -eq $sistema) { continue }
            $v = Get-Volume -DriveLetter $p.DriveLetter -ErrorAction SilentlyContinue
            if (-not $v) { continue }
            $elenco += [pscustomobject]@{
                Disco     = $disco.Number
                Lettera   = [string]$p.DriveLetter
                GB        = [math]::Round($disco.Size / 1GB, 1)
                Etichetta = $v.FileSystemLabel
                Modello   = $disco.FriendlyName
            }
        }
    }
    return ,$elenco
}

# Prima di formattare: la lettera deve essere ancora lo stesso disco USB.
function Stesso-Disco($scelta) {
    $ora = @(Chiavette | Where-Object { $_.Lettera -eq $scelta.Lettera })
    if ($ora.Count -ne 1) { return $false }
    return ($ora[0].Disco -eq $scelta.Disco -and $ora[0].Modello -eq $scelta.Modello -and $ora[0].GB -eq $scelta.GB)
}

function Assicura-CaELicenzaServer {
    $ca = Join-Path $D "ca"
    if (-not (Test-Path (Join-Path $ca "radice.anchor"))) {
        Scrivi "Creo la CA di sviluppo in $ca"
        EseguiDa $B "ters-ca-tool.exe" @("init", "--ca", $ca, "--dev") | Out-Null
    }
    EseguiDa $B "ters-ca-tool.exe" @("revoca", "--ca", $ca) | Out-Null

    $cert = Join-Path $D "server.der"
    $chiave = Join-Path $D "server.key"
    if ((Test-Path $cert) -and (Test-Path $chiave)) { return }

    Scrivi "Creo il certificato del centralino (server.der)"
    Get-Process ters-server -ErrorAction SilentlyContinue | Stop-Process -Force
    Start-Sleep -Milliseconds 400
    $dati = Join-Path $D "dati-setup"
    New-Item -ItemType Directory -Force $dati | Out-Null
    $p = Start-Process -FilePath (Join-Path $B "ters-server.exe") -WorkingDirectory $D -PassThru -WindowStyle Hidden -ArgumentList @(
        "avvia", "--ascolta", $ServerAscolto, "--cert-server", "server.der",
        "--radice", "ca\radice.anchor",
        "--revoche", "ca\revoche.crl",
        "--dati", "dati-setup"
    )
    $ok = $false
    for ($i = 0; $i -lt 50; $i++) {
        Start-Sleep -Milliseconds 200
        if ((Test-Path $cert) -and (Test-Path $chiave)) { $ok = $true; break }
    }
    if ($p -and -not $p.HasExited) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }
    Get-Process ters-server -ErrorAction SilentlyContinue | Stop-Process -Force
    if (-not $ok) { throw "il centralino non ha creato server.der" }
}

function ProgrammaChiave([string]$radice, [string]$ruolo) {
    $ca = Join-Path $D "ca"
    if ($ruolo -eq "cliente") {
        EseguiDa $B "ters-ca-tool.exe" @("prepara-chiavetta", "--usb", $radice, "--seriale", "SIM-0001", "--pin", $PinCliente) | Out-Null
        EseguiDa $B "ters-ca-tool.exe" @("emetti-macchina", "--ca", $ca, "--usb", $radice, "--pin", $PinCliente, "--macchina", "MAC-0001", "--cliente", "Cliente Prova") | Out-Null
        $qr = EseguiDa $B "ters-ui-client.exe" @("qr", "--usb", $radice, "--pin", $PinCliente)
        if ($qr -notmatch "TERS1-") { throw "controllo non riuscito: nessun codice generato" }
        Scrivi "Licenza CLIENTE pronta (MAC-0001). PIN $PinCliente"
    } else {
        EseguiDa $B "ters-ca-tool.exe" @("prepara-chiavetta", "--usb", $radice, "--seriale", "SIM-T1", "--pin", $PinTecnico) | Out-Null
        EseguiDa $B "ters-ca-tool.exe" @("emetti-tecnico", "--ca", $ca, "--usb", $radice, "--pin", $PinTecnico, "--nome", "Mario Rossi", "--ruolo", "Tecnico TERS", "--clienti", "Cliente Prova") | Out-Null
        if (-not (Test-Path (Join-Path $radice "TERS-SIM\technician.cert"))) { throw "certificato del tecnico mancante" }
        Scrivi "Licenza TECNICO pronta (Mario Rossi). PIN $PinTecnico"
    }
}

function CopiaLicenza([string]$destLicenza, [switch]$ConChiaveServer) {
    New-Item -ItemType Directory -Force $destLicenza | Out-Null
    Copy-Item (Join-Path $D "ca\radice.anchor") (Join-Path $destLicenza "radice.anchor") -Force
    Copy-Item (Join-Path $D "ca\revoche.crl") (Join-Path $destLicenza "revoche.crl") -Force
    Copy-Item (Join-Path $D "server.der") (Join-Path $destLicenza "server.der") -Force
    if ($ConChiaveServer) {
        Copy-Item (Join-Path $D "server.key") (Join-Path $destLicenza "server.key") -Force
    }
}

function ScriviAvvioCliente([string]$prog) {
    $cfg = @"
# Chiavetta cliente TERS (solo sviluppo)
server = $ServerAscolto
cert-server = licenza\server.der
radice = licenza\radice.anchor
revoche = licenza\revoche.crl
"@
    ScriviUtf8SenzaBom (Join-Path $prog "ters-cliente.cfg") $cfg
    $bat = @"
@echo off
rem TERS - avvio del programma del cliente dalla chiavetta (solo sviluppo).
cd /d "%~dp0"
if not exist "%~dp0ters-ui-client.exe" ( echo Manca ters-ui-client.exe & pause & exit /b 1 )
if not exist "%~dp0licenza\server.der" ( echo Manca la licenza del centralino & pause & exit /b 1 )
echo Avvio del programma del cliente. PIN di prova: 123456
start "TERS-cliente" "%~dp0ters-ui-client.exe"
"@
    Set-Content -Path (Join-Path $prog "AVVIA-CLIENTE.bat") -Value $bat -Encoding ASCII
    $chiudi = @"
@echo off
taskkill /IM ters-ui-client.exe /F >nul 2>&1
echo Programma del cliente chiuso.
pause
"@
    Set-Content -Path (Join-Path $prog "CHIUDI.bat") -Value $chiudi -Encoding ASCII
}

function ScriviAvvioTecnico([string]$prog) {
    $cfg = @"
# Chiavetta tecnico TERS (solo sviluppo)
server = $ServerAscolto
cert-server = licenza\server.der
radice = licenza\radice.anchor
revoche = licenza\revoche.crl
"@
    ScriviUtf8SenzaBom (Join-Path $prog "ters-tecnico.cfg") $cfg
    $bat = @"
@echo off
rem TERS - avvia il centralino e poi il programma del tecnico (solo sviluppo).
cd /d "%~dp0"
if not exist "%~dp0ters-server.exe" ( echo Manca ters-server.exe & pause & exit /b 1 )
if not exist "%~dp0ters-ui-tech.exe" ( echo Manca ters-ui-tech.exe & pause & exit /b 1 )
if not exist "%~dp0licenza\server.der" ( echo Manca la licenza del centralino & pause & exit /b 1 )
if not exist "%~dp0dati" mkdir "%~dp0dati"
echo Avvio del centralino...
start "TERS-centralino" /MIN "%~dp0ters-server.exe" avvia --ascolta $ServerAscolto --cert-server "%~dp0licenza\server.der" --chiave-server "%~dp0licenza\server.key" --radice "%~dp0licenza\radice.anchor" --revoche "%~dp0licenza\revoche.crl" --dati "%~dp0dati"
set /a N=0
:attesa
tasklist /FI "IMAGENAME eq ters-server.exe" | find /I "ters-server.exe" >nul
if not errorlevel 1 goto partito
set /a N+=1
if %N% GEQ 25 ( echo Il centralino non e' partito. & pause & exit /b 1 )
timeout /t 1 /nobreak >nul
goto attesa
:partito
timeout /t 1 /nobreak >nul
echo Avvio del programma del tecnico. PIN di prova: 222222
start "TERS-tecnico" "%~dp0ters-ui-tech.exe"
echo Centralino e tecnico avviati. Per chiudere: CHIUDI.bat
"@
    Set-Content -Path (Join-Path $prog "AVVIA-TECNICO.bat") -Value $bat -Encoding ASCII
    $chiudi = @"
@echo off
taskkill /IM ters-ui-tech.exe /F >nul 2>&1
taskkill /IM ters-server.exe /F >nul 2>&1
echo Centralino e tecnico chiusi.
pause
"@
    Set-Content -Path (Join-Path $prog "CHIUDI.bat") -Value $chiudi -Encoding ASCII
}

function InstallaSoftware([string]$radice, [string]$ruolo) {
    $prog = Join-Path $radice "TERS"
    New-Item -ItemType Directory -Force $prog | Out-Null
    $licenza = Join-Path $prog "licenza"
    if ($ruolo -eq "cliente") {
        Copy-Item (Join-Path $B "ters-ui-client.exe") (Join-Path $prog "ters-ui-client.exe") -Force
        CopiaLicenza $licenza
        ScriviAvvioCliente $prog
        foreach ($f in "ters-ui-client.exe", "ters-cliente.cfg", "AVVIA-CLIENTE.bat", "licenza\server.der", "licenza\radice.anchor", "licenza\revoche.crl") {
            if (-not (Test-Path (Join-Path $prog $f))) { throw "manca $f sulla chiavetta del cliente" }
        }
        if (-not (Test-Path (Join-Path $radice "TERS-SIM\machine.cert"))) { throw "manca la licenza della macchina" }
        Scrivi "Software del CLIENTE copiato. Avvio: TERS\AVVIA-CLIENTE.bat"
    } else {
        Copy-Item (Join-Path $B "ters-server.exe") (Join-Path $prog "ters-server.exe") -Force
        Copy-Item (Join-Path $B "ters-ui-tech.exe") (Join-Path $prog "ters-ui-tech.exe") -Force
        CopiaLicenza $licenza -ConChiaveServer
        New-Item -ItemType Directory -Force (Join-Path $prog "dati") | Out-Null
        ScriviAvvioTecnico $prog
        foreach ($f in "ters-server.exe", "ters-ui-tech.exe", "ters-tecnico.cfg", "AVVIA-TECNICO.bat", "licenza\server.der", "licenza\server.key", "licenza\radice.anchor", "licenza\revoche.crl") {
            if (-not (Test-Path (Join-Path $prog $f))) { throw "manca $f sulla chiavetta del tecnico" }
        }
        if (-not (Test-Path (Join-Path $radice "TERS-SIM\technician.cert"))) { throw "manca la licenza del tecnico" }
        Scrivi "Software del TECNICO e del centralino copiati. Avvio: TERS\AVVIA-TECNICO.bat"
    }
}

function Configura([string]$radice, [string]$ruolo) {
    Assicura-CaELicenzaServer
    ProgrammaChiave $radice $ruolo
    InstallaSoftware $radice $ruolo
}

foreach ($exe in "ters-ca-tool.exe", "ters-ui-client.exe", "ters-ui-tech.exe", "ters-server.exe") {
    if (-not (Test-Path (Join-Path $B $exe))) { throw "manca $exe nella cartella $B" }
}

if ($SoloElenco) {
    $c = Chiavette
    if ($c.Count -eq 0) { Write-Host "Nessuna chiavetta USB trovata." } else { $c | Format-Table -AutoSize | Out-String | Write-Host }
    exit 0
}

if ($CartellaProva) {
    if (-not $Ruolo) { throw "con -CartellaProva serve -Ruolo cliente|tecnico" }
    Scrivi "== Prova senza chiavetta: configuro la cartella $CartellaProva come $Ruolo"
    New-Item -ItemType Directory -Force $CartellaProva | Out-Null
    Configura $CartellaProva $Ruolo
    exit 0
}

if (-not $Ruolo) { throw "serve -Ruolo cliente|tecnico" }

$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) { throw "serve l'amministratore per formattare: avvia il file .bat (lo chiede da solo)" }

$nomeRuolo = if ($Ruolo -eq "cliente") { "CLIENTE" } else { "TECNICO" }
Scrivi "== TERS: configurazione completa chiavetta $nomeRuolo (solo sviluppo)"
Write-Host "La chiavetta riceve licenza, programmi e file di avvio."
if ($Ruolo -eq "tecnico") { Write-Host "Sulla chiavetta del tecnico, AVVIA-TECNICO.bat avvia anche il centralino." }

while ($true) {
    $c = Chiavette
    if ($c.Count -eq 0) {
        Read-Host "Nessuna chiavetta USB trovata. Inseriscila e premi Invio (Ctrl+C per uscire)" | Out-Null
        continue
    }
    Write-Host ""
    Write-Host "Chiavette USB trovate (i dischi interni non sono mai mostrati):"
    for ($i = 0; $i -lt $c.Count; $i++) {
        $x = $c[$i]
        Write-Host ("  {0}) {1}:  {2} GB  etichetta '{3}'  ({4}, disco {5})" -f ($i + 1), $x.Lettera, $x.GB, $x.Etichetta, $x.Modello, $x.Disco)
    }
    $n = Read-Host "Numero della chiavetta da configurare come $nomeRuolo"
    $idx = 0
    if (-not [int]::TryParse($n, [ref]$idx) -or $idx -lt 1 -or $idx -gt $c.Count) { Write-Host "Numero non valido."; continue }
    $scelta = $c[$idx - 1]
    if ($scelta.GB -gt $MaxGB) { Write-Host "Piu' grande di $MaxGB GB: non sembra una chiavetta, la salto per sicurezza."; continue }

    Write-Host ""
    Write-Host ("ATTENZIONE: tutti i dati su {0}: ({1} GB, '{2}') saranno CANCELLATI." -f $scelta.Lettera, $scelta.GB, $scelta.Etichetta) -ForegroundColor Yellow
    $conferma = Read-Host "Per confermare riscrivi la lettera dell'unita' (es. $($scelta.Lettera)), altro per annullare"
    if ($conferma.Trim().TrimEnd(':').ToUpper() -ne $scelta.Lettera.ToUpper()) { Scrivi "Annullato: nessuna modifica."; continue }
    if (-not (Stesso-Disco $scelta)) { Scrivi "Annullato: la lettera non e' piu' la stessa chiavetta USB."; continue }

    $etichetta = if ($Ruolo -eq "cliente") { "TERSCLIENTE" } else { "TERSTECNICO" }
    Scrivi ("Formatto {0}: ({1} GB, disco {2}) come exFAT '{3}'" -f $scelta.Lettera, $scelta.GB, $scelta.Disco, $etichetta)
    Format-Volume -DriveLetter $scelta.Lettera -FileSystem exFAT -NewFileSystemLabel $etichetta -Force -Confirm:$false | Out-Null
    Scrivi "Formattazione completata."
    try {
        Configura ("{0}:\" -f $scelta.Lettera) $Ruolo
        Write-Host ""
        Write-Host "Chiavetta $nomeRuolo pronta su $($scelta.Lettera):\"
        if ($Ruolo -eq "cliente") {
            Write-Host "Avvio: $($scelta.Lettera):\TERS\AVVIA-CLIENTE.bat    PIN 123456"
        } else {
            Write-Host "Avvio: $($scelta.Lettera):\TERS\AVVIA-TECNICO.bat    PIN 222222"
            Write-Host "Questo avvio apre insieme il centralino e il programma del tecnico."
        }
    } catch {
        Scrivi "ERRORE: $_"
    }
    Write-Host ""
    $ancora = Read-Host "Configurare un'altra chiavetta $nomeRuolo? (S/N)"
    if ($ancora.ToUpper() -ne "S") { break }
}
Write-Host ""
Write-Host "Registro: $Registro"
