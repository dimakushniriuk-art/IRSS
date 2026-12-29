# Prove CI: installa i servizi in Program Files, prova, rimuove.
# Solo sul runner GitHub. Non eseguire sul PC di Dima.
$ErrorActionPreference = "Continue"
if (-not $env:GITHUB_ACTIONS) {
    throw "ci-servizi-windows.ps1 gira solo in CI"
}

function Codice-Nativo {
    if ($null -eq $LASTEXITCODE) { return 0 }
    return [int]$LASTEXITCODE
}

$dest = Join-Path ${env:ProgramFiles} "TERS Industry"
New-Item -ItemType Directory -Force -Path $dest | Out-Null

cargo build --locked --features ters-industry-rete/sim-usb -p ters-industry-servizio -p ters-industry-rete
if ((Codice-Nativo) -ne 0) { throw "build servizi" }

Copy-Item "target\debug\ters-industry-servizio.exe" $dest -Force
Copy-Item "target\debug\ters-industry-rete.exe" $dest -Force

icacls $dest /inheritance:r /grant:r "SYSTEM:(OI)(CI)F" "Administrators:(OI)(CI)F" "Users:(OI)(CI)RX"
icacls (Join-Path $dest "ters-industry-servizio.exe") /inheritance:r /grant:r "SYSTEM:F" "Administrators:F" "Users:RX"
icacls (Join-Path $dest "ters-industry-rete.exe") /inheritance:r /grant:r "SYSTEM:F" "Administrators:F" "Users:RX"

$svc = Join-Path $dest "ters-industry-servizio.exe"
$rete = Join-Path $dest "ters-industry-rete.exe"

function Rimuovi {
    cmd /c "`"$svc`" remove >nul 2>&1"
    cmd /c "`"$rete`" remove >nul 2>&1"
    cmd /c "sc.exe stop ters-industry-servizio >nul 2>&1"
    cmd /c "sc.exe stop ters-industry-rete >nul 2>&1"
    cmd /c "sc.exe delete ters-industry-servizio >nul 2>&1"
    cmd /c "sc.exe delete ters-industry-rete >nul 2>&1"
}

function Stato-Servizio([string]$Nome) {
    return (sc.exe query $Nome | Out-String)
}

function Attendi-Stato([string]$Nome, [string]$Atteso, [int]$Secondi) {
    for ($i = 0; $i -lt $Secondi; $i++) {
        $q = Stato-Servizio $Nome
        if ($q -match $Atteso) { return $q }
        Start-Sleep -Seconds 1
    }
    return (Stato-Servizio $Nome)
}

function Avvia-Uno([string]$Nome) {
    sc.exe start $Nome | Out-Host
    $q = Attendi-Stato $Nome "RUNNING" 20
    if ($q -notmatch "RUNNING") {
        sc.exe start $Nome | Out-Host
        $q = Attendi-Stato $Nome "RUNNING" 20
    }
    if ($q -notmatch "RUNNING") { throw "$Nome non avviato: $q" }
}

function Avvia-Servizi {
    Avvia-Uno "ters-industry-servizio"
    Avvia-Uno "ters-industry-rete"
    $q1 = & $svc query | Out-String
    $q2 = & $rete query | Out-String
    Write-Host "query servizio: $q1"
    Write-Host "query rete: $q2"
    if ($q1 -notmatch "Running") { throw "servizio non avviato: $q1" }
    if ($q2 -notmatch "Running") { throw "rete non avviata: $q2" }
}

function Riavvia-Dopo-Ferma {
    # «Ferma» ferma la rete. Si aspetta lo stop e si riavvia.
    $null = Attendi-Stato "ters-industry-rete" "STOPPED" 15
    Avvia-Servizi
}

try {
    Rimuovi
    & $svc install
    if ((Codice-Nativo) -ne 0) { throw "install servizio" }
    & $rete install
    if ((Codice-Nativo) -ne 0) { throw "install rete" }
    Avvia-Servizi

    $user = "tersci"
    $pass = "Aa1x" + (-join ((48..57) + (65..90) + (97..122) | Get-Random -Count 8 | ForEach-Object { [char]$_ }))
    cmd /c "net user $user $pass /add"
    if ((Codice-Nativo) -ne 0) { throw "creazione utente" }
    net user $user | Out-Host
    if ((Codice-Nativo) -ne 0) { throw "utente normale assente" }

    $env:TERS_CI_SERVIZI = "1"
    cargo test --locked -p ters-industry-servizio --test ci_servizi -- --nocapture
    if ((Codice-Nativo) -ne 0) { throw "prove admin/tubi" }
    Riavvia-Dopo-Ferma

    $testExe = Get-ChildItem "target\debug\deps\ci_servizi-*.exe" | Select-Object -First 1
    if (-not $testExe) { throw "manca ci_servizi.exe" }
    $prova = Join-Path $dest "ci_servizi.exe"
    Copy-Item $testExe.FullName $prova -Force
    icacls $prova /grant "Users:RX" | Out-Null
    $logUser = Join-Path $env:TEMP "ters-ci-user.txt"
    $taskCmd = "cmd /c set TERS_CI_SERVIZI=1&& set TERS_CI_UTENTE=1&& `"$prova`" --nocapture > `"$logUser`" 2>&1"
    schtasks /Create /TN tersci /TR $taskCmd /SC ONCE /ST 00:00 /RU $user /RP $pass /F | Out-Host
    if ((Codice-Nativo) -ne 0) { throw "schtasks create" }
    schtasks /Run /TN tersci | Out-Host
    $ok = $false
    for ($i = 0; $i -lt 30; $i++) {
        Start-Sleep -Seconds 2
        if (Test-Path $logUser) { $ok = $true; break }
    }
    $log = ""
    if (Test-Path $logUser) {
        $log = Get-Content $logUser -Raw
        Write-Host $log
    }
    if (-not $ok) { throw "prova utente normale non finita" }
    if ($log -match "FAILED" -or $log -match "failed") { throw "prova utente normale fallita" }
    if ($log -notmatch "test result: ok") { throw "prova utente normale senza esito ok" }

    cargo test --locked -p ters-industry-rete --features sim-usb --test collega -- --nocapture
    if ((Codice-Nativo) -ne 0) { throw "percorso chiavi simulate" }

    $consentiOk = $false
    try {
        $p = Start-Process -FilePath $svc -ArgumentList @("consenti", "--nome", "Mario Rossi") -PassThru
        Start-Sleep -Seconds 2
        if (-not $p.HasExited) {
            Stop-Process -Id $p.Id -Force
            $consentiOk = $true
            Write-Host "Consenti: finestra avviata; il clic vero resta al collaudo manuale."
        } else {
            Write-Host "Consenti: il desktop CI non tiene la finestra. Collaudo manuale C1E.6."
        }
    } catch {
        Write-Host "Consenti: desktop CI non disponibile. Collaudo manuale C1E.6."
    }
    if (-not $consentiOk) {
        Write-Host "CONSENTI_CI=manuale"
    }
}
finally {
    cmd /c "schtasks /Delete /TN tersci /F >nul 2>&1"
    cmd /c "net user tersci /delete >nul 2>&1"
    Rimuovi
}
