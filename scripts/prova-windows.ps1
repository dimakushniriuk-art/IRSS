# IRSS - prova di schermo e controllo su un solo PC Windows (solo sviluppo).
#
# Uso (nella cartella con gli .exe):
#   powershell -ExecutionPolicy Bypass -File .\prova-windows.ps1
#   powershell -ExecutionPolicy Bypass -File .\prova-windows.ps1 -ChiaveCliente E:\ -ChiaveTecnico F:\
#   powershell -ExecutionPolicy Bypass -File .\prova-windows.ps1 -FinestraTecnico
#   powershell -ExecutionPolicy Bypass -File .\prova-windows.ps1 -FinestraCliente
#
# -FinestraTecnico: apre la finestra completa del tecnico (chiave e PIN, codice
# incollato con Ctrl+V, permessi, attesa) invece del comando «assisti».
# -FinestraCliente: apre le finestre complete di cliente e tecnico: il cliente
# mostra il codice QR, «Copia codice», «Accetta» e il consenso a mouse e tastiera.
#
# Senza parametri le due "chiavi" sono cartelle in %USERPROFILE%\IRSS-prova.
# Con le chiavette USB, togliendo quella del cliente la sessione si chiude.
param(
    [string]$ChiaveCliente = "",
    [string]$ChiaveTecnico = "",
    [switch]$FinestraTecnico,
    [switch]$FinestraCliente
)
$ErrorActionPreference = "Stop"
$B = $PSScriptRoot
$D = Join-Path $env:USERPROFILE "IRSS-prova"
New-Item -ItemType Directory -Force $D | Out-Null
Set-Location $D
if (-not $ChiaveCliente) { $ChiaveCliente = Join-Path $D "chiave-cliente" }
if (-not $ChiaveTecnico) { $ChiaveTecnico = Join-Path $D "chiave-tecnico" }
$PinCliente = "123456"
$PinTecnico = "222222"
$Server = "127.0.0.1:4433"

function Esegui([string]$exe, [string[]]$argomenti) {
    # I messaggi su stderr dei programmi non sono errori.
    $ErrorActionPreference = "Continue"
    & (Join-Path $B $exe) @argomenti
    if ($LASTEXITCODE -ne 0) { throw "$exe non riuscito (codice $LASTEXITCODE)" }
}
function Q([string]$s) { '"' + $s + '"' }

Write-Host "== IRSS: preparazione della prova in $D"
Get-Process irss-server, irss-ui-client, irss-ui-tech -ErrorAction SilentlyContinue | Stop-Process -Force
Start-Sleep -Milliseconds 500

if (-not (Test-Path (Join-Path $D "ca\radice.anchor"))) {
    Esegui "irss-ca-tool.exe" @("init", "--ca", "ca", "--dev")
}
# Elenco di revoca sempre fresco (vale 7 giorni).
Esegui "irss-ca-tool.exe" @("revoca", "--ca", "ca")

if (-not (Test-Path (Join-Path $ChiaveCliente "IRSS-SIM\machine.cert"))) {
    Esegui "irss-ca-tool.exe" @("prepara-chiavetta", "--usb", $ChiaveCliente, "--seriale", "SIM-0001", "--pin", $PinCliente)
    Esegui "irss-ca-tool.exe" @("emetti-macchina", "--ca", "ca", "--usb", $ChiaveCliente, "--pin", $PinCliente, "--macchina", "MAC-0001", "--cliente", "Cliente Prova")
}
if (-not (Test-Path (Join-Path $ChiaveTecnico "IRSS-SIM\technician.cert"))) {
    Esegui "irss-ca-tool.exe" @("prepara-chiavetta", "--usb", $ChiaveTecnico, "--seriale", "SIM-T1", "--pin", $PinTecnico)
    Esegui "irss-ca-tool.exe" @("emetti-tecnico", "--ca", "ca", "--usb", $ChiaveTecnico, "--pin", $PinTecnico, "--nome", "Mario Rossi", "--ruolo", "Tecnico IRSS", "--clienti", "Cliente Prova")
}

Write-Host "== Avvio del centralino (finestra 1)"
Remove-Item -ErrorAction SilentlyContinue (Join-Path $D "server.der")
Start-Process -FilePath (Join-Path $B "irss-server.exe") -WorkingDirectory $D -ArgumentList @(
    "avvia", "--ascolta", $Server, "--cert-server", "server.der",
    "--radice", (Q "ca\radice.anchor"), "--revoche", (Q "ca\revoche.crl"), "--dati", "dati")
for ($i = 0; $i -lt 50 -and -not (Test-Path (Join-Path $D "server.der")); $i++) { Start-Sleep -Milliseconds 200 }
if (-not (Test-Path (Join-Path $D "server.der"))) { throw "il centralino non è partito" }

if ($FinestraCliente) {
    @(
        "# Scritto da prova-windows.ps1",
        "server = $Server",
        "cert-server = server.der",
        "radice = ca\radice.anchor",
        "revoche = ca\revoche.crl",
        "chiave = $ChiaveCliente"
    ) | Set-Content -Encoding UTF8 (Join-Path $D "irss-cliente.cfg")
    @(
        "# Scritto da prova-windows.ps1",
        "server = $Server",
        "cert-server = server.der",
        "radice = ca\radice.anchor",
        "revoche = ca\revoche.crl",
        "chiave = $ChiaveTecnico"
    ) | Set-Content -Encoding UTF8 (Join-Path $D "irss-tecnico.cfg")
    Write-Host "== Avvio della finestra del cliente e della finestra del tecnico"
    Start-Process -FilePath (Join-Path $B "irss-ui-client.exe") -WorkingDirectory $D -ArgumentList @(
        "finestra", "--config", (Q (Join-Path $D "irss-cliente.cfg")))
    Start-Process -FilePath (Join-Path $B "irss-ui-tech.exe") -WorkingDirectory $D -ArgumentList @(
        "finestra", "--config", (Q (Join-Path $D "irss-tecnico.cfg")))
    Write-Host ""
    Write-Host "Cliente: PIN $PinCliente e Invio, poi «Copia codice»."
    Write-Host "Tecnico: PIN $PinTecnico e Invio, Ctrl+V nel campo del codice, «COLLEGATI»."
    Write-Host "Cliente: «ACCETTA», poi «ABILITA MOUSE E TASTIERA» quando vuoi (e «BLOCCA» per toglierli)."
    exit 0
}

Write-Host "== Avvio del programma del cliente (finestra 2)"
Start-Process -FilePath (Join-Path $B "irss-ui-client.exe") -WorkingDirectory $D -ArgumentList @(
    "attendi", "--server", $Server, "--cert-server", "server.der",
    "--usb", (Q $ChiaveCliente), "--pin", $PinCliente,
    "--radice", (Q "ca\radice.anchor"), "--revoche", (Q "ca\revoche.crl"))
Start-Sleep -Seconds 3

$ErrorActionPreference = "Continue"
$qr = & (Join-Path $B "irss-ui-client.exe") qr --usb $ChiaveCliente --pin $PinCliente --server $Server --cert-server server.der 2>&1 | Out-String
$m = [regex]::Match($qr, "IRSS1-[A-Z0-9]+")
$ErrorActionPreference = "Stop"
if (-not $m.Success) { throw "codice di assistenza non generato:`n$qr" }
Write-Host "== Codice di assistenza: $($m.Value.Substring(0, 20))..."

if ($FinestraTecnico) {
    $cfg = Join-Path $D "irss-tecnico.cfg"
    @(
        "# Scritto da prova-windows.ps1",
        "server = $Server",
        "cert-server = server.der",
        "radice = ca\radice.anchor",
        "revoche = ca\revoche.crl",
        "chiave = $ChiaveTecnico"
    ) | Set-Content -Encoding UTF8 $cfg
    Set-Clipboard -Value $m.Value
    Write-Host "== Avvio della finestra del tecnico (il codice è negli appunti: Ctrl+V)"
    Start-Process -FilePath (Join-Path $B "irss-ui-tech.exe") -WorkingDirectory $D -ArgumentList @(
        "finestra", "--config", (Q $cfg))
    Write-Host ""
    Write-Host "Nella finestra del tecnico: PIN $PinTecnico, Invio, Ctrl+V nel campo del codice, «Invia richiesta»."
    Write-Host "Poi nella finestra del CLIENTE rispondi: v (solo visualizzazione) oppure a (accetta tutto), poi Invio."
    Write-Host "Nella finestra della sessione del cliente premi «ABILITA MOUSE E TASTIERA» per dare il comando al tecnico."
    exit 0
}

Write-Host "== Avvio del programma del tecnico (finestra 3 e finestra con lo schermo)"
Start-Process -FilePath (Join-Path $B "irss-ui-tech.exe") -WorkingDirectory $D -ArgumentList @(
    "assisti", "--server", $Server, "--cert-server", "server.der",
    "--usb", (Q $ChiaveTecnico), "--pin", $PinTecnico,
    "--radice", (Q "ca\radice.anchor"), "--revoche", (Q "ca\revoche.crl"), "--codice", $m.Value)

Write-Host ""
Write-Host "Ora vai nella finestra del CLIENTE e rispondi: v (solo visualizzazione) oppure a (accetta tutto), poi Invio."
Write-Host "Mouse e tastiera del tecnico partono bloccati: nella finestra del cliente premi «ABILITA MOUSE E TASTIERA»."
