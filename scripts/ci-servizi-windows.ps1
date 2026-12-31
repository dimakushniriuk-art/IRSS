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

cargo build --locked --features ters-industry-servizio/sim-usb,ters-industry-rete/sim-usb -p ters-industry-servizio -p ters-industry-rete -p ters-industry-aiuto
if ((Codice-Nativo) -ne 0) { throw "build servizi" }

Copy-Item "target\debug\ters-industry-servizio.exe" $dest -Force
Copy-Item "target\debug\ters-industry-rete.exe" $dest -Force
Copy-Item "target\debug\ters-industry-aiuto.exe" $dest -Force
Copy-Item "target\debug\ters-industry-aiuto-winlogon.exe" $dest -Force

icacls $dest /inheritance:r /grant:r "SYSTEM:(OI)(CI)F" "Administrators:(OI)(CI)F" "Users:(OI)(CI)RX"
if ((Codice-Nativo) -ne 0) { throw "permessi cartella programmi" }
icacls (Join-Path $dest "ters-industry-servizio.exe") /inheritance:r /grant:r "SYSTEM:F" "Administrators:F" "Users:RX"
icacls (Join-Path $dest "ters-industry-rete.exe") /inheritance:r /grant:r "SYSTEM:F" "Administrators:F" "Users:RX"
icacls (Join-Path $dest "ters-industry-aiuto.exe") /inheritance:r /grant:r "SYSTEM:F" "Administrators:F" "Users:RX"
icacls (Join-Path $dest "ters-industry-aiuto-winlogon.exe") /inheritance:r /grant:r "SYSTEM:F" "Administrators:F" "Users:RX"

$svc = Join-Path $dest "ters-industry-servizio.exe"
$rete = Join-Path $dest "ters-industry-rete.exe"

# Prima dell'installazione il runner e' pulito: "non installato" non e' un errore.
function Pulisci-Prima {
    cmd /c "`"$svc`" remove >nul 2>&1"
    cmd /c "`"$rete`" remove >nul 2>&1"
    $global:LASTEXITCODE = 0
}

function Rimuovi {
    $uscitaSvc = & $svc remove 2>&1 | Out-String
    $codiceSvc = Codice-Nativo
    $uscitaRete = & $rete remove 2>&1 | Out-String
    $codiceRete = Codice-Nativo
    cmd /c "sc.exe stop ters-industry-servizio >nul 2>&1"
    cmd /c "sc.exe stop ters-industry-rete >nul 2>&1"
    cmd /c "sc.exe delete ters-industry-servizio >nul 2>&1"
    cmd /c "sc.exe delete ters-industry-rete >nul 2>&1"
    $svcAssente = $uscitaSvc -match "non installato"
    $reteAssente = $uscitaRete -match "non installato"
    if (($codiceSvc -ne 0 -and -not $svcAssente) -or ($codiceRete -ne 0 -and -not $reteAssente)) {
        throw "rimozione servizio=$codiceSvc rete=$codiceRete $uscitaSvc $uscitaRete"
    }
}

# Solo il servizio SYSTEM. La rete parte su richiesta del cliente, non da questo script.
function Avvia-Servizi {
    sc.exe start ters-industry-servizio | Out-Host
    Start-Sleep -Seconds 3
    $q1 = & $svc query | Out-String
    $q2 = & $rete query | Out-String
    Write-Host "query servizio: $q1"
    Write-Host "query rete: $q2"
    if ($q1 -notmatch "Running") { throw "servizio non avviato: $q1" }
    if ($q2 -match "Running") { throw "rete avviata senza richiesta del cliente: $q2" }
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
    Pulisci-Prima
    & $svc install
    if ((Codice-Nativo) -ne 0) { throw "install servizio" }
    & $rete install
    if ((Codice-Nativo) -ne 0) { throw "install rete" }
    # L'account virtuale esiste solo dopo l'installazione del servizio.
    icacls $dest /grant "NT SERVICE\ters-industry-rete:(OI)(CI)RX" | Out-Null
    if ((Codice-Nativo) -ne 0) { throw "permessi account rete" }
    icacls (Join-Path $dest "ters-industry-rete.exe") /grant "NT SERVICE\ters-industry-rete:RX" | Out-Null
    if ((Codice-Nativo) -ne 0) { throw "permessi eseguibile rete" }

    # Le cartelle dati le chiude l'installazione: qui si controlla, non si aggiusta.
    $dati = Join-Path $env:ProgramData "TERS Industry"
    $attesi = @{
        "$dati"          = @("S-1-5-18", "S-1-5-32-544")
        "$dati\servizio" = @("S-1-5-18", "S-1-5-32-544")
        "$dati\rete"     = @("S-1-5-18", "S-1-5-32-544", "RETE")
    }
    $sidRete = (New-Object Security.Principal.NTAccount "NT SERVICE\ters-industry-rete").Translate([Security.Principal.SecurityIdentifier]).Value
    foreach ($cartella in $attesi.Keys) {
        $acl = Get-Acl $cartella
        if (-not $acl.AreAccessRulesProtected) { throw "$cartella eredita permessi" }
        $trovati = @($acl.GetAccessRules($true, $true, [Security.Principal.SecurityIdentifier]) | ForEach-Object { $_.IdentityReference.Value } | ForEach-Object { if ($_ -eq $sidRete) { "RETE" } else { $_ } } | Sort-Object -Unique)
        $voluti = @($attesi[$cartella] | Sort-Object -Unique)
        Write-Host "Permessi di ${cartella}: $($trovati -join ', ')"
        if (($trovati -join ",") -ne ($voluti -join ",")) { throw "permessi inattesi su $cartella" }
    }

    New-Item -ItemType Directory -Force -Path $scambio | Out-Null
    icacls $scambio /grant "Users:(OI)(CI)M" | Out-Null
    $usbAvvio = Join-Path $scambio "usb-avvio"
    $simAvvio = Join-Path $usbAvvio "TERS-INDUSTRY-SIM"
    New-Item -ItemType Directory -Force -Path $simAvvio | Out-Null
    Set-Content -Path (Join-Path $simAvvio "key.cbor") -Value "ci" -Encoding ASCII
    icacls $usbAvvio /grant "SYSTEM:(OI)(CI)RX" "Users:(OI)(CI)RX" "NT SERVICE\ters-industry-rete:(OI)(CI)RX" | Out-Null
    Set-Content -Path (Join-Path $dest "ters-industry-servizio.cfg") -Value "usb = $usbAvvio" -Encoding ASCII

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
    for ($i = 0; $i -lt 90; $i++) {
        if (Test-Path $fine) { break }
        Start-Sleep -Seconds 1
    }
    if (Test-Path $logUser) { Get-Content $logUser -Raw | Write-Host }
    if (-not (Test-Path $fine)) {
        throw "prova utente normale non finita"
    }
    $esito = (Get-Content $fine -Raw).Trim()
    $log = Get-Content $logUser -Raw
    if ($esito -ne "0") {
        sc.exe queryex ters-industry-rete | Out-Host
        Get-Process ters-industry-rete -ErrorAction SilentlyContinue | Format-List Id,StartTime | Out-Host
        icacls (Join-Path $dest "ters-industry-rete.exe") | Out-Host
        throw "prova utente normale fallita: $esito"
    }
    if ($log -notmatch "\\$user\s") { throw "la prova non girava come utente normale" }
    if ($log -notmatch "test result: ok\. [0-9]+ passed; 0 failed") { throw "prova utente normale senza esito ok" }
    Attendi-Rete-Ferma
    Avvia-Servizi

    # Servizio muto: installato ma fermo. completo_ammesso() deve essere falso.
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
    $env:TERS_CI_MUTO = "1"
    cargo test --locked -p ters-industry-client --features sim-usb --bin ters-industry-client servizio_muto_completo_negato -- --nocapture
    if ((Codice-Nativo) -ne 0) { throw "servizio muto: completo_ammesso non e falso" }
    Remove-Item Env:TERS_CI_MUTO -ErrorAction SilentlyContinue
    Write-Host "Servizio muto: completo_ammesso falso."
    sc.exe start ters-industry-servizio | Out-Host
    Start-Sleep -Seconds 2

    # Assistenza intera sul tubo vero: chat, file, collega, REC, ripresa, blocco, stop.
    $env:TERS_CI_TUBI = "1"
    $esitoTubi = cargo test --locked -p ters-industry-client --features sim-usb --bin ters-industry-client prove_servizio -- --nocapture --test-threads=1 2>&1 | Out-String
    $codiceTubi = Codice-Nativo
    Remove-Item Env:TERS_CI_TUBI -ErrorAction SilentlyContinue
    Write-Host $esitoTubi
    if ($codiceTubi -ne 0) { throw "assistenza intera sul tubo vero" }
    if ($esitoTubi -notmatch "tubo vero di Windows") { throw "la prova non ha usato il tubo vero" }

    foreach ($nome in @("broker-pronto", "rete-riavviata", "codice-visto", "consent-atteso", "clic-fatto", "chiave-tolta", "rete-spenta")) {
        Remove-Item (Join-Path $scambio $nome) -Force -ErrorAction SilentlyContinue
    }
    # Compilato prima: il tempo d'attesa qui sotto e' per la prova, non per cargo.
    cargo test --locked -p ters-industry-rete --features sim-usb --test ci_percorso --no-run
    if ((Codice-Nativo) -ne 0) { throw "compilazione del percorso" }
    $env:TERS_CI_PERCORSO = "1"
    $percorsoLog = Join-Path $scambio "percorso.txt"
    $percorso = Start-Process -FilePath "cargo" -ArgumentList @("test", "--locked", "-p", "ters-industry-rete", "--features", "sim-usb", "--test", "ci_percorso", "--", "--nocapture") -PassThru -NoNewWindow -RedirectStandardOutput $percorsoLog -RedirectStandardError (Join-Path $scambio "percorso-err.txt")
    # Senza leggere subito Handle, PowerShell 5.1 perde il codice d'uscita:
    # ExitCode resta vuoto e una prova riuscita risulta fallita.
    $null = $percorso.Handle
    for ($i = 0; $i -lt 90; $i++) {
        if (Test-Path (Join-Path $scambio "broker-pronto")) { break }
        if ($percorso.HasExited) { break }
        Start-Sleep -Seconds 1
    }
    if (-not (Test-Path (Join-Path $scambio "broker-pronto"))) {
        if (Test-Path $percorsoLog) { Get-Content $percorsoLog -Raw | Write-Host }
        if (Test-Path (Join-Path $scambio "percorso-err.txt")) { Get-Content (Join-Path $scambio "percorso-err.txt") -Raw | Write-Host }
        throw "broker del percorso non pronto"
    }
    $usb = (Get-Content (Join-Path $scambio "percorso\usb.txt") -Raw).Trim()
    Copy-Item (Join-Path $scambio "percorso\rete.cfg") (Join-Path $dest "ters-industry-rete.cfg") -Force
    Set-Content -Path (Join-Path $dest "ters-industry-servizio.cfg") -Value "usb = $usb" -Encoding ASCII
    icacls (Join-Path $dest "ters-industry-rete.cfg") /grant "SYSTEM:F" "Administrators:F" "Users:R" "NT SERVICE\ters-industry-rete:R" | Out-Null
    icacls (Join-Path $scambio "percorso") /grant "SYSTEM:(OI)(CI)RX" "Users:(OI)(CI)RX" "Everyone:(OI)(CI)RX" "NT SERVICE\ters-industry-rete:(OI)(CI)RX" | Out-Null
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
    if (-not (Test-Path (Join-Path $scambio "codice-visto"))) {
        if (Test-Path $percorsoLog) { Get-Content $percorsoLog -Raw | Write-Host }
        if (Test-Path (Join-Path $scambio "percorso-err.txt")) { Get-Content (Join-Path $scambio "percorso-err.txt") -Raw | Write-Host }
        throw "codice non arrivato al cliente"
    }
    if (-not (Test-Path (Join-Path $scambio "consent-atteso"))) {
        if (Test-Path $percorsoLog) { Get-Content $percorsoLog -Raw | Write-Host }
        if (Test-Path (Join-Path $scambio "percorso-err.txt")) { Get-Content (Join-Path $scambio "percorso-err.txt") -Raw | Write-Host }
        throw "Consenti non richiesto"
    }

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

    Add-Type -AssemblyName System.Windows.Forms
    $click = @"
using System;
using System.Runtime.InteropServices;
public class ClicSim {
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindow(string c, string t);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowEx(IntPtr p, IntPtr a, string c, string t);
  [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr h, out RECT r);
  [DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr h);
  [DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(POINT p);
  [DllImport("user32.dll")] public static extern IntPtr GetAncestor(IntPtr h, uint f);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetClassName(IntPtr h, System.Text.StringBuilder s, int n);
  [StructLayout(LayoutKind.Sequential)] public struct POINT { public int X; public int Y; }
  [DllImport("user32.dll", SetLastError=true)] public static extern uint SendInput(uint n, INPUT[] i, int s);
  [DllImport("kernel32.dll", SetLastError=true)] public static extern IntPtr OpenProcess(uint a, bool b, uint c);
  [DllImport("kernel32.dll")] public static extern uint WaitForSingleObject(IntPtr h, uint ms);
  [DllImport("kernel32.dll")] public static extern bool GetExitCodeProcess(IntPtr h, out uint code);
  [DllImport("kernel32.dll")] public static extern bool CloseHandle(IntPtr h);
  [StructLayout(LayoutKind.Sequential)] public struct RECT { public int L; public int T; public int R; public int B; }
  [StructLayout(LayoutKind.Sequential)] public struct INPUT { public uint type; public MOUSEINPUT mi; }
  [StructLayout(LayoutKind.Sequential)] public struct MOUSEINPUT { public int dx; public int dy; public uint mouseData; public uint dwFlags; public uint time; public IntPtr dwExtraInfo; }
  static INPUT Evento(int x, int y, uint f) {
    INPUT i = new INPUT(); i.type = 0; i.mi.dx = x; i.mi.dy = y; i.mi.dwFlags = f; return i;
  }
  public static uint Clic(int x, int y) {
    INPUT[] ev = new INPUT[] { Evento(x, y, 0x8001), Evento(0, 0, 0x0002), Evento(0, 0, 0x0004) };
    return SendInput(3, ev, Marshal.SizeOf(typeof(INPUT)));
  }
}
"@
    Add-Type -TypeDefinition $click
    # PowerShell 5.1 trasforma $null in stringa vuota: FindWindow("", titolo)
    # non trova la classe TERSConsenti. Si cerca classe e titolo.
    $hwnd = [IntPtr]::Zero
    for ($i = 0; $i -lt 40; $i++) {
        $hwnd = [ClicSim]::FindWindow("TERSConsenti", "TERS Industry")
        if ($hwnd -ne [IntPtr]::Zero) { break }
        Start-Sleep -Milliseconds 250
    }
    if ($hwnd -eq [IntPtr]::Zero) { throw "finestra Consenti non trovata" }
    [void][ClicSim]::SetForegroundWindow($hwnd)
    $allow = [ClicSim]::FindWindowEx($hwnd, [IntPtr]::Zero, "BUTTON", "Consenti tutto / Allow all")
    if ($allow -eq [IntPtr]::Zero) { throw "pulsante Allow non trovato" }
    $rect = New-Object ClicSim+RECT
    [void][ClicSim]::GetWindowRect($allow, [ref]$rect)
    $x = [int](($rect.L + $rect.R) / 2)
    $y = [int](($rect.T + $rect.B) / 2)
    Write-Host "Clic Allow: $x,$y rettangolo $($rect.L),$($rect.T),$($rect.R),$($rect.B)"
    $w = [Math]::Max([System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Width, 1)
    $h = [Math]::Max([System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Height, 1)
    $ax = [int]($x * 65535 / $w)
    $ay = [int]($y * 65535 / $h)
    $hpClick = [ClicSim]::OpenProcess(0x101000, $false, [uint32]$procConsenti.ProcessId)
    if ($hpClick -eq [IntPtr]::Zero) { throw "processo Consenti non sincronizzabile" }
    $punto = New-Object ClicSim+POINT
    $punto.X = $x
    $punto.Y = $y
    $sopra = [ClicSim]::GetAncestor([ClicSim]::WindowFromPoint($punto), 2)
    $classe = New-Object System.Text.StringBuilder 256
    [void][ClicSim]::GetClassName($sopra, $classe, 256)
    Write-Host "Punto $x,$y schermo ${w}x${h} rettangolo $($rect.L),$($rect.T),$($rect.R),$($rect.B) finestra sopra: $classe"
    if ($sopra -ne $hwnd) { throw "Consenti e coperta da un'altra finestra: $classe" }
    # I campi si riempiono in C#: in PowerShell "$ev.mi.dx = 1" cambia solo una
    # copia della struttura e partono eventi vuoti.
    # Nei primi 0,7 secondi la finestra ignora ogni clic: qui si prova il rifiuto
    # del clic simulato, non quella protezione.
    Start-Sleep -Milliseconds 1500
    $inviati = [ClicSim]::Clic($ax, $ay)
    Write-Host "Eventi inviati: $inviati"
    if ($inviati -ne 3) { throw "SendInput: inviati $inviati eventi su 3" }
    $attesa = [ClicSim]::WaitForSingleObject($hpClick, 15000)
    $codiceUscita = [uint32]259
    [void][ClicSim]::GetExitCodeProcess($hpClick, [ref]$codiceUscita)
    [void][ClicSim]::CloseHandle($hpClick)
    if ($attesa -ne 0) { throw "clic simulato non arrivato: Consenti ancora aperta" }
    if ([ClicSim]::FindWindow("TERSConsenti", "TERS Industry") -ne [IntPtr]::Zero) {
        throw "clic simulato: la finestra Consenti e ancora aperta"
    }
    if ($codiceUscita -ne 1) { throw "Allow non rifiutato: uscita Consenti $codiceUscita" }
    Write-Host "Clic simulato arrivato: Allow rifiutato."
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
    if (Test-Path (Join-Path $scambio "percorso-err.txt")) { Get-Content (Join-Path $scambio "percorso-err.txt") -Raw | Write-Host }
    if (-not $percorso.HasExited -or $percorso.ExitCode -ne 0) { throw "percorso codice-chat fallito: uscita $($percorso.ExitCode)" }

    # L'aiuto vero: qui parte ad alta integrita' come farebbe il servizio, e una
    # prova che gira come SYSTEM fa la parte della rete.
    cargo test --locked -p ters-industry-aiuto --test ci_aiuto --no-run
    if ((Codice-Nativo) -ne 0) { throw "compilazione prova aiuto" }
    $provaAiuto = Get-ChildItem "target\debug\deps\ci_aiuto-*.exe" | Sort-Object LastWriteTime -Descending | Select-Object -First 1
    if (-not $provaAiuto) { throw "manca ci_aiuto.exe" }
    $logAiuto = Join-Path $scambio "aiuto.txt"
    $cmdAiuto = Join-Path $scambio "aiuto.cmd"
    @("@echo off", "set TERS_CI_AIUTO=1", "`"$($provaAiuto.FullName)`" --nocapture > `"$logAiuto`" 2>&1", "echo uscita %ERRORLEVEL% >> `"$logAiuto`"") | Set-Content -Path $cmdAiuto -Encoding ASCII
    $aiuto = Start-Process -FilePath (Join-Path $dest "ters-industry-aiuto.exe") -PassThru
    $null = $aiuto.Handle
    schtasks /create /tn ters-ci-aiuto /tr "`"$cmdAiuto`"" /sc once /st 23:59 /ru SYSTEM /f | Out-Host
    if ((Codice-Nativo) -ne 0) { throw "attivita prova aiuto" }
    schtasks /run /tn ters-ci-aiuto | Out-Host
    for ($i = 0; $i -lt 60; $i++) {
        if ((Test-Path $logAiuto) -and ((Get-Content $logAiuto -Raw) -match "uscita")) { break }
        Start-Sleep -Seconds 1
    }
    schtasks /delete /tn ters-ci-aiuto /f | Out-Null
    $esitoAiuto = if (Test-Path $logAiuto) { Get-Content $logAiuto -Raw } else { "nessun esito" }
    Write-Host $esitoAiuto
    if ($esitoAiuto -notmatch "test result: ok\. 1 passed") { throw "l'aiuto non manda lo schermo" }
    if (-not $aiuto.WaitForExit(10000)) { $aiuto.Kill(); throw "l'aiuto resta acceso senza la rete" }
    if ($aiuto.ExitCode -ne 0) { throw "uscita dell'aiuto: $($aiuto.ExitCode)" }
    Add-Type -Namespace TersCi -Name Tasti -MemberDefinition '[DllImport("user32.dll")] public static extern short GetAsyncKeyState(int k);'
    if (([TersCi.Tasti]::GetAsyncKeyState(0x10) -band 0x8000) -ne 0) { throw "Maiusc e' rimasto premuto" }
    Write-Host "Aiuto: schermo arrivato, tasti alzati, chiuso con la rete."
    $completa = $true
}
catch {
    $errore = $_
    Write-Host "primo errore: $errore"
    if ($errore.InvocationInfo) { Write-Host $errore.InvocationInfo.PositionMessage }
}
finally {
    if (Test-Path (Join-Path $scambio "percorso.txt")) { Get-Content (Join-Path $scambio "percorso.txt") -Raw | Write-Host }
    if (Test-Path (Join-Path $scambio "percorso-err.txt")) { Get-Content (Join-Path $scambio "percorso-err.txt") -Raw | Write-Host }
    cmd /c "net user tersci /delete >nul 2>&1"
    Remove-Item -Recurse -Force $scambio -ErrorAction SilentlyContinue
    try {
        Rimuovi
        for ($i = 0; $i -lt 40; $i++) {
            $qSvc = sc.exe query ters-industry-servizio 2>&1 | Out-String
            $qRete = sc.exe query ters-industry-rete 2>&1 | Out-String
            $svcVia = $qSvc -notmatch "RUNNING|STOPPED|START_PENDING|STOP_PENDING"
            $reteVia = $qRete -notmatch "RUNNING|STOPPED|START_PENDING|STOP_PENDING"
            if ($svcVia -and $reteVia) { break }
            Start-Sleep -Milliseconds 250
        }
        $qSvc = sc.exe query ters-industry-servizio 2>&1 | Out-String
        $qRete = sc.exe query ters-industry-rete 2>&1 | Out-String
        if ($qSvc -match "RUNNING|STOPPED|START_PENDING|STOP_PENDING") { throw "dopo remove resta il servizio: $qSvc" }
        if ($qRete -match "RUNNING|STOPPED|START_PENDING|STOP_PENDING") { throw "dopo remove resta la rete: $qRete" }
        if (Test-Path (Join-Path ${env:ProgramData} "TERS Industry")) { throw "dopo remove resta la cartella dati" }
    }
    catch {
        $erroreRimozione = $_
        Write-Host "errore rimozione: $erroreRimozione"
        if (-not $errore) { $errore = $erroreRimozione }
    }
}

# Un errore a meta' non deve mai risultare verde.
if ($errore) {
    Write-Host "ERRORE: $errore"
    if ($errore.InvocationInfo) { Write-Host $errore.InvocationInfo.PositionMessage }
    exit 1
}
if (-not $completa) {
    Write-Host "ERRORE: prova interrotta"
    exit 1
}
Write-Host "SERVIZI: tutte le prove completate"
exit 0
