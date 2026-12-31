# TERS Industry - prova di schermo e controllo su un solo PC Windows (solo sviluppo).
#
# Uso (nella cartella con gli .exe):
#   powershell -ExecutionPolicy Bypass -File .\prova-windows.ps1
#   powershell -ExecutionPolicy Bypass -File .\prova-windows.ps1 -ChiaveCliente E:\ -ChiaveTecnico F:\
#   powershell -ExecutionPolicy Bypass -File .\prova-windows.ps1 -FinestraTecnico
#   powershell -ExecutionPolicy Bypass -File .\prova-windows.ps1 -FinestraCliente
#   powershell -ExecutionPolicy Bypass -File .\prova-windows.ps1 -Telefono
#
# -FinestraTecnico: apre la finestra completa del tecnico (chiave, codice
# incollato con Ctrl+V, permessi, attesa) invece del comando «collega».
# -FinestraCliente: apre le finestre complete di cliente e tecnico: il cliente
# mostra il codice, «Copia codice» e «Consenti».
# Le finestre e i comandi attuali non chiedono PIN.
#
# -Telefono: come -FinestraCliente, più il video dal cellulare vero senza
# dominio: la pagina del telefono passa da un tunnel HTTPS temporaneo di
# Cloudflare (cloudflared, indirizzo *.trycloudflare.com con certificato
# valido); video e audio vanno diretti dal telefono a questo PC sulla rete
# Wi-Fi (porta UDP 3478). Il telefono deve essere sulla stessa rete Wi-Fi.
#
# Senza parametri le due "chiavi" sono cartelle in %USERPROFILE%\TERS-Industry-prova.
# Con le chiavette USB, togliendo quella del cliente la sessione si chiude.
param(
    [string]$ChiaveCliente = "",
    [string]$ChiaveTecnico = "",
    [switch]$FinestraTecnico,
    [switch]$FinestraCliente,
    [switch]$Telefono,
    [int]$PortaMedia = 3478
)
if ($Telefono) { $FinestraCliente = $true }
$ErrorActionPreference = "Stop"
$B = $PSScriptRoot
$D = Join-Path $env:USERPROFILE "TERS-Industry-prova"
New-Item -ItemType Directory -Force $D | Out-Null
Set-Location $D
if (-not $ChiaveCliente) { $ChiaveCliente = Join-Path $D "chiave-cliente" }
if (-not $ChiaveTecnico) { $ChiaveTecnico = Join-Path $D "chiave-tecnico" }
# Modelli di traduzione facoltativi (4-modelli-traduzione.bat): se ci sono,
# la chat del tecnico traduce.
$Modelli = Join-Path $D "modelli-traduzione"
$RigaModelli = @()
if (Test-Path $Modelli) { $RigaModelli = @("modelli = $Modelli") }
$Server = "127.0.0.1:4433"

function ScriviUtf8SenzaBom([string]$percorso, [string[]]$righe) {
    $utf8 = New-Object System.Text.UTF8Encoding $false
    [System.IO.File]::WriteAllLines($percorso, $righe, $utf8)
}

function Esegui([string]$exe, [string[]]$argomenti) {
    # I messaggi su stderr dei programmi non sono errori.
    $ErrorActionPreference = "Continue"
    & (Join-Path $B $exe) @argomenti
    if ($LASTEXITCODE -ne 0) { throw "$exe non riuscito (codice $LASTEXITCODE)" }
}
function Q([string]$s) { '"' + $s + '"' }

Write-Host "== TERS Industry: preparazione della prova in $D"
Get-Process ters-industry-server, ters-industry-client, ters-industry-technician -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 500

if (-not (Test-Path (Join-Path $D "ca\radice.anchor"))) {
    Esegui "ters-industry-ca-tool.exe" @("init", "--ca", "ca", "--dev")
}
# Elenco di revoca sempre fresco (vale 7 giorni).
Esegui "ters-industry-ca-tool.exe" @("revoca", "--ca", "ca")

$chiaveClienteCera = Test-Path (Join-Path $ChiaveCliente "TERS-INDUSTRY-SIM\machine.cert")
$chiaveTecnicoCera = Test-Path (Join-Path $ChiaveTecnico "TERS-INDUSTRY-SIM\technician.cert")
if (-not $chiaveClienteCera) {
    Esegui "ters-industry-ca-tool.exe" @("prepara-chiavetta", "--usb", $ChiaveCliente, "--seriale", "SIM-0001")
    Esegui "ters-industry-ca-tool.exe" @("emetti-macchina", "--ca", "ca", "--usb", $ChiaveCliente, "--macchina", "MAC-0001", "--cliente", "Cliente Prova")
}
if (-not $chiaveTecnicoCera) {
    Esegui "ters-industry-ca-tool.exe" @("prepara-chiavetta", "--usb", $ChiaveTecnico, "--seriale", "SIM-T1")
    Esegui "ters-industry-ca-tool.exe" @("emetti-tecnico", "--ca", "ca", "--usb", $ChiaveTecnico, "--nome", "Mario Rossi", "--ruolo", "Tecnico TERS Industry", "--clienti", "Cliente Prova")
}

$ExtraServer = @()
if ($Telefono) {
    Get-Process cloudflared -ErrorAction SilentlyContinue | Stop-Process -Force
    # Indirizzo di questo PC sulla rete Wi-Fi/LAN (quella con l'uscita verso Internet).
    $rotta = Get-NetRoute -DestinationPrefix "0.0.0.0/0" -ErrorAction SilentlyContinue |
        Sort-Object RouteMetric | Select-Object -First 1
    if (-not $rotta) { throw "nessuna rete: collega il PC al Wi-Fi" }
    $IpLan = (Get-NetIPAddress -AddressFamily IPv4 -InterfaceIndex $rotta.InterfaceIndex |
        Where-Object { $_.IPAddress -notlike "169.254.*" } | Select-Object -First 1).IPAddress
    if (-not $IpLan) { throw "indirizzo del PC sulla rete non trovato" }
    Write-Host "== Indirizzo di questo PC in rete: $IpLan (porta UDP $PortaMedia per video e audio)"

    # cloudflared: nel pacchetto, nel PATH oppure scaricato dal sito ufficiale (GitHub di Cloudflare).
    $Cf = Join-Path $B "cloudflared.exe"
    if (-not (Test-Path $Cf)) {
        $nelPath = Get-Command cloudflared -ErrorAction SilentlyContinue
        if ($nelPath) { $Cf = $nelPath.Source }
    }
    if (-not (Test-Path $Cf)) {
        $Cf = Join-Path $D "cloudflared.exe"
        if (-not (Test-Path $Cf)) {
            Write-Host "== Scarico cloudflared (Cloudflare, GitHub ufficiale)"
            [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
            Invoke-WebRequest -UseBasicParsing -OutFile $Cf `
                "https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-windows-amd64.exe"
        }
    }
    $CfLog = Join-Path $D "cloudflared.log"
    Remove-Item -ErrorAction SilentlyContinue $CfLog
    Write-Host "== Avvio del tunnel HTTPS temporaneo (finestra cloudflared)"
    Start-Process -FilePath $Cf -WorkingDirectory $D -WindowStyle Minimized -ArgumentList @(
        "tunnel", "--no-autoupdate", "--logfile", (Q $CfLog), "--url", "http://127.0.0.1:8443")
    $Pagina = $null
    for ($i = 0; $i -lt 60 -and -not $Pagina; $i++) {
        Start-Sleep -Milliseconds 500
        if (Test-Path $CfLog) {
            $t = [regex]::Match((Get-Content -Raw $CfLog), "https://[a-z0-9-]+\.trycloudflare\.com")
            if ($t.Success) { $Pagina = $t.Value }
        }
    }
    if (-not $Pagina) { throw "tunnel HTTPS non partito: vedi $CfLog" }
    Write-Host "== Pagina del telefono: $Pagina/t"
    $ExtraServer = @("--web", "127.0.0.1:8443", "--web-indirizzo", $Pagina,
        "--media", "0.0.0.0:$PortaMedia", "--media-pubblico", "${IpLan}:$PortaMedia")
}

Write-Host "== Avvio del centralino (finestra 1)"
Remove-Item -ErrorAction SilentlyContinue (Join-Path $D "server.der")
if ($Telefono) {
    # Con il tunnel serve l'indirizzo della pagina: il server parte senza finestra.
    Start-Process -FilePath (Join-Path $B "ters-industry-server.exe") -WorkingDirectory $D -ArgumentList (@(
        "avvia", "--ascolta", $Server, "--cert-server", "server.der",
        "--radice", (Q "ca\radice.anchor"), "--revoche", (Q "ca\revoche.crl"), "--dati", "dati") + $ExtraServer)
} else {
    ScriviUtf8SenzaBom (Join-Path $D "ters-industry-server.cfg") @(
        "# Scritto da prova-windows.ps1",
        "ascolta = $Server",
        "cert-server = server.der",
        "radice = ca\radice.anchor",
        "revoche = ca\revoche.crl",
        "dati = dati"
    )
    Start-Process -FilePath (Join-Path $B "ters-industry-server.exe") -WorkingDirectory $D -ArgumentList @(
        "finestra", "--config", (Q (Join-Path $D "ters-industry-server.cfg")))
}
for ($i = 0; $i -lt 50 -and -not (Test-Path (Join-Path $D "server.der")); $i++) { Start-Sleep -Milliseconds 200 }
if (-not (Test-Path (Join-Path $D "server.der"))) { throw "il centralino non è partito" }

Write-Host ""
Write-Host "SOLO LA PRIMA VOLTA: il server approva i PC. Nella finestra TERS Industry - Server scorri fino a"
Write-Host "«PC da approvare», confronta il codice con quello sul PC e premi «Approva» per cliente e tecnico."
if ($Telefono) { Write-Host "Per il telefono i PC devono essere già approvati: fai prima 7-prova-completa." }
Write-Host ""

if ($FinestraCliente) {
    ScriviUtf8SenzaBom (Join-Path $D "ters-industry-cliente.cfg") @(
        "# Scritto da prova-windows.ps1",
        "server = $Server",
        "cert-server = server.der",
        "radice = ca\radice.anchor",
        "revoche = ca\revoche.crl",
        "lingua-ui = it",
        "chiave = $ChiaveCliente"
    )
    ScriviUtf8SenzaBom (Join-Path $D "ters-industry-tecnico.cfg") (@(
        "# Scritto da prova-windows.ps1",
        "server = $Server",
        "cert-server = server.der",
        "radice = ca\radice.anchor",
        "revoche = ca\revoche.crl",
        "lingua-ui = it",
        "chiave = $ChiaveTecnico"
    ) + $RigaModelli)
    Write-Host "== Avvio della finestra del cliente e della finestra del tecnico"
    Start-Process -FilePath (Join-Path $B "ters-industry-client.exe") -WorkingDirectory $D -ArgumentList @(
        "finestra", "--config", (Q (Join-Path $D "ters-industry-cliente.cfg")))
    Start-Process -FilePath (Join-Path $B "ters-industry-technician.exe") -WorkingDirectory $D -ArgumentList @(
        "finestra", "--config", (Q (Join-Path $D "ters-industry-tecnico.cfg")))
    Write-Host ""
    Write-Host "Cliente: copia il codice. Nessun PIN."
    Write-Host "Tecnico: Ctrl+V nel campo del codice, poi «COLLEGATI»."
    Write-Host "Cliente: «ACCETTA», poi «ABILITA MOUSE E TASTIERA» quando vuoi (e «BLOCCA» per toglierli)."
    if ($Telefono) {
        Write-Host ""
        Write-Host "CELLULARE (stessa rete Wi-Fi del PC):"
        Write-Host " - Se Windows chiede il permesso per ters-industry-server: spunta «Reti private» e consenti."
        Write-Host " - Cliente: «Collega il cellulare» (oppure il tecnico: pulsante col telefono nella barra)."
        Write-Host " - Inquadra il QR con la fotocamera del telefono, apri il link, «Avvia fotocamera», consenti fotocamera e microfono."
        Write-Host " - Il video compare nella finestra «Cellulare del cliente» del tecnico. Meglio con la cuffia sul PC."
    }
    exit 0
}

Write-Host "== Avvio del programma del cliente (finestra 2)"
$ClienteOut = Join-Path $D "cliente-collega.log"
Remove-Item -ErrorAction SilentlyContinue $ClienteOut
Start-Process -FilePath (Join-Path $B "ters-industry-client.exe") -WorkingDirectory $D -RedirectStandardOutput $ClienteOut -ArgumentList @(
    "collega", "--server", $Server, "--cert-server", "server.der",
    "--usb", (Q $ChiaveCliente),
    "--radice", (Q "ca\radice.anchor"), "--revoche", (Q "ca\revoche.crl"),
    "--consenti", "completo", "--si")
$codice = $null
# Fino a 10 minuti: la prima volta il PC aspetta l'approvazione nella finestra del server.
for ($i = 0; $i -lt 3000 -and -not $codice; $i++) {
    Start-Sleep -Milliseconds 200
    if (Test-Path $ClienteOut) {
        $t = [regex]::Match((Get-Content -Raw $ClienteOut), "Support code:\s*([A-Z0-9 -]+)")
        if ($t.Success) { $codice = ($t.Groups[1].Value -replace "[^A-Z0-9]", "") }
    }
}
if (-not $codice) { throw "codice di assistenza non generato" }
Write-Host "== Codice di assistenza pronto"

if ($FinestraTecnico) {
    $cfg = Join-Path $D "ters-industry-tecnico.cfg"
    ScriviUtf8SenzaBom $cfg (@(
        "# Scritto da prova-windows.ps1",
        "server = $Server",
        "cert-server = server.der",
        "radice = ca\radice.anchor",
        "revoche = ca\revoche.crl",
        "lingua-ui = it",
        "chiave = $ChiaveTecnico"
    ) + $RigaModelli)
    Set-Clipboard -Value $codice
    Write-Host "== Avvio della finestra del tecnico (il codice è negli appunti: Ctrl+V)"
    Start-Process -FilePath (Join-Path $B "ters-industry-technician.exe") -WorkingDirectory $D -ArgumentList @(
        "finestra", "--config", (Q $cfg))
    Write-Host ""
    Write-Host "Nella finestra del tecnico: Ctrl+V nel campo del codice, poi «COLLEGATI». Nessun PIN."
    Write-Host "Il cliente ha già acconsentito in automatico con --si."
    exit 0
}

Write-Host "== Avvio del programma del tecnico"
Start-Process -FilePath (Join-Path $B "ters-industry-technician.exe") -WorkingDirectory $D -ArgumentList @(
    "collega", "--server", $Server, "--cert-server", "server.der",
    "--usb", (Q $ChiaveTecnico),
    "--radice", (Q "ca\radice.anchor"), "--revoche", (Q "ca\revoche.crl"), "--codice", $codice)

Write-Host ""
Write-Host "Il cliente ha acconsentito in automatico. Mouse e tastiera seguono il consenso completo."
