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
    if ($log -notmatch "test result: ok\. 4 passed") { throw "prova utente normale senza esito ok" }
    Attendi-Rete-Ferma
    Avvia-Servizi

    # Servizio muto: installato ma fermo, il completo resta negato.
    sc.exe stop ters-industry-servizio | Out-Host
    Start-Sleep -Seconds 2
    $qMuto = & $svc query | Out-String
    if ($qMuto -notmatch "Stopped") { throw "servizio muto non fermato: $qMuto" }
    $fermaAperto = $false
    try {
        $pipe = New-Object System.IO.Pipes.NamedPipeClientStream(".", "TERS-Industry-ferma", [System.IO.Pipes.PipeDirection]::InOut)
        $pipe.Connect(500)
        $fermaAperto = $pipe.IsConnected
        $pipe.Dispose()
    } catch {
        $fermaAperto = $false
    }
    if ($fermaAperto) { throw "servizio muto: il tubo Ferma risponde ancora" }
    Write-Host "Servizio muto: completo negato."
    sc.exe start ters-industry-servizio | Out-Host
    Start-Sleep -Seconds 2

    cargo test --locked -p ters-industry-rete --features sim-usb --test collega -- --nocapture
    if ((Codice-Nativo) -ne 0) { throw "percorso chiavi simulate" }

    foreach ($nome in @("broker-pronto", "rete-riavviata", "codice-visto", "consent-atteso", "clic-fatto", "chiave-tolta", "rete-spenta")) {
        Remove-Item (Join-Path $scambio $nome) -Force -ErrorAction SilentlyContinue
    }
    $env:TERS_CI_PERCORSO = "1"
    $percorsoLog = Join-Path $scambio "percorso.txt"
    $percorso = Start-Process -FilePath "cargo" -ArgumentList @("test", "--locked", "-p", "ters-industry-rete", "--features", "sim-usb", "--test", "ci_percorso", "--", "--nocapture") -PassThru -NoNewWindow -RedirectStandardOutput $percorsoLog -RedirectStandardError (Join-Path $scambio "percorso-err.txt")
    for ($i = 0; $i -lt 90; $i++) {
        if (Test-Path (Join-Path $scambio "broker-pronto")) { break }
        if ($percorso.HasExited) { break }
        Start-Sleep -Seconds 1
    }
    if (-not (Test-Path (Join-Path $scambio "broker-pronto"))) {
        if (Test-Path $percorsoLog) { Get-Content $percorsoLog -Raw | Write-Host }
        throw "broker del percorso non pronto"
    }
    $usb = (Get-Content (Join-Path $scambio "percorso\usb.txt") -Raw).Trim()
    Copy-Item (Join-Path $scambio "percorso\rete.cfg") (Join-Path $dest "ters-industry-rete.cfg") -Force
    Set-Content -Path (Join-Path $dest "ters-industry-servizio.cfg") -Value "usb = $usb" -Encoding ASCII
    icacls (Join-Path $dest "ters-industry-rete.cfg") /grant "SYSTEM:F" "Administrators:F" "Users:R" | Out-Null
    icacls (Join-Path $scambio "percorso") /grant "SYSTEM:(OI)(CI)RX" "Users:(OI)(CI)RX" "Everyone:(OI)(CI)RX" | Out-Null
    sc.exe stop ters-industry-rete | Out-Host
    sc.exe stop ters-industry-servizio | Out-Host
    Start-Sleep -Seconds 2
    Avvia-Servizi
    Set-Content -Path (Join-Path $scambio "rete-riavviata") -Value "1" -Encoding ASCII

    for ($i = 0; $i -lt 90; $i++) {
        if (Test-Path (Join-Path $scambio "consent-atteso")) { break }
        if ($percorso.HasExited) { break }
        Start-Sleep -Seconds 1
    }
    if (-not (Test-Path (Join-Path $scambio "codice-visto"))) { throw "codice non arrivato al cliente" }
    if (-not (Test-Path (Join-Path $scambio "consent-atteso"))) { throw "Consenti non richiesto" }

    $procConsenti = $null
    for ($i = 0; $i -lt 40; $i++) {
        $procConsenti = Get-CimInstance Win32_Process -Filter "Name='ters-industry-servizio.exe'" |
            Where-Object { $_.CommandLine -match "consenti" } |
            Select-Object -First 1
        if ($procConsenti) { break }
        Start-Sleep -Milliseconds 500
    }
    if (-not $procConsenti) { throw "finestra Consenti non avviata dal servizio" }
    $tok = @"
using System;
using System.Runtime.InteropServices;
public class TokIl {
  [DllImport("kernel32.dll", SetLastError=true)] public static extern IntPtr OpenProcess(uint a, bool b, uint c);
  [DllImport("advapi32.dll", SetLastError=true)] public static extern bool OpenProcessToken(IntPtr p, uint a, out IntPtr t);
  [DllImport("advapi32.dll", SetLastError=true)] public static extern bool GetTokenInformation(IntPtr t, int c, IntPtr b, int n, out int r);
  [DllImport("kernel32.dll")] public static extern bool CloseHandle(IntPtr h);
}
"@
    Add-Type -TypeDefinition $tok
    $hp = [TokIl]::OpenProcess(0x1000, $false, [uint32]$procConsenti.ProcessId)
    if ($hp -eq [IntPtr]::Zero) { throw "processo Consenti non apribile" }
    $ht = [IntPtr]::Zero
    if (-not [TokIl]::OpenProcessToken($hp, 8, [ref]$ht)) { throw "token Consenti" }
    $need = 0
    [void][TokIl]::GetTokenInformation($ht, 25, [IntPtr]::Zero, 0, [ref]$need)
    $buf = [Runtime.InteropServices.Marshal]::AllocHGlobal($need)
    if (-not [TokIl]::GetTokenInformation($ht, 25, $buf, $need, [ref]$need)) { throw "integrita Consenti" }
    $sidPtr = [Runtime.InteropServices.Marshal]::ReadIntPtr($buf)
    $conta = [Runtime.InteropServices.Marshal]::ReadByte($sidPtr, 1)
    $ridPtr = [IntPtr]($sidPtr.ToInt64() + 8 + 4 * ($conta - 1))
    $rid = [Runtime.InteropServices.Marshal]::ReadInt32($ridPtr)
    [Runtime.InteropServices.Marshal]::FreeHGlobal($buf)
    [void][TokIl]::CloseHandle($ht)
    [void][TokIl]::CloseHandle($hp)
    if ($rid -lt 0x3000) { throw "Consenti non e a integrita alta: $rid" }
    Write-Host "Consenti a integrita alta: $rid"

    $click = @"
using System;
using System.Runtime.InteropServices;
public class ClicSim {
  [DllImport("user32.dll")] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern uint SendInput(uint n, INPUT[] i, int s);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L; public int T; public int R; public int B; }
  [StructLayout(LayoutKind.Sequential)] public struct INPUT { public uint type; public MOUSEINPUT mi; }
  [StructLayout(LayoutKind.Sequential)] public struct MOUSEINPUT { public int dx; public int dy; public uint mouseData; public uint dwFlags; public uint time; public IntPtr dwExtraInfo; }
}
"@
    Add-Type -TypeDefinition $click
    $hwnd = [ClicSim]::FindWindow($null, "TERS Industry")
    if ($hwnd -eq [IntPtr]::Zero) { throw "finestra Consenti non trovata" }
    $rect = New-Object ClicSim+RECT
    [void][ClicSim]::GetWindowRect($hwnd, [ref]$rect)
    $x = $rect.L + 70
    $y = $rect.T + 100
    $sx = [Math]::Max([System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Width, 1)
    # SendInput assoluto usa 0..65535.
    Add-Type -AssemblyName System.Windows.Forms
    $w = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Width
    $h = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Height
    $ax = [int]($x * 65535 / $w)
    $ay = [int]($y * 65535 / $h)
    $mv = New-Object ClicSim+INPUT
    $mv.type = 0
    $mv.mi.dx = $ax
    $mv.mi.dy = $ay
    $mv.mi.dwFlags = 0x8001
    $dn = New-Object ClicSim+INPUT
    $dn.type = 0
    $dn.mi.dwFlags = 0x0002
    $up = New-Object ClicSim+INPUT
    $up.type = 0
    $up.mi.dwFlags = 0x0004
    [void][ClicSim]::SendInput(3, @($mv, $dn, $up), [Runtime.InteropServices.Marshal]::SizeOf([type][ClicSim+INPUT]))
    Start-Sleep -Seconds 2
    $ancora = Get-Process -Id $procConsenti.ProcessId -ErrorAction SilentlyContinue
    if ($ancora -and -not $ancora.HasExited) {
        # Un Allow iniettato deve chiudere in rifiuto; se la finestra resta, il clic non e' arrivato.
        Write-Host "Consenti ancora aperta dopo il clic simulato."
    }
    Set-Content -Path (Join-Path $scambio "clic-fatto") -Value "1" -Encoding ASCII

    for ($i = 0; $i -lt 50; $i++) {
        if (Test-Path (Join-Path $scambio "chiave-tolta")) { break }
        Start-Sleep -Seconds 1
    }
    if (-not (Test-Path (Join-Path $scambio "chiave-tolta"))) { throw "chiave non tolta" }
    Attendi-Rete-Ferma
    Set-Content -Path (Join-Path $scambio "rete-spenta") -Value "1" -Encoding ASCII
    $percorso.WaitForExit(60000) | Out-Null
    if (Test-Path $percorsoLog) { Get-Content $percorsoLog -Raw | Write-Host }
    if (-not $percorso.HasExited -or $percorso.ExitCode -ne 0) { throw "percorso codice-chat fallito" }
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
