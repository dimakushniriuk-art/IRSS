# TERS Industry - aggiorna i programmi del pacchetto Windows sul PC e sulle chiavette.
# SOLO SVILUPPO. Non formatta. Non cancella TERS-INDUSTRY-SIM (chiave, PIN, certificato).
# Le chiavette preparate con il nome vecchio (IRSS) non si convertono: va rilanciato
# PREPARA-CHIAVETTE.bat. Questo script non le cancella e non le tocca.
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
    foreach ($nome in "ters-industry-server", "ters-industry-client", "ters-industry-technician", "ters-industry-ca-tool") {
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
    $macchina = Test-Path (Join-Path $radice "TERS-INDUSTRY-SIM\machine.cert")
    $tecnico = Test-Path (Join-Path $radice "TERS-INDUSTRY-SIM\technician.cert")
    if ($macchina -and $tecnico) { return "ambigua" }
    if ($macchina) { return "cliente" }
    if ($tecnico) { return "tecnico" }
    return ""
}

function ChiavettaNomeVecchio([string]$radice) {
    if (Test-Path (Join-Path $radice "IRSS-SIM")) { return $true }
    if (Test-Path (Join-Path $radice "IRSS")) { return $true }
    $marker = Join-Path $radice "IRSS-SIM\key.cbor"
    return (Test-Path $marker)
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

function AggiornaSoftware([string]$sorgente, [string]$installazione, [string]$radice, [string]$ruolo, [string]$server) {
    $prog = Join-Path $radice "TERS Industry"
    New-Item -ItemType Directory -Force $prog | Out-Null
    $chiavePrima = Get-ChildItem -LiteralPath (Join-Path $radice "TERS-INDUSTRY-SIM") -File -ErrorAction SilentlyContinue |
        Sort-Object Name |
        ForEach-Object { $_.Name + ":" + $_.Length + ":" + $_.LastWriteTimeUtc.Ticks }
    if ($ruolo -eq "cliente") {
        CopiaFile (Join-Path $sorgente "ters-industry-client.exe") (Join-Path $prog "ters-industry-client.exe")
        CopiaLicenza $installazione (Join-Path $prog "licenza")
        ScriviAvvioCliente $prog $server
        foreach ($f in "ters-industry-servizio.exe", "ters-industry-rete.exe", "ters-industry-aiuto.exe", "ters-industry-aiuto-winlogon.exe", "installa-servizio-cliente.ps1") {
            CopiaFile (Join-Path $sorgente $f) (Join-Path $prog "servizio\$f")
        }
        foreach ($f in "INSTALLA-SERVIZIO.bat", "TOGLI-SERVIZIO.bat") {
            CopiaFile (Join-Path $sorgente $f) (Join-Path $prog $f)
        }
        foreach ($f in "INSTALLA-SERVIZIO.bat", "servizio\ters-industry-servizio.exe", "ters-industry-client.exe", "ters-industry-cliente.cfg", "AVVIA-CLIENTE.bat") {
            if (-not (Test-Path (Join-Path $prog $f))) { throw "manca $f sulla chiavetta del cliente" }
        }
        if (-not (Test-Path (Join-Path $radice "TERS-INDUSTRY-SIM\machine.cert"))) { throw "la licenza della macchina e' sparita" }
        Scrivi "Chiavetta CLIENTE aggiornata. Avvio: TERS Industry\AVVIA-CLIENTE.bat"
        Scrivi "Se sul PC del cliente c'e' il servizio, avvia li' TERS Industry\INSTALLA-SERVIZIO.bat: aggiorna anche quello."
    } else {
        CopiaFile (Join-Path $sorgente "ters-industry-technician.exe") (Join-Path $prog "ters-industry-technician.exe")
        CopiaLicenza $installazione (Join-Path $prog "licenza")
        $modelli = Join-Path $sorgente "modelli-traduzione"
        $destModelli = Join-Path $prog "modelli-traduzione"
        if (Test-Path (Join-Path $modelli "PACCHETTO.sha256")) {
            if (Test-Path $destModelli) { Remove-Item -Recurse -Force $destModelli }
            Copy-Item $modelli $destModelli -Recurse -Force
        } else {
            Scrivi "Modelli di traduzione assenti: la chat resta nella lingua originale."
        }
        ScriviAvvioTecnico $prog $server
        foreach ($f in "ters-industry-technician.exe", "ters-industry-tecnico.cfg", "AVVIA-TECNICO.bat") {
            if (-not (Test-Path (Join-Path $prog $f))) { throw "manca $f sulla chiavetta del tecnico" }
        }
        if (Test-Path (Join-Path $prog "ters-industry-server.exe")) { throw "il centralino non deve stare sulla chiavetta del tecnico" }
        if (-not (Test-Path (Join-Path $radice "TERS-INDUSTRY-SIM\technician.cert"))) { throw "la licenza del tecnico e' sparita" }
        Scrivi "Chiavetta TECNICO aggiornata. Avvio: TERS Industry\AVVIA-TECNICO.bat"
    }
    $chiaveDopo = Get-ChildItem -LiteralPath (Join-Path $radice "TERS-INDUSTRY-SIM") -File -ErrorAction SilentlyContinue |
        Sort-Object Name |
        ForEach-Object { $_.Name + ":" + $_.Length + ":" + $_.LastWriteTimeUtc.Ticks }
    if (($chiavePrima -join "|") -ne ($chiaveDopo -join "|")) {
        throw "TERS-INDUSTRY-SIM e' cambiata: l'aggiornamento si ferma"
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
        "ters-industry-server.exe", "ters-industry-client.exe", "ters-industry-technician.exe", "ters-industry-ca-tool.exe",
        "ters-industry-servizio.exe", "ters-industry-rete.exe", "ters-industry-aiuto.exe", "ters-industry-aiuto-winlogon.exe",
        "configura-chiavetta.ps1", "aggiorna.ps1", "pin-prova.ps1",
        "AVVIA-SERVER.bat", "PREPARA-CHIAVETTE.bat", "AGGIORNA.bat", "installa-server.ps1", "LEGGIMI.txt",
        "installa-servizio-cliente.ps1", "INSTALLA-SERVIZIO.bat", "TOGLI-SERVIZIO.bat"
    )) {
        $da = Join-Path $sorgente $nome
        if (-not (Test-Path $da)) { throw "nel pacchetto nuovo manca $nome" }
        CopiaFile $da (Join-Path $installazione $nome)
    }
    $modelli = Join-Path $sorgente "modelli-traduzione"
    $destModelli = Join-Path $installazione "modelli-traduzione"
    if (Test-Path (Join-Path $modelli "PACCHETTO.sha256")) {
        if (Test-Path $destModelli) { Remove-Item -Recurse -Force $destModelli }
        Copy-Item $modelli $destModelli -Recurse -Force
    } else {
        Scrivi "Modelli di traduzione assenti: la chat resta nella lingua originale."
    }
    foreach ($nome in "ca", "dati", "server.der", "server.key", "ters-industry-server.cfg") {
        $p = Join-Path $installazione $nome
        if (Test-Path $p) { Scrivi "Lascio $nome com'era." }
    }
}

foreach ($nome in "ters-industry-server.exe", "ters-industry-client.exe", "ters-industry-technician.exe", "ters-industry-ca-tool.exe", "ters-industry-servizio.exe", "ters-industry-rete.exe", "ters-industry-aiuto.exe", "ters-industry-aiuto-winlogon.exe", "AGGIORNA.bat", "aggiorna.ps1", "pin-prova.ps1", "installa-servizio-cliente.ps1", "INSTALLA-SERVIZIO.bat", "TOGLI-SERVIZIO.bat") {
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

Write-Host "TERS Industry - aggiorna PC e chiavette (solo sviluppo)"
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

Scrivi "== TERS Industry: aggiornamento PC e chiavette"
Scrivi "Pacchetto nuovo: $Nuovo"
Scrivi "Cartella del PC: $Installazione"
Write-Host ""
Write-Host "Chiudo server, cliente e tecnico se sono aperti."
Write-Host "Poi aggiorno il PC e le chiavette TERS Industry gia' inserite."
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
    if (ChiavettaNomeVecchio $radice) {
        Scrivi ("Salto {0}: chiavetta con il nome vecchio. Non la converto e non cancello nulla. Preparala di nuovo con PREPARA-CHIAVETTE.bat." -f $x.Lettera)
        continue
    }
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
    Write-Host "Nessuna chiavetta TERS Industry inserita. Il PC e' aggiornato."
    Write-Host "Inserisci le chiavette e riavvia AGGIORNA.bat per aggiornarle."
} else {
    if (-not $viste.ContainsKey("tecnico")) { Write-Host "Chiavetta del tecnico non trovata. Inseriscila e riavvia AGGIORNA.bat." }
    if (-not $viste.ContainsKey("cliente")) { Write-Host "Chiavetta del cliente non trovata. Inseriscila e riavvia AGGIORNA.bat." }
    Write-Host "Chiavette aggiornate: $trovate. Le chiavi non sono state toccate."
}
Write-Host ""
Write-Host "Poi: AVVIA-SERVER.bat sul PC, TERS Industry\AVVIA-TECNICO.bat e TERS Industry\AVVIA-CLIENTE.bat."
Write-Host "Registro: $Registro"
