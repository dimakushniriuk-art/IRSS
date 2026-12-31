# TERS Industry - installa, aggiorna o toglie il servizio del server.
# Non cancella dati, archivio, registro, certificati né CA.
param(
    [ValidateSet("prima", "aggiorna", "togli")]
    [string]$Azione = "prima",
    [string]$Origine = "",
    [string]$Destinazione = ""
)
$ErrorActionPreference = "Stop"
$io = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $io.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw "TERS Industry: apri PowerShell come amministratore / open PowerShell as administrator"
}
if ([string]::IsNullOrWhiteSpace($Destinazione)) {
    $Destinazione = Join-Path ${env:ProgramFiles} "TERS Industry Server"
}
if ([string]::IsNullOrWhiteSpace($Origine)) {
    $Origine = $PSScriptRoot
}
$Exe = Join-Path $Destinazione "ters-industry-server.exe"
$Dati = Join-Path $Destinazione "dati"

function CopiaProgramma {
    New-Item -ItemType Directory -Force -Path $Destinazione | Out-Null
    $src = Join-Path $Origine "ters-industry-server.exe"
    if (-not (Test-Path $src)) { throw "TERS Industry: manca ters-industry-server.exe" }
    Copy-Item $src $Exe -Force
    $cfgSrc = Join-Path $Origine "ters-industry-server.cfg"
    $cfgDst = Join-Path $Destinazione "ters-industry-server.cfg"
    if ((Test-Path $cfgSrc) -and -not (Test-Path $cfgDst)) {
        Copy-Item $cfgSrc $cfgDst
    }
    New-Item -ItemType Directory -Force -Path $Dati | Out-Null
    # Solo i file pubblici della CA e l'identita' del server gia' nota alle
    # chiavette. La chiave della CA e la chiave madre non si copiano mai.
    New-Item -ItemType Directory -Force -Path (Join-Path $Destinazione "ca") | Out-Null
    foreach ($f in "ca\radice.anchor", "ca\revoche.crl", "server.der", "server.key") {
        $da = Join-Path $Origine $f
        $a = Join-Path $Destinazione $f
        if ((Test-Path $da) -and -not (Test-Path $a)) { Copy-Item $da $a }
    }
}

# "In esecuzione" non basta: si aspetta che il server risponda.
function AspettaServer {
    for ($i = 0; $i -lt 60; $i++) {
        if ((Get-Service ters-industry-server).Status -eq "Stopped") { break }
        cmd /c "`"$Exe`" it stato >nul 2>&1"
        if ($LASTEXITCODE -eq 0) { return }
        Start-Sleep -Milliseconds 500
    }
    $motivo = Join-Path $Destinazione "errore-avvio.txt"
    if (Test-Path $motivo) { throw (Get-Content $motivo -Raw -Encoding UTF8) }
    throw "TERS Industry: il server non risponde"
}

switch ($Azione) {
    "prima" {
        CopiaProgramma
        & $Exe install-servizio
        if ($LASTEXITCODE -ne 0) { throw "TERS Industry: installazione del servizio non riuscita" }
        sc.exe failure ters-industry-server reset= 60 actions= restart/5000 | Out-Null
        Start-Service ters-industry-server
        AspettaServer
        Write-Host "TERS Industry: servizio del server installato. I dati restano in $Dati"
    }
    "aggiorna" {
        if (Get-Service ters-industry-server -ErrorAction SilentlyContinue) {
            Stop-Service ters-industry-server -Force
            # "Fermo" arriva un attimo prima che il programma esca: finche' gira
            # il file non si puo' sostituire.
            for ($i = 0; $i -lt 60; $i++) {
                $vivo = Get-Process ters-industry-server -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $Exe }
                if (-not $vivo) { break }
                Start-Sleep -Milliseconds 250
            }
        }
        CopiaProgramma
        if (-not (Get-Service ters-industry-server -ErrorAction SilentlyContinue)) {
            & $Exe install-servizio
        }
        Start-Service ters-industry-server
        AspettaServer
        Write-Host "TERS Industry: server aggiornato. Archivio e registro non sono stati toccati."
    }
    "togli" {
        if (Test-Path $Exe) {
            & $Exe remove-servizio
        } elseif (Get-Service ters-industry-server -ErrorAction SilentlyContinue) {
            Stop-Service ters-industry-server -Force
            sc.exe delete ters-industry-server | Out-Null
        }
        Write-Host "TERS Industry: servizio tolto. I dati restano in $Dati"
    }
}
