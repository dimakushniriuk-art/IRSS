# TERS Industry - programma una chiavetta USB come chiave SIMULATA del cliente o del tecnico.
# SOLO SVILUPPO: sulla chiavetta la chiave privata è un file copiabile (non è una YubiKey).
#
# Si avvia con programma-chiavetta-cliente.bat o programma-chiavetta-tecnico.bat.
# Cosa fa, in ordine:
#   1. mostra SOLO le chiavette USB (mai i dischi interni o quello di Windows);
#   2. chiede quale formattare e, per conferma, di riscrivere la lettera;
#   3. formatta (exFAT, formattazione rapida);
#   4. chiede se è la chiave del CLIENTE o del TECNICO;
#   5. crea la chiave sulla chiavetta e il certificato firmato dalla CA di sviluppo;
#   6. controlla il risultato e scrive tutto nel registro.
# La CA di sviluppo e il registro stanno in %USERPROFILE%\TERS-Industry-prova (la stessa
# cartella usata da prova-windows.ps1).
#
# Prove senza formattare nulla:
#   -SoloElenco                 mostra le chiavette trovate ed esce
#   -CartellaProva DIR -Ruolo cliente|tecnico
#                               programma una cartella al posto della chiavetta
param(
    [ValidateSet("", "cliente", "tecnico")]
    [string]$Ruolo = "",
    [switch]$SoloElenco,
    [string]$CartellaProva = ""
)
$ErrorActionPreference = "Stop"
$B = $PSScriptRoot
$D = Join-Path $env:USERPROFILE "TERS-Industry-prova"
New-Item -ItemType Directory -Force $D | Out-Null
$Registro = Join-Path $D "registro-chiavette.log"
$pinScript = Join-Path $PSScriptRoot "pin-prova.ps1"
if (-not (Test-Path -LiteralPath $pinScript)) { throw "manca pin-prova.ps1 nella cartella dello script" }
. $pinScript
# Dimensione massima accettata: evita di toccare dischi esterni grandi (backup).
$MaxGB = 256

function Scrivi([string]$testo) {
    $riga = "{0:yyyy-MM-dd HH:mm:ss}  {1}" -f (Get-Date), $testo
    Add-Content -Path $Registro -Value $riga -Encoding UTF8
    Write-Host $testo
}

function Esegui([string]$exe, [string[]]$argomenti) {
    $ErrorActionPreference = "Continue"
    $out = & (Join-Path $B $exe) @argomenti 2>&1 | Out-String
    $codice = $LASTEXITCODE
    $ErrorActionPreference = "Stop"
    # Nel registro solo l'esito del comando, mai chiavi o PIN.
    Scrivi ("  {0} {1}: codice {2}" -f $exe, $argomenti[0], $codice)
    if ($codice -ne 0) { throw "$exe $($argomenti[0]) non riuscito:`n$out" }
    return $out
}

# Solo volumi con lettera su dischi USB che non sono di sistema né di avvio.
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

function Chiedi-Ruolo([string]$predefinito) {
    while ($true) {
        $suggerito = if ($predefinito -eq "cliente") { "C" } elseif ($predefinito -eq "tecnico") { "T" } else { "" }
        $r = Read-Host "Questa chiavetta è del CLIENTE (C) o del TECNICO (T)? [$suggerito]"
        if (-not $r) { $r = $suggerito }
        switch ($r.ToUpper()) {
            "C" { return "cliente" }
            "T" { return "tecnico" }
        }
        Write-Host "Rispondi C oppure T."
    }
}

function Programma([string]$radice, [string]$ruolo) {
    if (-not (Test-Path (Join-Path $D "ca\radice.anchor"))) {
        Scrivi "Creo la CA di sviluppo in $D\ca"
        Esegui "ters-industry-ca-tool.exe" @("init", "--ca", (Join-Path $D "ca"), "--dev") | Out-Null
    }
    $ca = Join-Path $D "ca"
    if ($ruolo -eq "cliente") {
        $pin = Get-PinProva -Cartella $D -Ruolo cliente
        Esegui "ters-industry-ca-tool.exe" @("prepara-chiavetta", "--usb", $radice, "--seriale", "SIM-0001", "--pin", $pin) | Out-Null
        Esegui "ters-industry-ca-tool.exe" @("emetti-macchina", "--ca", $ca, "--usb", $radice, "--pin", $pin, "--macchina", "MAC-0001", "--cliente", "Cliente Prova") | Out-Null
        # Controllo: la chiavetta genera un codice di assistenza firmato.
        $qr = Esegui "ters-industry-client.exe" @("qr", "--usb", $radice, "--pin", $pin)
        if ($qr -notmatch "IRSS1-") { throw "controllo non riuscito: nessun codice generato" }
        Scrivi "Chiave del CLIENTE pronta (macchina MAC-0001). Controllo: codice di assistenza generato."
        Write-Host "PIN di prova del cliente generato e salvato solo in locale."
    } else {
        $pin = Get-PinProva -Cartella $D -Ruolo tecnico
        Esegui "ters-industry-ca-tool.exe" @("prepara-chiavetta", "--usb", $radice, "--seriale", "SIM-T1", "--pin", $pin) | Out-Null
        Esegui "ters-industry-ca-tool.exe" @("emetti-tecnico", "--ca", $ca, "--usb", $radice, "--pin", $pin, "--nome", "Mario Rossi", "--ruolo", "Tecnico TERS Industry", "--clienti", "Cliente Prova") | Out-Null
        if (-not (Test-Path (Join-Path $radice "TERS-INDUSTRY-SIM\technician.cert"))) { throw "controllo non riuscito: certificato del tecnico mancante" }
        Scrivi "Chiave del TECNICO pronta (Mario Rossi). Controllo: certificato presente."
        Write-Host "PIN di prova del tecnico generato e salvato solo in locale."
    }
    # Elenco di revoca aggiornato per le prove.
    Esegui "ters-industry-ca-tool.exe" @("revoca", "--ca", $ca) | Out-Null
}

foreach ($exe in "ters-industry-ca-tool.exe", "ters-industry-client.exe") {
    if (-not (Test-Path (Join-Path $B $exe))) { throw "manca $exe nella cartella $B" }
}

if ($SoloElenco) {
    $c = Chiavette
    if ($c.Count -eq 0) { Write-Host "Nessuna chiavetta USB trovata." } else { $c | Format-Table -AutoSize | Out-String | Write-Host }
    exit 0
}

if ($CartellaProva) {
    if (-not $Ruolo) { throw "con -CartellaProva serve -Ruolo cliente|tecnico" }
    Scrivi "== Prova senza chiavetta: programmo la cartella $CartellaProva come $Ruolo"
    New-Item -ItemType Directory -Force $CartellaProva | Out-Null
    Programma $CartellaProva $Ruolo
    exit 0
}

$admin = ([Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()).IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
if (-not $admin) { throw "serve l'amministratore per formattare: avvia il file .bat (lo chiede da solo)" }

Scrivi "== TERS Industry: programmazione di una chiavetta USB (chiave simulata, solo sviluppo)"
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
    $n = Read-Host "Numero della chiavetta da programmare"
    $idx = 0
    if (-not [int]::TryParse($n, [ref]$idx) -or $idx -lt 1 -or $idx -gt $c.Count) { Write-Host "Numero non valido."; continue }
    $scelta = $c[$idx - 1]
    if ($scelta.GB -gt $MaxGB) { Write-Host "Più grande di $MaxGB GB: non sembra una chiavetta, la salto per sicurezza."; continue }

    Write-Host ""
    Write-Host ("ATTENZIONE: tutti i dati su {0}: ({1} GB, '{2}') saranno CANCELLATI." -f $scelta.Lettera, $scelta.GB, $scelta.Etichetta) -ForegroundColor Yellow
    $conferma = Read-Host "Per confermare riscrivi la lettera dell'unità (es. $($scelta.Lettera)), altro per annullare"
    if ($conferma.Trim().TrimEnd(':').ToUpper() -ne $scelta.Lettera.ToUpper()) { Scrivi "Annullato: nessuna modifica."; continue }
    if (-not (Stesso-Disco $scelta)) { Scrivi "Annullato: la lettera non e' piu' la stessa chiavetta USB."; continue }

    $ruolo = Chiedi-Ruolo $Ruolo
    $etichetta = if ($ruolo -eq "cliente") { "TERSCLNT" } else { "TERSTECH" }
    Scrivi ("Formatto {0}: ({1} GB, disco {2}, '{3}') come exFAT '{4}'" -f $scelta.Lettera, $scelta.GB, $scelta.Disco, $scelta.Modello, $etichetta)
    Format-Volume -DriveLetter $scelta.Lettera -FileSystem exFAT -NewFileSystemLabel $etichetta -Force -Confirm:$false | Out-Null
    Scrivi "Formattazione completata."
    try {
        Programma ("{0}:\" -f $scelta.Lettera) $ruolo
    } catch {
        Scrivi "ERRORE: $_"
    }
    Write-Host ""
    $ancora = Read-Host "Programmare un'altra chiavetta? (S/N)"
    if ($ancora.ToUpper() -ne "S") { break }
}
Write-Host ""
Write-Host "Registro: $Registro"
Write-Host "Per la prova: powershell -ExecutionPolicy Bypass -File .\prova-windows.ps1 -ChiaveCliente E:\ -ChiaveTecnico F:\ (con le tue lettere)"
