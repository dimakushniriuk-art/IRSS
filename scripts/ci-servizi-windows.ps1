# Prove CI: installa i servizi in Program Files, prova, rimuove.
# Solo sul runner GitHub. Non eseguire sul PC di Dima.
$ErrorActionPreference = "Stop"
if (-not $env:GITHUB_ACTIONS) {
    throw "ci-servizi-windows.ps1 gira solo in CI"
}

$dest = Join-Path ${env:ProgramFiles} "TERS Industry"
New-Item -ItemType Directory -Force -Path $dest | Out-Null

cargo build --locked --features ters-industry-rete/sim-usb -p ters-industry-servizio -p ters-industry-rete
if ($LASTEXITCODE -ne 0) { throw "build servizi" }

Copy-Item "target\debug\ters-industry-servizio.exe" $dest -Force
Copy-Item "target\debug\ters-industry-rete.exe" $dest -Force

icacls $dest /inheritance:r /grant:r "SYSTEM:(OI)(CI)F" "Administrators:(OI)(CI)F" "Users:(OI)(CI)RX" | Out-Null
icacls (Join-Path $dest "ters-industry-servizio.exe") /inheritance:r /grant:r "SYSTEM:F" "Administrators:F" "Users:RX" | Out-Null
icacls (Join-Path $dest "ters-industry-rete.exe") /inheritance:r /grant:r "SYSTEM:F" "Administrators:F" "Users:RX" | Out-Null

$svc = Join-Path $dest "ters-industry-servizio.exe"
$rete = Join-Path $dest "ters-industry-rete.exe"

function Rimuovi {
    & $svc remove 2>$null
    & $rete remove 2>$null
    sc.exe stop ters-industry-servizio 2>$null | Out-Null
    sc.exe stop ters-industry-rete 2>$null | Out-Null
    sc.exe delete ters-industry-servizio 2>$null | Out-Null
    sc.exe delete ters-industry-rete 2>$null | Out-Null
}

try {
    Rimuovi
    & $svc install
    if ($LASTEXITCODE -ne 0) { throw "install servizio" }
    & $rete install
    if ($LASTEXITCODE -ne 0) { throw "install rete" }
    sc.exe start ters-industry-servizio
    sc.exe start ters-industry-rete
    Start-Sleep -Seconds 2
    $q1 = & $svc query
    $q2 = & $rete query
    if ($q1 -notmatch "Running") { throw "servizio non avviato: $q1" }
    if ($q2 -notmatch "Running") { throw "rete non avviata: $q2" }

    $user = "tersci"
    $pass = -join ((48..57) + (65..90) + (97..122) | Get-Random -Count 18 | ForEach-Object { [char]$_ })
    net user $user $pass /add | Out-Null
    $env:TERS_CI_SERVIZI = "1"
    cargo test --locked -p ters-industry-servizio --test ci_servizi -- --nocapture
    if ($LASTEXITCODE -ne 0) { throw "prove admin/tubi" }

    $testExe = Get-ChildItem "target\debug\deps\ci_servizi-*.exe" | Select-Object -First 1
    if (-not $testExe) { throw "manca ci_servizi.exe" }
    $taskCmd = "cmd /c set TERS_CI_SERVIZI=1&& set TERS_CI_UTENTE=1&& `"$($testExe.FullName)`" --nocapture > `"$env:TEMP\ters-ci-user.txt`" 2>&1"
    schtasks /Create /TN tersci /TR $taskCmd /SC ONCE /ST 00:00 /RU $user /RP $pass /F | Out-Null
    schtasks /Run /TN tersci | Out-Null
    $ok = $false
    for ($i = 0; $i -lt 30; $i++) {
        Start-Sleep -Seconds 2
        $info = schtasks /Query /TN tersci /FO LIST /V | Out-String
        if ($info -match "Ready" -or $info -match "Pronto") { $ok = $true; break }
    }
    $log = ""
    if (Test-Path "$env:TEMP\ters-ci-user.txt") {
        $log = Get-Content "$env:TEMP\ters-ci-user.txt" -Raw
        Write-Host $log
    }
    if (-not $ok) { throw "prova utente normale non finita" }
    if ($log -match "FAILED" -or $log -match "failed") { throw "prova utente normale fallita" }

    cargo test --locked -p ters-industry-rete --features sim-usb --test collega -- --nocapture
    if ($LASTEXITCODE -ne 0) { throw "percorso chiavi simulate" }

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
    schtasks /Delete /TN tersci /F 2>$null | Out-Null
    net user tersci /delete 2>$null | Out-Null
    Rimuovi
}
