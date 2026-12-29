# TERS Industry - installa, aggiorna o toglie il servizio del server.
# Non cancella dati, archivio, registro, certificati né CA.
param(
    [ValidateSet("prima", "aggiorna", "togli")]
    [string]$Azione = "prima",
    [string]$Origine = "",
    [string]$Destinazione = ""
)
$ErrorActionPreference = "Stop"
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
}

switch ($Azione) {
    "prima" {
        CopiaProgramma
        & $Exe install-servizio
        if ($LASTEXITCODE -ne 0) { throw "TERS Industry: installazione del servizio non riuscita" }
        sc.exe failure ters-industry-server reset= 60 actions= restart/5000 | Out-Null
        Start-Service ters-industry-server
        Write-Host "TERS Industry: servizio del server installato. I dati restano in $Dati"
    }
    "aggiorna" {
        if (Get-Service ters-industry-server -ErrorAction SilentlyContinue) {
            Stop-Service ters-industry-server -Force
        }
        CopiaProgramma
        if (-not (Get-Service ters-industry-server -ErrorAction SilentlyContinue)) {
            & $Exe install-servizio
        }
        Start-Service ters-industry-server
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
