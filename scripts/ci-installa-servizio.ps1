# Prova CI dell'installatore: installa dalla chiavetta di prova, controlla,
# aggiorna, controlla, toglie. Solo sul runner GitHub.
param([Parameter(Mandatory = $true)][string]$Chiavetta)
$ErrorActionPreference = "Stop"
if (-not $env:GITHUB_ACTIONS) { throw "ci-installa-servizio.ps1 gira solo in CI" }
$dest = Join-Path ${env:ProgramFiles} "TERS Industry"
$script = Join-Path $Chiavetta "TERS Industry\servizio\installa-servizio-cliente.ps1"

function Lancia([string]$azione, [bool]$ok) {
    $ErrorActionPreference = "Continue"
    $testo = powershell -NoProfile -ExecutionPolicy Bypass -File $script -Azione $azione -ChiavettaProva $Chiavetta 2>&1 | Out-String
    $codice = $LASTEXITCODE
    $ErrorActionPreference = "Stop"
    Write-Host "== $azione, uscita $codice"
    Write-Host $testo
    if ($ok -and $codice -ne 0) { throw "$azione non riuscito" }
    if (-not $ok -and $codice -eq 0) { throw "$azione doveva fallire" }
    return $testo
}

function Controlla {
    if ((Get-Service ters-industry-servizio).Status -ne "Running") { throw "servizio non in esecuzione" }
    if ((Get-Service ters-industry-servizio).StartType -ne "Automatic") { throw "il servizio non parte con Windows" }
    if ((Get-Service ters-industry-rete).Status -ne "Stopped") { throw "la rete e' accesa senza assistenza" }
    $conto = (Get-CimInstance Win32_Service -Filter "Name='ters-industry-rete'").StartName
    if ($conto -ne "NT SERVICE\ters-industry-rete") { throw "account della rete: $conto" }
    foreach ($l in [Environment]::GetFolderPath("CommonDesktopDirectory"), [Environment]::GetFolderPath("CommonPrograms"), [Environment]::GetFolderPath("CommonStartup")) {
        if (-not (Test-Path (Join-Path $l "TERS Industry.lnk"))) { throw "manca il collegamento in $l" }
    }
    # Gli utenti non scrivono da nessuna parte; la rete legge.
    $sidRete = (New-Object Security.Principal.NTAccount "NT SERVICE\ters-industry-rete").Translate([Security.Principal.SecurityIdentifier]).Value
    foreach ($f in @($dest) + @(Get-ChildItem $dest -Recurse | ForEach-Object { $_.FullName })) {
        $regole = (Get-Acl $f).GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier])
        $rete = $false
        foreach ($r in $regole) {
            $sid = $r.IdentityReference.Value
            if ($sid -eq $sidRete) { $rete = $true }
            if ($sid -in "S-1-5-18", "S-1-5-32-544") { continue }
            if (($r.FileSystemRights -band [Security.AccessControl.FileSystemRights]"Write, Delete, ChangePermissions, TakeOwnership") -ne 0) {
                throw "$sid puo' scrivere in $f"
            }
        }
        if (-not $rete) { throw "la rete non legge $f" }
    }
    if (Get-ChildItem $dest -Recurse -Include "key.cbor", "*.key", "root.key" ) { throw "una chiave e' finita nei programmi" }
}

# Si collega come il programma del cliente e legge il primo messaggio.
function LeggiTubo {
    $p = New-Object IO.Pipes.NamedPipeClientStream(".", "TERS-Industry-chat", [IO.Pipes.PipeDirection]::InOut, [IO.Pipes.PipeOptions]::Asynchronous, [Security.Principal.TokenImpersonationLevel]::Impersonation)
    try {
        $p.Connect(20000)
        $r = New-Object byte[] 4096
        $lettura = $p.ReadAsync($r, 0, $r.Length)
        if (-not $lettura.Wait(20000)) { return 0 }
        return $lettura.Result
    } finally { $p.Dispose() }
}

# Avvio dell'assistenza come fa il programma del cliente: la rete deve leggere
# configurazione, certificati e chiavetta e aprire il suo tubo.
function ProvaAvvio {
    icacls $Chiavetta /grant "NT SERVICE\ters-industry-rete:(OI)(CI)M" /T /Q | Out-Null
    $p = New-Object IO.Pipes.NamedPipeClientStream(".", "TERS-Industry-ferma", [IO.Pipes.PipeDirection]::InOut, [IO.Pipes.PipeOptions]::None, [Security.Principal.TokenImpersonationLevel]::Impersonation)
    $p.Connect(5000)
    $b = [Text.Encoding]::ASCII.GetBytes("AVVIA")
    $p.Write($b, 0, $b.Length)
    $r = New-Object byte[] 16
    $n = $p.Read($r, 0, 16)
    $p.Dispose()
    $risposta = [Text.Encoding]::ASCII.GetString($r, 0, $n)
    Write-Host "AVVIA: $risposta"
    if ($risposta -ne "OK") { throw "il servizio non avvia l'assistenza: $risposta" }
    # Al primo avvio Windows crea l'account del servizio: puo' volerci mezzo minuto.
    $inizio = Get-Date
    for ($i = 0; $i -lt 360; $i++) {
        if ((Get-Service ters-industry-rete).Status -eq "Running") { break }
        Start-Sleep -Milliseconds 250
    }
    Write-Host "Rete pronta dopo $([int]((Get-Date) - $inizio).TotalSeconds) secondi."
    Start-Sleep -Seconds 3
    $motivo = Join-Path $env:ProgramData "TERS Industry\rete\ultimo-errore.txt"
    if (Test-Path $motivo) { Write-Host "Ultimo errore della rete: $(Get-Content $motivo -Raw -Encoding UTF8)" }
    # Senza centralino la rete resta accesa e riprova: vuol dire che ha letto tutto.
    if ((Get-Service ters-industry-rete).Status -ne "Running") {
        sc.exe queryex ters-industry-rete | Out-Host
        sc.exe qc ters-industry-rete | Out-Host
        Get-Content (Join-Path $dest "ters-industry-rete.cfg") | Out-Host
        icacls (Join-Path $dest "ters-industry-rete.exe") | Out-Host
        icacls (Join-Path $env:ProgramData "TERS Industry\rete") | Out-Host
        Get-ChildItem (Join-Path $env:ProgramData "TERS Industry\rete") -Recurse | Out-Host
        Get-WinEvent -FilterHashtable @{ LogName = "System", "Application"; StartTime = (Get-Date).AddMinutes(-3) } -ErrorAction SilentlyContinue |
            Where-Object { $_.Message -match "ters|TERS" } | Select-Object -First 12 | Format-List TimeCreated, ProviderName, Id, Message | Out-Host
        # Fuori dal servizio l'errore si legge sul terminale.
        $j = Start-Job { param($d) & "$d\ters-industry-rete.exe" collega --config "$d\ters-industry-rete.cfg" 2>&1 } -ArgumentList $dest
        Wait-Job $j -Timeout 15 | Out-Null
        Receive-Job $j | Out-String | Write-Host
        sc.exe start ters-industry-rete | Out-Host
        Start-Sleep -Seconds 5
        sc.exe queryex ters-industry-rete | Out-Host
        throw "la rete si e' spenta da sola"
    }
    # Il programma si apre, si chiude e si riapre: ogni volta la rete gli parla.
    foreach ($volta in 1, 2) {
        $n = LeggiTubo
        Write-Host "Programma del cliente, volta ${volta}: $n byte dalla rete"
        if ($n -le 0) { throw "la rete non parla con il programma del cliente (volta $volta)" }
    }
}

if (-not (Test-Path $script)) { throw "l'installatore non e' sulla chiavetta" }
Lancia "prima" $true | Out-Null
Controlla
ProvaAvvio
# Con un'assistenza in corso non si aggiorna niente.
$t = Lancia "aggiorna" $false
if ($t -notmatch "assistenza in corso") { throw "manca il motivo del rifiuto" }
$inizio = Get-Date
Stop-Service ters-industry-rete -Force
for ($i = 0; $i -lt 40 -and (Get-Service ters-industry-rete).Status -ne "Stopped"; $i++) { Start-Sleep -Milliseconds 250 }
Write-Host "Rete ferma dopo $([int]((Get-Date) - $inizio).TotalSeconds) secondi, con il server spento."
Add-Content (Join-Path $dest "ters-industry-servizio.cfg") "consenti-secs = 90"
$t = Lancia "aggiorna" $true
if ($t -notmatch "aggiornato") { throw "l'aggiornamento si presenta come prima installazione" }
Controlla
if ((Get-Content (Join-Path $dest "ters-industry-servizio.cfg") -Raw) -notmatch "consenti-secs = 90") { throw "l'aggiornamento ha perso consenti-secs" }
# Manca un file: ci si ferma prima di toccare il PC.
Rename-Item (Join-Path $Chiavetta "TERS Industry\licenza\server.der") "via.der"
Lancia "aggiorna" $false | Out-Null
Controlla
Rename-Item (Join-Path $Chiavetta "TERS Industry\licenza\via.der") "server.der"
Lancia "togli" $true | Out-Null
foreach ($s in "ters-industry-servizio", "ters-industry-rete") {
    if (Get-Service $s -ErrorAction SilentlyContinue) { throw "$s e' rimasto" }
}
if (Test-Path $dest) { throw "la cartella dei programmi e' rimasta: $(Get-ChildItem $dest | Out-String)" }
if (Test-Path (Join-Path $env:ProgramData "TERS Industry")) { throw "la cartella dati e' rimasta" }
if (Test-Path (Join-Path ([Environment]::GetFolderPath("CommonStartup")) "TERS Industry.lnk")) { throw "l'avvio automatico e' rimasto" }
Lancia "togli" $true | Out-Null
Write-Host "Installatore del servizio: installa, aggiorna e toglie."
exit 0
