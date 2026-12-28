# IRSS - aggiorna i programmi del pacchetto Windows sul PC e sulle chiavette.
# SOLO SVILUPPO. Non formatta. Non cancella IRSS-SIM (chiave, PIN, certificato).
#
# Si avvia con AGGIORNA.bat dalla cartella del pacchetto nuovo.
# Sul PC sostituisce programmi, script e modelli. Lascia CA, dati, server.der e server.key.
# Sulle chiavette gia' preparate sostituisce programma, avvio, file di fiducia e modelli.
#
# Prove senza chiavetta:
#   -CartellaInstallazione DIR -CartellaCliente DIR -CartellaTecnico DIR
param(
    [string]$CartellaInstallazione = "",
    [string]$CartellaCliente = "",
    [string]$CartellaTecnico = ""
)
$ErrorActionPreference = "Stop"
if ([string]::IsNullOrWhiteSpace($PSScriptRoot)) {
    Write-Host "Non incollare questo file in PowerShell."
    Write-Host "Chiudi questa finestra, apri la cartella del pacchetto nuovo e avvia AGGIORNA.bat."
    exit 1
}

$Nuovo = $PSScriptRoot
$Porta = 4433
$MaxGB = 256
$Prova = -not [string]::IsNullOrWhiteSpace($CartellaInstallazione)

function ScriviUtf8SenzaBom([string]$percorso, [string]$testo) {
    $utf8 = New-Object System.Text.UTF8Encoding $false
    [System.IO.File]::WriteAllText($percorso, $testo, $utf8)
}

$Registro = $null
function Scrivi([string]$testo) {
    Write-Host $testo
    if ($Registro) {
        $riga = "{0:yyyy-MM-dd HH:mm:ss}  {1}" -f (Get-Date), $testo
        Add-Content -Path $Registro -Value $riga -Encoding UTF8
    }
}

function StessoPercorso([string]$a, [string]$b) {
    $na = [System.IO.Path]::GetFullPath($a).TrimEnd('\')
    $nb = [System.IO.Path]::GetFullPath($b).TrimEnd('\')
    return $na.Equals($nb, [System.StringComparison]::OrdinalIgnoreCase)
}

function ChiudiProgrammi {
    foreach ($nome in "irss-server", "irss-ui-client", "irss-ui-tech", "irss-ca-tool") {
        Get-Process $nome -ErrorAction SilentlyContinue | Stop-Process -Force -ErrorAction SilentlyContinue
    }
    Start-Sleep -Milliseconds 400
}

function CopiaFile([string]$da, [string]$a) {
    $cartella = Split-Path -Parent $a
    if ($cartella -and -not (Test-Path $cartella)) {
        New-Item -ItemType Directory -Force $cartella | Out-Null
    }
    try {
        Copy-Item -LiteralPath $da -Destination $a -Force
    } catch {
        ChiudiProgrammi
        Copy-Item -LiteralPath $da -Destination $a -Force
    }
}

function IndirizzoServer([string]$installazione) {
    $salvato = Join-Path $installazione "indirizzo-server.txt"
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
    if (Test-Path $salvato) {
        $vecchio = (Get-Content -LiteralPath $salvato -Raw -ErrorAction SilentlyContinue)
        if ($vecchio) { return $vecchio.Trim() }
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
                Lettera = [string]$p.DriveLetter
                GB      = [math]::Round($disco.Size / 1GB, 1)
            }
        }
    }
    return ,$elenco
}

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

function RuoloChiavetta([string]$radice) {
    $macchina = Test-Path (Join-Path $radice "IRSS-SIM\machine.cert")
    $tecnico = Test-Path (Join-Path $radice "IRSS-SIM\technician.cert")
    if ($macchina -and $tecnico) { return "ambigua" }
    if ($macchina) { return "cliente" }
    if ($tecnico) { return "tecnico" }
    return ""
}

function CopiaLicenza([string]$installazione, [string]$destLicenza) {
    $anchor = Join-Path $installazione "ca\radice.anchor"
    $revoche = Join-Path $installazione "ca\revoche.crl"
    $cert = Join-Path $installazione "server.der"
    if (-not ((Test-Path $anchor) -and (Test-Path $revoche) -and (Test-Path $cert))) {
        Scrivi "File di fiducia del centralino non trovati sul PC: lascio quelli gia' sulla chiavetta."
        return
    }
    New-Item -ItemType Directory -Force $destLicenza | Out-Null
    CopiaFile $anchor (Join-Path $destLicenza "radice.anchor")
    CopiaFile $revoche (Join-Path $destLicenza "revoche.crl")
    CopiaFile $cert (Join-Path $destLicenza "server.der")
    $chiave = Join-Path $destLicenza "server.key"
    if (Test-Path $chiave) { throw "la chiave del centralino non deve stare sulla chiavetta" }
}

function ScriviAvvioCliente([string]$prog, [string]$server) {
    $cfg = @"
# Chiavetta cliente IRSS (solo sviluppo)
server = $server
cert-server = licenza\server.der
radice = licenza\radice.anchor
revoche = licenza\revoche.crl
"@
    ScriviUtf8SenzaBom (Join-Path $prog "irss-cliente.cfg") $cfg
    $bat = @"
@echo off
rem IRSS - avvio del programma del cliente dalla chiavetta (solo sviluppo).
cd /d "%~dp0"
if not exist "%~dp0irss-ui-client.exe" ( echo Manca irss-ui-client.exe & pause & exit /b 1 )
if not exist "%~dp0licenza\server.der" ( echo Manca la licenza del centralino & pause & exit /b 1 )
echo Avvio del programma del cliente. PIN di prova: 123456
start "IRSS-cliente" /D "%~dp0" "%~dp0irss-ui-client.exe"
"@
    Set-Content -Path (Join-Path $prog "AVVIA-CLIENTE.bat") -Value $bat -Encoding ASCII
    $chiudi = @"
@echo off
taskkill /IM irss-ui-client.exe /F >nul 2>&1
echo Programma del cliente chiuso.
pause
"@
    Set-Content -Path (Join-Path $prog "CHIUDI.bat") -Value $chiudi -Encoding ASCII
}

function ScriviAvvioTecnico([string]$prog, [string]$server) {
    $cfg = @"
# Chiavetta tecnico IRSS (solo sviluppo)
server = $server
cert-server = licenza\server.der
radice = licenza\radice.anchor
revoche = licenza\revoche.crl
modelli = modelli-traduzione
lingua = it
"@
    ScriviUtf8SenzaBom (Join-Path $prog "irss-tecnico.cfg") $cfg
    $bat = @"
@echo off
rem IRSS - avvia il programma del tecnico dalla chiavetta (solo sviluppo).
rem Il centralino deve essere gia' acceso sul PC del tecnico (AVVIA-SERVER.bat).
cd /d "%~dp0"
if not exist "%~dp0irss-ui-tech.exe" ( echo Manca irss-ui-tech.exe & pause & exit /b 1 )
if not exist "%~dp0licenza\server.der" ( echo Manca la licenza del centralino & pause & exit /b 1 )
echo Avvio del programma del tecnico. PIN di prova: 222222
echo Il server deve essere acceso sul PC del tecnico.
start "IRSS-tecnico" /D "%~dp0" "%~dp0irss-ui-tech.exe"
"@
    Set-Content -Path (Join-Path $prog "AVVIA-TECNICO.bat") -Value $bat -Encoding ASCII
    $chiudi = @"
@echo off
taskkill /IM irss-ui-tech.exe /F >nul 2>&1
echo Programma del tecnico chiuso.
pause
"@
    Set-Content -Path (Join-Path $prog "CHIUDI.bat") -Value $chiudi -Encoding ASCII
}

function AggiornaSoftware([string]$sorgente, [string]$installazione, [string]$radice, [string]$ruolo, [string]$server) {
    $prog = Join-Path $radice "IRSS"
    New-Item -ItemType Directory -Force $prog | Out-Null
    $chiavePrima = Get-ChildItem -LiteralPath (Join-Path $radice "IRSS-SIM") -File -ErrorAction SilentlyContinue |
        Sort-Object Name |
        ForEach-Object { $_.Name + ":" + $_.Length + ":" + $_.LastWriteTimeUtc.Ticks }
    if ($ruolo -eq "cliente") {
        CopiaFile (Join-Path $sorgente "irss-ui-client.exe") (Join-Path $prog "irss-ui-client.exe")
        CopiaLicenza $installazione (Join-Path $prog "licenza")
        ScriviAvvioCliente $prog $server
        foreach ($f in "irss-ui-client.exe", "irss-cliente.cfg", "AVVIA-CLIENTE.bat") {
            if (-not (Test-Path (Join-Path $prog $f))) { throw "manca $f sulla chiavetta del cliente" }
        }
        if (-not (Test-Path (Join-Path $radice "IRSS-SIM\machine.cert"))) { throw "la licenza della macchina e' sparita" }
        Scrivi "Chiavetta CLIENTE aggiornata. Avvio: IRSS\AVVIA-CLIENTE.bat"
    } else {
        CopiaFile (Join-Path $sorgente "irss-ui-tech.exe") (Join-Path $prog "irss-ui-tech.exe")
        CopiaLicenza $installazione (Join-Path $prog "licenza")
        $modelli = Join-Path $sorgente "modelli-traduzione"
        if (-not (Test-Path (Join-Path $modelli "PACCHETTO.sha256"))) {
            throw "manca modelli-traduzione nel pacchetto nuovo"
        }
        $destModelli = Join-Path $prog "modelli-traduzione"
        if (Test-Path $destModelli) { Remove-Item -Recurse -Force $destModelli }
        Copy-Item $modelli $destModelli -Recurse -Force
        ScriviAvvioTecnico $prog $server
        foreach ($f in "irss-ui-tech.exe", "irss-tecnico.cfg", "AVVIA-TECNICO.bat", "modelli-traduzione\PACCHETTO.sha256") {
            if (-not (Test-Path (Join-Path $prog $f))) { throw "manca $f sulla chiavetta del tecnico" }
        }
        if (Test-Path (Join-Path $prog "irss-server.exe")) { throw "il centralino non deve stare sulla chiavetta del tecnico" }
        if (-not (Test-Path (Join-Path $radice "IRSS-SIM\technician.cert"))) { throw "la licenza del tecnico e' sparita" }
        Scrivi "Chiavetta TECNICO aggiornata. Avvio: IRSS\AVVIA-TECNICO.bat"
    }
    $chiaveDopo = Get-ChildItem -LiteralPath (Join-Path $radice "IRSS-SIM") -File -ErrorAction SilentlyContinue |
        Sort-Object Name |
        ForEach-Object { $_.Name + ":" + $_.Length + ":" + $_.LastWriteTimeUtc.Ticks }
    if (($chiavePrima -join "|") -ne ($chiaveDopo -join "|")) {
        throw "IRSS-SIM e' cambiata: l'aggiornamento si ferma"
    }
    Scrivi "Il programma si collega al server $server"
}

function AggiornaPc([string]$sorgente, [string]$installazione) {
    if (StessoPercorso $sorgente $installazione) {
        Scrivi "Il pacchetto nuovo e' gia' nella cartella del PC."
        return
    }
    Scrivi "Aggiorno i programmi in $installazione"
    foreach ($nome in @(
        "irss-server.exe", "irss-ui-client.exe", "irss-ui-tech.exe", "irss-ca-tool.exe",
        "configura-chiavetta.ps1", "aggiorna.ps1",
        "AVVIA-SERVER.bat", "PREPARA-CHIAVETTE.bat", "AGGIORNA.bat", "LEGGIMI.txt"
    )) {
        $da = Join-Path $sorgente $nome
        if (-not (Test-Path $da)) { throw "nel pacchetto nuovo manca $nome" }
        CopiaFile $da (Join-Path $installazione $nome)
    }
    $modelli = Join-Path $sorgente "modelli-traduzione"
    if (-not (Test-Path (Join-Path $modelli "PACCHETTO.sha256"))) {
        throw "nel pacchetto nuovo manca modelli-traduzione"
    }
    $destModelli = Join-Path $installazione "modelli-traduzione"
    if (Test-Path $destModelli) { Remove-Item -Recurse -Force $destModelli }
    Copy-Item $modelli $destModelli -Recurse -Force
    foreach ($nome in "ca", "dati", "server.der", "server.key", "irss-server.cfg") {
        $p = Join-Path $installazione $nome
        if (Test-Path $p) { Scrivi "Lascio $nome com'era." }
    }
}

foreach ($nome in "irss-server.exe", "irss-ui-client.exe", "irss-ui-tech.exe", "irss-ca-tool.exe", "AGGIORNA.bat", "aggiorna.ps1") {
    if (-not (Test-Path (Join-Path $Nuovo $nome))) { throw "manca $nome nella cartella del pacchetto nuovo: $Nuovo" }
}

if ($Prova) {
    if ([string]::IsNullOrWhiteSpace($CartellaCliente) -or [string]::IsNullOrWhiteSpace($CartellaTecnico)) {
        throw "con -CartellaInstallazione servono -CartellaCliente e -CartellaTecnico"
    }
    $Installazione = [System.IO.Path]::GetFullPath($CartellaInstallazione)
    New-Item -ItemType Directory -Force $Installazione | Out-Null
    $Registro = Join-Path $Installazione "registro-aggiornamento.log"
    Scrivi "== Prova senza chiavetta: aggiorno $Installazione"
    ChiudiProgrammi
    AggiornaPc $Nuovo $Installazione
    $server = IndirizzoServer $Installazione
    AggiornaSoftware $Nuovo $Installazione ([System.IO.Path]::GetFullPath($CartellaCliente)) "cliente" $server
    AggiornaSoftware $Nuovo $Installazione ([System.IO.Path]::GetFullPath($CartellaTecnico)) "tecnico" $server
    exit 0
}

Write-Host "IRSS - aggiorna PC e chiavette (solo sviluppo)"
Write-Host "Non formatta. Le chiavi gia' scritte sulle chiavette restano."
Write-Host ""
Write-Host "Cartella del pacchetto nuovo: $Nuovo"
Write-Host ""

$Installazione = $Nuovo
$haDati = (Test-Path (Join-Path $Nuovo "ca\radice.anchor")) -or (Test-Path (Join-Path $Nuovo "server.der"))
if (-not $haDati) {
    Write-Host "Questa cartella non ha ancora la CA del PC."
    Write-Host "Se il pacchetto vecchio e' in un'altra cartella, scrivi quel percorso."
    Write-Host "Invio = aggiorno questa cartella."
    $scelta = Read-Host "Cartella gia' usata sul PC"
    if (-not [string]::IsNullOrWhiteSpace($scelta)) {
        $Installazione = $scelta.Trim().Trim('"')
    }
}
if (-not (Test-Path $Installazione)) { throw "cartella del PC non trovata: $Installazione" }
$Installazione = [System.IO.Path]::GetFullPath($Installazione)
$Registro = Join-Path $Installazione "registro-aggiornamento.log"

Scrivi "== IRSS: aggiornamento PC e chiavette"
Scrivi "Pacchetto nuovo: $Nuovo"
Scrivi "Cartella del PC: $Installazione"
Write-Host ""
Write-Host "Chiudo server, cliente e tecnico se sono aperti."
Write-Host "Poi aggiorno il PC e le chiavette IRSS gia' inserite."
$ok = Read-Host "Invio per continuare, altro per annullare"
if (-not [string]::IsNullOrWhiteSpace($ok)) {
    Scrivi "Annullato: nessuna modifica."
    exit 0
}

ChiudiProgrammi
AggiornaPc $Nuovo $Installazione
$server = IndirizzoServer $Installazione

$trovate = 0
$viste = @{}
foreach ($x in @(ElencoChiavette)) {
    if ($x.GB -gt $MaxGB) { continue }
    $radice = "{0}:\" -f $x.Lettera
    $ruolo = RuoloChiavetta $radice
    if (-not $ruolo) { continue }
    if ($ruolo -eq "ambigua") {
        Scrivi ("Salto {0}: sulla chiavetta ci sono sia la licenza cliente sia quella tecnico." -f $x.Lettera)
        continue
    }
    Scrivi ("Aggiorno la chiavetta {0} ({1})" -f $x.Lettera, $ruolo.ToUpper())
    AggiornaSoftware $Nuovo $Installazione $radice $ruolo $server
    $trovate++
    $viste[$ruolo] = $true
}

Write-Host ""
if ($trovate -eq 0) {
    Write-Host "Nessuna chiavetta IRSS inserita. Il PC e' aggiornato."
    Write-Host "Inserisci le chiavette e riavvia AGGIORNA.bat per aggiornarle."
} else {
    if (-not $viste.ContainsKey("tecnico")) { Write-Host "Chiavetta del tecnico non trovata. Inseriscila e riavvia AGGIORNA.bat." }
    if (-not $viste.ContainsKey("cliente")) { Write-Host "Chiavetta del cliente non trovata. Inseriscila e riavvia AGGIORNA.bat." }
    Write-Host "Chiavette aggiornate: $trovate. Le chiavi non sono state toccate."
}
Write-Host ""
Write-Host "Poi: AVVIA-SERVER.bat sul PC, IRSS\AVVIA-TECNICO.bat e IRSS\AVVIA-CLIENTE.bat."
Write-Host "Registro: $Registro"
