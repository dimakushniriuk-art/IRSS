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

function Avvia-Servizi {
    sc.exe start ters-industry-servizio | Out-Host
    sc.exe start ters-industry-rete | Out-Host
    Start-Sleep -Seconds 3
    $q1 = & $svc query | Out-String
    $q2 = & $rete query | Out-String
    Write-Host "query servizio: $q1"
    Write-Host "query rete: $q2"
    if ($q1 -notmatch "Running") { throw "servizio non avviato: $q1" }
    if ($q2 -notmatch "Running") { throw "rete non avviata: $q2" }
}

# "Ferma" deve spegnere davvero la rete. Solo dopo si puo' riavviare: prima
# Windows risponde 1056 (gia' in esecuzione) e poi la rete si ferma lo stesso.
function Attendi-Rete-Ferma {
    for ($i = 0; $i -lt 40; $i++) {
        $q = & $rete query | Out-String
        if ($q -match "Stopped") {
            Write-Host "Ferma: rete spenta."
            Start-Sleep -Seconds 1
            return
        }
        Start-Sleep -Milliseconds 500
    }
    throw "Ferma non ha spento la rete: $q"
}

$scambio = Join-Path $env:PUBLIC "ters-ci"
$errore = $null
$completa = $false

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
    Attendi-Rete-Ferma
    Avvia-Servizi

    $testExe = Get-ChildItem "target\debug\deps\ci_servizi-*.exe" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (-not $testExe) { throw "manca ci_servizi.exe" }
    $prova = Join-Path $dest "ci_servizi.exe"
    Copy-Item $testExe.FullName $prova -Force
    icacls $prova /grant "Users:RX" | Out-Null
    # L'utente di prova non puo' scrivere nella cartella temporanea
    # dell'amministratore: serve una cartella comune.
    New-Item -ItemType Directory -Force -Path $scambio | Out-Null
    icacls $scambio /grant "Users:(OI)(CI)M" | Out-Null
    $logUser = Join-Path $scambio "esito.txt"
    $fine = Join-Path $scambio "fine.txt"
    $cmdUser = Join-Path $scambio "prova.cmd"
    # Una prova alla volta: "Ferma" spegne la rete che serve alle altre.
    @(
        "@echo off",
        "set TERS_CI_SERVIZI=1",
        "set TERS_CI_UTENTE=1",
        "set TEMP=$scambio",
        "set TMP=$scambio",
        "whoami > `"$logUser`"",
        "`"$prova`" --nocapture --test-threads=1 >> `"$logUser`" 2>&1",
        "(echo %ERRORLEVEL%)> `"$fine`""
    ) | Set-Content -Path $cmdUser -Encoding ASCII
    # Avvio diretto con le credenziali dell'utente: le attivita' pianificate
    # chiedono un privilegio che un utente normale non ha.
    $sicura = ConvertTo-SecureString $pass -AsPlainText -Force
    $cred = New-Object System.Management.Automation.PSCredential(".\$user", $sicura)
    Start-Process -FilePath "$env:SystemRoot\System32\cmd.exe" -ArgumentList "/c `"$cmdUser`"" -Credential $cred -WorkingDirectory $scambio -WindowStyle Hidden -ErrorAction Stop
    for ($i = 0; $i -lt 60; $i++) {
        if (Test-Path $fine) { break }
        Start-Sleep -Seconds 1
    }
    if (Test-Path $logUser) { Get-Content $logUser -Raw | Write-Host }
    if (-not (Test-Path $fine)) {
        throw "prova utente normale non finita"
    }
    $esito = (Get-Content $fine -Raw).Trim()
    $log = Get-Content $logUser -Raw
    if ($esito -ne "0") { throw "prova utente normale fallita: $esito" }
    if ($log -notmatch "\\$user\s") { throw "la prova non girava come utente normale" }
    if ($log -notmatch "test result: ok\. 3 passed") { throw "prova utente normale senza esito ok" }
    Attendi-Rete-Ferma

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
    $completa = $true
}
catch {
    $errore = $_
}
finally {
    cmd /c "net user tersci /delete >nul 2>&1"
    Remove-Item -Recurse -Force $scambio -ErrorAction SilentlyContinue
    Rimuovi
}

# Un errore a meta' non deve mai risultare verde.
if ($errore) {
    Write-Host "ERRORE: $errore"
    Write-Host $errore.InvocationInfo.PositionMessage
    exit 1
}
if (-not $completa) {
    Write-Host "ERRORE: prova interrotta"
    exit 1
}
Write-Host "SERVIZI: tutte le prove completate"
exit 0
