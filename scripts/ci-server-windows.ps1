# Prove CI: server come servizio, permessi, sportello IT. Solo sul runner GitHub.
$ErrorActionPreference = "Stop"
if (-not $env:GITHUB_ACTIONS) { throw "ci-server-windows.ps1 gira solo in CI" }

$origine = Join-Path $env:RUNNER_TEMP "ters-server-origine"
$dest = Join-Path ${env:ProgramFiles} "TERS Industry Server"
$exe = Join-Path $dest "ters-industry-server.exe"
$scambio = Join-Path $env:PUBLIC "ters-ci-server"
$utente = "terscisrv"

# Un comando nativo che scrive su stderr non deve fermare lo script.
function Esegui([string]$programma, [string[]]$argomenti) {
    $prima = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    $testo = & $programma @argomenti 2>&1 | ForEach-Object { "$_" } | Out-String
    $codice = $LASTEXITCODE
    $ErrorActionPreference = $prima
    return @{ Testo = $testo; Codice = $codice }
}
function Riesce([string]$programma, [string[]]$argomenti) {
    $r = Esegui $programma $argomenti
    if ($r.Codice -ne 0) { throw "$argomenti -> $($r.Codice): $($r.Testo)" }
    return $r.Testo
}

$completa = $false
try {
    cargo build --locked --features ters-industry-server/sim-usb,ters-industry-ca-tool/sim-usb -p ters-industry-server -p ters-industry-ca-tool
    if ($LASTEXITCODE -ne 0) { throw "build server" }
    New-Item -ItemType Directory -Force -Path $origine, $scambio | Out-Null
    Copy-Item "target\debug\ters-industry-server.exe" $origine -Force
    $ca = "target\debug\ters-industry-ca-tool.exe"
    $dirCa = Join-Path $origine "ca"
    $usb = Join-Path $origine "chiavetta"
    New-Item -ItemType Directory -Force -Path $usb | Out-Null
    Riesce $ca @("init", "--ca", $dirCa, "--dev") | Out-Null
    Riesce $ca @("prepara-chiavetta", "--usb", $usb, "--seriale", "CI-1") | Out-Null
    Riesce $ca @("emetti-macchina", "--ca", $dirCa, "--usb", $usb, "--macchina", "MAC-CI", "--cliente", "Cliente CI") | Out-Null
    $cert = Join-Path $usb "TERS-INDUSTRY-SIM\machine.cert"

    # Fuori da Program Files un servizio SYSTEM non si installa.
    $r = Esegui (Join-Path $origine "ters-industry-server.exe") @("install-servizio")
    if ($r.Codice -eq 0) { throw "servizio installato fuori da Program Files" }

    & scripts\installa-server.ps1 -Azione prima -Origine $origine
    if ((Get-Service ters-industry-server).Status -ne "Running") { throw "server non in esecuzione" }
    foreach ($segreto in "ca\ca-dev.key", "ca\madre.key") {
        if (Test-Path (Join-Path $dest $segreto)) { throw "copiato un segreto della CA: $segreto" }
    }

    foreach ($percorso in $dest, (Join-Path $dest "dati"), (Join-Path $dest "server.key"), (Join-Path $dest "dati\centralino.sqlite")) {
        $chi = @((Get-Acl $percorso).GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier]) | ForEach-Object { $_.IdentityReference.Value } | Sort-Object -Unique)
        Write-Host "Permessi di ${percorso}: $($chi -join ', ')"
        if (($chi -join ",") -ne "S-1-5-18,S-1-5-32-544") { throw "permessi inattesi su $percorso" }
    }

    Write-Host (Riesce $exe @("it", "stato"))
    if ((Riesce $exe @("it", "elenco")) -match "MAC-CI") { throw "macchina presente prima di aggiungerla" }
    $finta = Join-Path $origine "finta"
    New-Item -ItemType Directory -Force -Path $finta | Out-Null
    Set-Content -Path (Join-Path $finta "madre.key") -Value "presente" -Encoding ASCII
    $r = Esegui $exe @("it", "aggiungi", "--cert", $cert, "--madre", $finta)
    if ($r.Codice -eq 0) { throw "chiave aggiunta con una madre finta" }
    Riesce $exe @("it", "aggiungi", "--cert", $cert, "--madre", $dirCa) | Write-Host
    $riga = (Riesce $exe @("it", "elenco", "MAC-CI")).Trim()
    Write-Host $riga
    if ($riga -notmatch "MAC-CI") { throw "macchina non aggiunta" }
    $id = ($riga -split " ")[1]
    Riesce $exe @("it", "blocca", $id) | Write-Host
    if ((Riesce $exe @("it", "elenco", "MAC-CI")) -notmatch "bloccata") { throw "blocco non visto" }

    Restart-Service ters-industry-server -Force
    $pronto = $false
    for ($i = 0; $i -lt 60; $i++) {
        $r = Esegui $exe @("it", "elenco", "MAC-CI")
        if ($r.Codice -eq 0) { $pronto = $true; break }
        Start-Sleep -Milliseconds 500
    }
    if (-not $pronto) { throw "il server non risponde dopo il riavvio" }
    if ($r.Testo -notmatch "bloccata") { throw "il blocco non resta dopo il riavvio" }
    Riesce $exe @("it", "sblocca", $id) | Write-Host
    Riesce $exe @("it", "rimuovi", $id) | Write-Host
    if ((Riesce $exe @("it", "elenco")) -match "MAC-CI") { throw "chiave ancora presente" }

    # Un utente normale non apre lo sportello e non legge i segreti.
    $pass = "Aa1x" + (-join ((48..57) + (65..90) + (97..122) | Get-Random -Count 8 | ForEach-Object { [char]$_ }))
    cmd /c "net user $utente $pass /add >nul"
    if ($LASTEXITCODE -ne 0) { throw "creazione utente" }
    icacls $scambio /grant "*S-1-5-32-545:(OI)(CI)M" | Out-Null
    $provaUtente = Join-Path $scambio "utente.ps1"
    $esito = Join-Path $scambio "esito.txt"
    @"
`$r = @()
try {
  `$p = New-Object System.IO.Pipes.NamedPipeClientStream(".", "TERS-Industry-server-it", [System.IO.Pipes.PipeDirection]::InOut)
  `$p.Connect(3000); `$r += "tubo=APERTO"
} catch [System.UnauthorizedAccessException] { `$r += "tubo=negato" } catch { `$r += "tubo=`$(`$_.Exception.InnerException.GetType().Name)" }
foreach (`$f in "server.key", "dati\centralino.sqlite", "dati\registro.log") {
  try { [void][IO.File]::OpenRead("$dest\`$f"); `$r += "`$f=LETTO" } catch { `$r += "`$f=negato" }
}
`$r | Set-Content "$esito.tmp"
Move-Item "$esito.tmp" "$esito"
"@ | Set-Content -Path $provaUtente -Encoding ASCII
    $cred = New-Object System.Management.Automation.PSCredential(".\$utente", (ConvertTo-SecureString $pass -AsPlainText -Force))
    Start-Process powershell.exe -ArgumentList "-NoProfile -ExecutionPolicy Bypass -File `"$provaUtente`"" -Credential $cred -WorkingDirectory $scambio -WindowStyle Hidden
    for ($i = 0; $i -lt 60 -and -not (Test-Path $esito); $i++) { Start-Sleep -Milliseconds 500 }
    if (-not (Test-Path $esito)) { throw "prova utente normale non finita" }
    $righe = @(Get-Content $esito)
    Write-Host "Utente normale: $($righe -join ', ')"
    if ($righe -match "APERTO|LETTO") { throw "utente normale con troppi permessi" }
    if ($righe[0] -notmatch "negato|UnauthorizedAccess") { throw "esito tubo inatteso: $($righe[0])" }

    # Se il server non puo' partire, il servizio non deve risultare acceso.
    Stop-Service ters-industry-server -Force
    Rename-Item (Join-Path $dest "ca\radice.anchor") "radice.via"
    try { Start-Service ters-industry-server -ErrorAction Stop } catch { Write-Host "avvio rifiutato: $_" }
    $fermo = $false
    for ($i = 0; $i -lt 40; $i++) {
        if ((Get-Service ters-industry-server).Status -eq "Stopped") { $fermo = $true; break }
        Start-Sleep -Milliseconds 500
    }
    if (-not $fermo) { throw "servizio in esecuzione senza server" }
    if (-not (Test-Path (Join-Path $dest "errore-avvio.txt"))) { throw "manca il motivo del mancato avvio" }
    Rename-Item (Join-Path $dest "ca\radice.via") "radice.anchor"

    & scripts\installa-server.ps1 -Azione aggiorna -Origine $origine
    Riesce $exe @("it", "stato") | Out-Null
    & scripts\installa-server.ps1 -Azione togli
    if (Get-Service ters-industry-server -ErrorAction SilentlyContinue) { throw "servizio ancora presente" }
    if (-not (Test-Path (Join-Path $dest "dati\centralino.sqlite"))) { throw "togliendo il servizio sono spariti i dati" }
    $completa = $true
}
catch {
    Write-Host "ERRORE: $_"
    Write-Host $_.InvocationInfo.PositionMessage
    $motivo = Join-Path $dest "errore-avvio.txt"
    if (Test-Path $motivo) { Get-Content $motivo -Raw | Write-Host }
}
finally {
    $ErrorActionPreference = "Continue"
    cmd /c "net user $utente /delete >nul 2>&1"
    cmd /c "sc.exe stop ters-industry-server >nul 2>&1"
    cmd /c "sc.exe delete ters-industry-server >nul 2>&1"
    Remove-Item -Recurse -Force $scambio, $origine, $dest -ErrorAction SilentlyContinue
}
if (-not $completa) { exit 1 }
Write-Host "SERVER: tutte le prove completate"
exit 0
