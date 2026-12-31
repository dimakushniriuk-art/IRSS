# TERS Industry - configura completamente una chiavetta USB: licenza, programmi e avvio.
# SOLO SVILUPPO: chiave simulata (file copiabile), CA di sviluppo sul PC.
#
# Si avvia con PREPARA-CHIAVETTE.bat (entrambe) oppure con i .bat di un solo ruolo.
# Cosa fa:
#   1. mostra SOLO le chiavette USB (mai i dischi interni);
#   2. chiede quale formattare e, per conferma, di riscrivere la lettera;
#   3. formatta (exFAT) e crea la chiave + certificato (licenza);
#   4. copia i programmi, i file di fiducia e lo script di avvio.
# Cliente: ters-industry-client + AVVIA-CLIENTE.bat, e INSTALLA-SERVIZIO.bat per il servizio
# Tecnico: ters-industry-technician + AVVIA-TECNICO.bat + modelli di traduzione
#          (il centralino sta sul PC del tecnico, non sulla chiavetta).
#
# Prove senza formattare:
#   -SoloElenco
#   -CartellaProva DIR -Ruolo cliente|tecnico
param(
    [ValidateSet("", "cliente", "tecnico", "entrambe")]
    [string]$Ruolo = "",
    [switch]$SoloElenco,
    [string]$CartellaProva = ""
)
$ErrorActionPreference = "Stop"
# Incollato in una finestra PowerShell, $PSScriptRoot e' vuoto: la cartella
# del pacchetto non si trova e il registro non si puo' scrivere.
if ([string]::IsNullOrWhiteSpace($PSScriptRoot)) {
    Write-Host "Non incollare questo file in PowerShell."
    Write-Host "Chiudi questa finestra, apri la cartella del pacchetto e avvia PREPARA-CHIAVETTE.bat."
    exit 1
}
$B = $PSScriptRoot
$D = $B
New-Item -ItemType Directory -Force $D | Out-Null
$Registro = Join-Path $D "registro-chiavette.log"
$MaxGB = 256
$Porta = 4433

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

function IndirizzoServer {
    $salvato = Join-Path $D "indirizzo-server.txt"
    try {
        $route = Get-NetRoute -DestinationPrefix "0.0.0.0/0" -ErrorAction SilentlyContinue |
            Sort-Object RouteMetric, InterfaceMetric |
            Select-Object -First 1
        if ($route) {
            $ip = Get-NetIPAddress -InterfaceIndex $route.ifIndex -AddressFamily IPv4 -ErrorAction SilentlyContinue |
                Where-Object { $_.IPAddress -notlike "127.*" -and $_.IPAddress -notlike "169.254.*" } |
                Select-Object -First 1
            if ($ip) {
                $addr = "{0}:{1}" -f $ip.IPAddress, $Porta
                ScriviUtf8SenzaBom $salvato $addr
                return $addr
            }
        }
        $ip = Get-NetIPAddress -AddressFamily IPv4 -ErrorAction SilentlyContinue |
            Where-Object { $_.IPAddress -notlike "127.*" -and $_.IPAddress -notlike "169.254.*" } |
            Select-Object -First 1
        if ($ip) {
            $addr = "{0}:{1}" -f $ip.IPAddress, $Porta
            ScriviUtf8SenzaBom $salvato $addr
            return $addr
        }
    } catch {
        Scrivi "Indirizzo di rete non letto: uso 127.0.0.1"
    }
    $addr = "127.0.0.1:{0}" -f $Porta
    ScriviUtf8SenzaBom $salvato $addr
    return $addr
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

# Chiavette restituisce un solo oggetto (l'elenco). Non va messo in pipeline:
# Where-Object vedrebbe l'elenco intero e i campi diventerebbero System.Object[].
function ElencoChiavette {
    $raw = Chiavette
    $out = @()
    if ($null -eq $raw) { return $out }
    foreach ($x in @($raw)) {
        if ($null -eq $x) { continue }
        if ($x -is [System.Array]) {
            foreach ($y in $x) {
                if ($null -ne $y) { $out += $y }
            }
        } else {
            $out += $x
        }
    }
    return $out
}

# Prima di formattare: la lettera deve essere ancora lo stesso disco USB.
function Stesso-Disco($scelta) {
    $ora = @()
    foreach ($x in @(ElencoChiavette)) {
        if ($x.Lettera -eq $scelta.Lettera) { $ora += $x }
    }
    if ($ora.Count -ne 1) { return $false }
    return ($ora[0].Disco -eq $scelta.Disco -and $ora[0].Modello -eq $scelta.Modello -and $ora[0].GB -eq $scelta.GB)
}

function Assicura-CaELicenzaServer {
    $ca = Join-Path $D "ca"
    if (-not (Test-Path (Join-Path $ca "radice.anchor"))) {
        Scrivi "Creo la CA di sviluppo in $ca"
        EseguiDa $B "ters-industry-ca-tool.exe" @("init", "--ca", $ca, "--dev") | Out-Null
    }
    EseguiDa $B "ters-industry-ca-tool.exe" @("revoca", "--ca", $ca) | Out-Null

    $cert = Join-Path $D "server.der"
    $chiave = Join-Path $D "server.key"
    if ((Test-Path $cert) -and (Test-Path $chiave)) { return }

    Scrivi "Creo il certificato del centralino (server.der)"
    $dati = Join-Path $D "dati-setup"
    New-Item -ItemType Directory -Force $dati | Out-Null
    $outLog = Join-Path $D "server-setup.log"
    $errLog = Join-Path $D "server-setup.err"
    $ok = $false
    $ultimo = ""
    for ($tentativo = 1; $tentativo -le 2; $tentativo++) {
        Get-Process ters-industry-server -ErrorAction SilentlyContinue | Stop-Process -Force
        Start-Sleep -Milliseconds 400
        Remove-Item $outLog, $errLog -Force -ErrorAction SilentlyContinue
        $p = Start-Process -FilePath (Join-Path $B "ters-industry-server.exe") -WorkingDirectory $D -PassThru -WindowStyle Hidden -RedirectStandardOutput $outLog -RedirectStandardError $errLog -ArgumentList @(
            "avvia", "--ascolta", "127.0.0.1:$Porta", "--cert-server", "server.der",
            "--radice", "ca\radice.anchor",
            "--revoche", "ca\revoche.crl",
            "--dati", "dati-setup"
        )
        for ($i = 0; $i -lt 150; $i++) {
            Start-Sleep -Milliseconds 200
            if ((Test-Path $cert) -and (Test-Path $chiave)) { $ok = $true; break }
            if ($p -and $p.HasExited) { break }
        }
        if ($p -and -not $p.HasExited) { Stop-Process -Id $p.Id -Force -ErrorAction SilentlyContinue }
        Get-Process ters-industry-server -ErrorAction SilentlyContinue | Stop-Process -Force
        if ($ok) { break }
        if ($p) { $p.Refresh() }
        $codice = if ($p) { $p.ExitCode } else { "?" }
        $pezzi = @()
        foreach ($f in @($outLog, $errLog)) {
            if (Test-Path $f) {
                $t = Get-Content $f -Raw -ErrorAction SilentlyContinue
                if ($t) { $pezzi += $t.Trim() }
            }
        }
        $msg = if ($pezzi.Count -eq 0) { "(nessun messaggio del centralino)" } else { $pezzi -join "`n" }
        $ultimo = "tentativo $tentativo, codice $codice`n$msg"
        Scrivi "Il centralino non ha creato server.der. $ultimo"
    }
    Remove-Item $outLog, $errLog -Force -ErrorAction SilentlyContinue
    if (-not $ok) { throw "il centralino non ha creato server.der`n$ultimo" }
}

function ProgrammaChiave([string]$radice, [string]$ruolo) {
    $ca = Join-Path $D "ca"
    if ($ruolo -eq "cliente") {
        EseguiDa $B "ters-industry-ca-tool.exe" @("prepara-chiavetta", "--usb", $radice, "--seriale", "SIM-0001") | Out-Null
        EseguiDa $B "ters-industry-ca-tool.exe" @("emetti-macchina", "--ca", $ca, "--usb", $radice, "--macchina", "MAC-0001", "--cliente", "Cliente Prova") | Out-Null
        if (-not (Test-Path (Join-Path $radice "TERS-INDUSTRY-SIM\machine.cert"))) { throw "controllo non riuscito: certificato della macchina mancante" }
        Scrivi "Licenza CLIENTE pronta (MAC-0001)."
    } else {
        EseguiDa $B "ters-industry-ca-tool.exe" @("prepara-chiavetta", "--usb", $radice, "--seriale", "SIM-T1") | Out-Null
        EseguiDa $B "ters-industry-ca-tool.exe" @("emetti-tecnico", "--ca", $ca, "--usb", $radice, "--nome", "Mario Rossi", "--ruolo", "Tecnico TERS Industry", "--clienti", "Cliente Prova") | Out-Null
        if (-not (Test-Path (Join-Path $radice "TERS-INDUSTRY-SIM\technician.cert"))) { throw "certificato del tecnico mancante" }
        Scrivi "Licenza TECNICO pronta (Mario Rossi)."
    }
}

function CopiaLicenza([string]$destLicenza) {
    New-Item -ItemType Directory -Force $destLicenza | Out-Null
    Copy-Item (Join-Path $D "ca\radice.anchor") (Join-Path $destLicenza "radice.anchor") -Force
    Copy-Item (Join-Path $D "ca\revoche.crl") (Join-Path $destLicenza "revoche.crl") -Force
    Copy-Item (Join-Path $D "server.der") (Join-Path $destLicenza "server.der") -Force
}

# Programmi per installare il servizio sul PC del cliente. Restano sulla
# chiavetta: si installano solo avviando INSTALLA-SERVIZIO.bat.
function CopiaServizio([string]$prog) {
    $dest = Join-Path $prog "servizio"
    New-Item -ItemType Directory -Force $dest | Out-Null
    foreach ($f in "ters-industry-servizio.exe", "ters-industry-rete.exe", "ters-industry-aiuto.exe", "ters-industry-aiuto-winlogon.exe", "installa-servizio-cliente.ps1") {
        Copy-Item (Join-Path $B $f) (Join-Path $dest $f) -Force
    }
    foreach ($f in "INSTALLA-SERVIZIO.bat", "TOGLI-SERVIZIO.bat") {
        Copy-Item (Join-Path $B $f) (Join-Path $prog $f) -Force
    }
}

function ScriviAvvioCliente([string]$prog, [string]$server) {
    $cfg = @"
# Chiavetta cliente TERS Industry (solo sviluppo)
server = $server
cert-server = licenza\server.der
radice = licenza\radice.anchor
revoche = licenza\revoche.crl
lingua = it
lingua-ui = it
"@
    ScriviUtf8SenzaBom (Join-Path $prog "ters-industry-cliente.cfg") $cfg
    $bat = @"
@echo off
rem TERS Industry - avvio del programma del cliente dalla chiavetta (solo sviluppo).
cd /d "%~dp0"
if not exist "%~dp0ters-industry-client.exe" ( echo Manca ters-industry-client.exe & pause & exit /b 1 )
if not exist "%~dp0licenza\server.der" ( echo Manca la licenza del centralino & pause & exit /b 1 )
echo Avvio del programma del cliente.
start "TERS-Industry-cliente" /D "%~dp0" "%~dp0ters-industry-client.exe"
"@
    Set-Content -Path (Join-Path $prog "AVVIA-CLIENTE.bat") -Value $bat -Encoding ASCII
    $chiudi = @"
@echo off
taskkill /IM ters-industry-client.exe /F >nul 2>&1
echo Programma del cliente chiuso.
pause
"@
    Set-Content -Path (Join-Path $prog "CHIUDI.bat") -Value $chiudi -Encoding ASCII
}

function ScriviAvvioTecnico([string]$prog, [string]$server) {
    $cfg = @"
# Chiavetta tecnico TERS Industry (solo sviluppo)
server = $server
cert-server = licenza\server.der
radice = licenza\radice.anchor
revoche = licenza\revoche.crl
modelli = modelli-traduzione
lingua = it
lingua-ui = it
"@
    ScriviUtf8SenzaBom (Join-Path $prog "ters-industry-tecnico.cfg") $cfg
    $bat = @"
@echo off
rem TERS Industry - avvia il programma del tecnico dalla chiavetta (solo sviluppo).
rem Il centralino deve essere gia' acceso sul PC del tecnico (AVVIA-SERVER.bat).
cd /d "%~dp0"
if not exist "%~dp0ters-industry-technician.exe" ( echo Manca ters-industry-technician.exe & pause & exit /b 1 )
if not exist "%~dp0licenza\server.der" ( echo Manca la licenza del centralino & pause & exit /b 1 )
echo Avvio del programma del tecnico.
echo Il server deve essere acceso sul PC del tecnico.
start "TERS-Industry-tecnico" /D "%~dp0" "%~dp0ters-industry-technician.exe"
"@
    Set-Content -Path (Join-Path $prog "AVVIA-TECNICO.bat") -Value $bat -Encoding ASCII
    $chiudi = @"
@echo off
taskkill /IM ters-industry-technician.exe /F >nul 2>&1
echo Programma del tecnico chiuso.
pause
"@
    Set-Content -Path (Join-Path $prog "CHIUDI.bat") -Value $chiudi -Encoding ASCII
}

function InstallaSoftware([string]$radice, [string]$ruolo) {
    $prog = Join-Path $radice "TERS Industry"
    New-Item -ItemType Directory -Force $prog | Out-Null
    $licenza = Join-Path $prog "licenza"
    $server = IndirizzoServer
    if ($ruolo -eq "cliente") {
        Copy-Item (Join-Path $B "ters-industry-client.exe") (Join-Path $prog "ters-industry-client.exe") -Force
        CopiaLicenza $licenza
        ScriviAvvioCliente $prog $server
        CopiaServizio $prog
        foreach ($f in "INSTALLA-SERVIZIO.bat", "TOGLI-SERVIZIO.bat", "servizio\ters-industry-servizio.exe", "servizio\installa-servizio-cliente.ps1", "ters-industry-client.exe", "ters-industry-cliente.cfg", "AVVIA-CLIENTE.bat", "licenza\server.der", "licenza\radice.anchor", "licenza\revoche.crl") {
            if (-not (Test-Path (Join-Path $prog $f))) { throw "manca $f sulla chiavetta del cliente" }
        }
        if (-not (Test-Path (Join-Path $radice "TERS-INDUSTRY-SIM\machine.cert"))) { throw "manca la licenza della macchina" }
        Scrivi "Software del CLIENTE copiato. Avvio: TERS Industry\AVVIA-CLIENTE.bat"
        Scrivi "Il cliente si collega al server $server"
    } else {
        Copy-Item (Join-Path $B "ters-industry-technician.exe") (Join-Path $prog "ters-industry-technician.exe") -Force
        CopiaLicenza $licenza
        $modelli = Join-Path $B "modelli-traduzione"
        $destModelli = Join-Path $prog "modelli-traduzione"
        if (Test-Path (Join-Path $modelli "PACCHETTO.sha256")) {
            if (Test-Path $destModelli) { Remove-Item -Recurse -Force $destModelli }
            Copy-Item $modelli $destModelli -Recurse -Force
        } else {
            Scrivi "Modelli di traduzione assenti: la chat resta nella lingua originale."
        }
        ScriviAvvioTecnico $prog $server
        foreach ($f in "ters-industry-technician.exe", "ters-industry-tecnico.cfg", "AVVIA-TECNICO.bat", "licenza\server.der", "licenza\radice.anchor", "licenza\revoche.crl") {
            if (-not (Test-Path (Join-Path $prog $f))) { throw "manca $f sulla chiavetta del tecnico" }
        }
        if (Test-Path (Join-Path $prog "ters-industry-server.exe")) { throw "il centralino non deve stare sulla chiavetta del tecnico" }
        if (Test-Path (Join-Path $prog "licenza\server.key")) { throw "la chiave del centralino non deve stare sulla chiavetta" }
        if (-not (Test-Path (Join-Path $radice "TERS-INDUSTRY-SIM\technician.cert"))) { throw "manca la licenza del tecnico" }
        Scrivi "Software del TECNICO copiato. Avvio: TERS Industry\AVVIA-TECNICO.bat"
        Scrivi "Il tecnico si collega al server $server"
    }
}

function Configura([string]$radice, [string]$ruolo) {
    Assicura-CaELicenzaServer
    ProgrammaChiave $radice $ruolo
    InstallaSoftware $radice $ruolo
}

function Scegli-E-Formatta([string]$ruolo, [string[]]$escludiLettere) {
    $nomeRuolo = if ($ruolo -eq "cliente") { "CLIENTE" } else { "TECNICO" }
    while ($true) {
        $c = @()
        foreach ($x in @(ElencoChiavette)) {
            if ($escludiLettere -contains $x.Lettera) { continue }
            $c += $x
        }
        if ($c.Count -eq 0) {
            Read-Host "Nessuna chiavetta USB libera trovata. Inserisci la chiavetta $nomeRuolo e premi Invio (Ctrl+C per uscire)" | Out-Null
            continue
        }
        Write-Host ""
        Write-Host "Chiavette USB trovate (i dischi interni non sono mai mostrati):"
        for ($i = 0; $i -lt $c.Count; $i++) {
            $x = $c[$i]
            Write-Host ("  {0}) {1}:  {2} GB  etichetta '{3}'  ({4}, disco {5})" -f ($i + 1), [string]$x.Lettera, [string]$x.GB, [string]$x.Etichetta, [string]$x.Modello, [string]$x.Disco)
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

        $etichetta = if ($ruolo -eq "cliente") { "TERSCLNT" } else { "TERSTECH" }
        Scrivi ("Formatto {0}: ({1} GB, disco {2}) come exFAT '{3}'" -f $scelta.Lettera, $scelta.GB, $scelta.Disco, $etichetta)
        Format-Volume -DriveLetter $scelta.Lettera -FileSystem exFAT -NewFileSystemLabel $etichetta -Force -Confirm:$false | Out-Null
        Scrivi "Formattazione completata."
        try {
            Configura ("{0}:\" -f $scelta.Lettera) $ruolo
            Write-Host ""
            Write-Host "Chiavetta $nomeRuolo pronta su $($scelta.Lettera):\"
            if ($ruolo -eq "cliente") {
                Write-Host "Avvio: $($scelta.Lettera):\TERS Industry\AVVIA-CLIENTE.bat"
            } else {
                Write-Host "Avvio: $($scelta.Lettera):\TERS Industry\AVVIA-TECNICO.bat"
            }
            return $scelta.Lettera
        } catch {
            Scrivi "ERRORE: $_"
        }
    }
}

foreach ($exe in "ters-industry-ca-tool.exe", "ters-industry-client.exe", "ters-industry-technician.exe", "ters-industry-server.exe", "ters-industry-servizio.exe", "ters-industry-rete.exe", "ters-industry-aiuto.exe", "ters-industry-aiuto-winlogon.exe", "installa-servizio-cliente.ps1", "INSTALLA-SERVIZIO.bat", "TOGLI-SERVIZIO.bat") {
    if (-not (Test-Path (Join-Path $B $exe))) { throw "manca $exe nella cartella $B" }
}

if ($SoloElenco) {
    $c = @(ElencoChiavette)
    if ($c.Count -eq 0) { Write-Host "Nessuna chiavetta USB trovata." } else { $c | Format-Table -AutoSize | Out-String | Write-Host }
    exit 0
}

if ($CartellaProva) {
    if (-not $Ruolo -or $Ruolo -eq "entrambe") { throw "con -CartellaProva serve -Ruolo cliente|tecnico" }
    Scrivi "== Prova senza chiavetta: configuro la cartella $CartellaProva come $Ruolo"
    New-Item -ItemType Directory -Force $CartellaProva | Out-Null
    Configura $CartellaProva $Ruolo
    exit 0
}

if (-not $Ruolo) { throw "Avvia PREPARA-CHIAVETTE.bat nella cartella del pacchetto." }

$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) { throw "serve l'amministratore per formattare: avvia il file .bat (lo chiede da solo)" }

if ($Ruolo -eq "entrambe") {
    Scrivi "== TERS Industry: preparazione delle due chiavette (solo sviluppo)"
    Write-Host "Servono DUE chiavette USB che si possono cancellare."
    Write-Host "Prima la chiavetta del TECNICO, poi quella del CLIENTE."
    Write-Host "Il server resta sul PC: sulle chiavette vanno chiave, programma e avvio."
    Write-Host ""
    $letteraTecnico = @(Scegli-E-Formatta "tecnico" @()) | Select-Object -Last 1
    Write-Host ""
    Write-Host "Togli la chiavetta del tecnico se vuoi, poi inserisci quella del cliente."
    $null = Scegli-E-Formatta "cliente" @($letteraTecnico)
    Write-Host ""
    Write-Host "Le due chiavette sono pronte."
    Write-Host "1. Sul PC del tecnico: AVVIA-SERVER.bat"
    Write-Host "2. Chiavetta del tecnico: TERS Industry\AVVIA-TECNICO.bat"
    Write-Host "3. Chiavetta del cliente: TERS Industry\AVVIA-CLIENTE.bat"
    Write-Host "Le finestre attuali non chiedono PIN."
    Write-Host "Registro: $Registro"
    exit 0
}

$nomeRuolo = if ($Ruolo -eq "cliente") { "CLIENTE" } else { "TECNICO" }
Scrivi "== TERS Industry: configurazione completa chiavetta $nomeRuolo (solo sviluppo)"
Write-Host "La chiavetta riceve licenza, programmi e file di avvio."
Write-Host "Il centralino resta sul PC del tecnico."

while ($true) {
    $null = Scegli-E-Formatta $Ruolo @()
    Write-Host ""
    $ancora = Read-Host "Configurare un'altra chiavetta $nomeRuolo? (S/N)"
    if ($ancora.ToUpper() -ne "S") { break }
}
Write-Host ""
Write-Host "Registro: $Registro"
