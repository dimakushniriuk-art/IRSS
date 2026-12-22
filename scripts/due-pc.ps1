# IRSS - prova su due PC nella stessa rete Wi-Fi (solo sviluppo).
#
# Il centralino gira sul PC del tecnico. Le chiavette, gia' programmate,
# ricevono il programma e i file di fiducia. Poi:
#   PC del tecnico: AVVIA-SERVER.bat, poi AVVIA-TECNICO.bat dalla chiavetta
#   PC del cliente: inserire la chiavetta e AVVIA-CLIENTE.bat
#
# Azioni:
#   prepara   copia i programmi sulle due chiavette (o cartelle di prova)
#   server    avvia il centralino in rete e aggiorna le chiavette inserite
#   aggiorna  ricopia certificato, revoche e indirizzo sulle chiavette
#   cliente   avvia la finestra del cliente dalla chiavetta
#   tecnico   avvia la finestra del tecnico dalla chiavetta
#   chiudi    ferma centralino, cliente e tecnico
#
# Prove senza chiavette:
#   -CartellaCliente DIR -CartellaTecnico DIR
param(
    [Parameter(Mandatory = $true)]
    [ValidateSet("prepara", "server", "aggiorna", "cliente", "tecnico", "chiudi")]
    [string]$Azione,
    [string]$CartellaCliente = "",
    [string]$CartellaTecnico = "",
    [switch]$SenzaFirewall,
    [switch]$SenzaElevazione,
    [switch]$SenzaTelefono
)
$ErrorActionPreference = "Stop"
# I .bat leggono lo stdout: un throw da solo finisce sullo stderr e in CI non si vede.
trap {
    Write-Host $_
    exit 1
}
$B = $PSScriptRoot
$Prova = Join-Path $env:USERPROFILE "IRSS-prova"
$DuePc = Join-Path $env:USERPROFILE "IRSS-due-pc"
$Ca = Join-Path $Prova "ca"
$Porta = 4433
$PortaMedia = 3478
$NomeFw = "IRSS due PC UDP 4433"
$NomeFwMedia = "IRSS due PC UDP 3478"

function Scrivi-Cfg([string]$percorso, [string[]]$righe) {
    $utf8 = New-Object System.Text.UTF8Encoding $false
    [System.IO.File]::WriteAllLines($percorso, $righe, $utf8)
}
function Q([string]$s) { '"' + $s + '"' }
function Esegui([string]$exe, [string[]]$argomenti) {
    $ErrorActionPreference = "Continue"
    & $exe @argomenti
    if ($LASTEXITCODE -ne 0) { throw "$(Split-Path $exe -Leaf) non riuscito (codice $LASTEXITCODE)" }
}
function Serve-Admin {
    if ($SenzaElevazione -or $SenzaFirewall) { return }
    $id = [Security.Principal.WindowsIdentity]::GetCurrent()
    $p = New-Object Security.Principal.WindowsPrincipal($id)
    if ($p.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) { return }
    $arg = "-NoProfile -ExecutionPolicy Bypass -File `"$PSCommandPath`" -Azione $Azione"
    if ($CartellaCliente) { $arg += " -CartellaCliente `"$CartellaCliente`"" }
    if ($CartellaTecnico) { $arg += " -CartellaTecnico `"$CartellaTecnico`"" }
    Start-Process -FilePath "powershell.exe" -Verb RunAs -ArgumentList $arg | Out-Null
    exit 0
}
function Ip-Lan {
    $rotta = Get-NetRoute -DestinationPrefix "0.0.0.0/0" -ErrorAction SilentlyContinue |
        Sort-Object RouteMetric | Select-Object -First 1
    if (-not $rotta) { throw "nessuna rete: collega questo PC al Wi-Fi" }
    $ip = (Get-NetIPAddress -AddressFamily IPv4 -InterfaceIndex $rotta.InterfaceIndex |
        Where-Object { $_.IPAddress -notlike "169.254.*" } | Select-Object -First 1).IPAddress
    if (-not $ip) { throw "indirizzo di questo PC sulla rete non trovato" }
    $profilo = Get-NetConnectionProfile -InterfaceIndex $rotta.InterfaceIndex -ErrorAction SilentlyContinue
    return @{ Ip = $ip; Profilo = $profilo }
}
function Radici-Usb {
    $out = @()
    foreach ($c in [char[]]([char]'D'..[char]'Z')) {
        $r = "${c}:\"
        if (Test-Path $r) { $out += $r }
    }
    return $out
}
function Trova-Chiave([string]$certRel, [string]$cartella) {
    if ($cartella) {
        if (-not (Test-Path (Join-Path $cartella $certRel))) {
            throw "in $cartella manca $certRel"
        }
        return (Resolve-Path $cartella).Path.TrimEnd('\') + '\'
    }
    $trovate = @()
    foreach ($r in Radici-Usb) {
        if (Test-Path (Join-Path $r $certRel)) { $trovate += $r }
    }
    if ($trovate.Count -eq 0) { return $null }
    if ($trovate.Count -gt 1) { throw "piu' chiavette con $certRel : $($trovate -join ', ')" }
    return $trovate[0]
}
function Copia-Se([string]$da, [string]$a) {
    if (Test-Path $da) { Copy-Item -Force $da $a }
}
function Prepara-Cartella-Server {
    New-Item -ItemType Directory -Force $DuePc | Out-Null
    New-Item -ItemType Directory -Force (Join-Path $DuePc "dati") | Out-Null
    foreach ($f in "irss-server.exe", "irss-ca-tool.exe", "due-pc.ps1",
        "AVVIA-SERVER.bat", "AGGIORNA-CHIAVI.bat", "CHIUDI-DUE-PC.bat", "PREPARA-DUE-PC.bat") {
        $src = Join-Path $B $f
        if (Test-Path $src) { Copy-Item -Force $src $DuePc }
    }
    $leggimi = Join-Path $B "LEGGIMI-due-pc.md"
    if (-not (Test-Path $leggimi)) { $leggimi = Join-Path $B "..\docs\due-pc.md" }
    if (Test-Path $leggimi) { Copy-Item -Force $leggimi (Join-Path $DuePc "LEGGIMI-due-pc.md") }
}
function File-Fiducia {
    @{
        Radice  = Join-Path $Ca "radice.anchor"
        Revoche = Join-Path $Ca "revoche.crl"
        Cert    = Join-Path $DuePc "server.der"
        Indirizzo = Join-Path $DuePc "server.txt"
        Registri = Join-Path $Ca "registri.pub"
    }
}
function Copia-Fiducia([string]$dest) {
    $f = File-Fiducia
    if (-not (Test-Path $f.Radice)) { throw "manca $($f.Radice): programma prima le chiavette" }
    New-Item -ItemType Directory -Force $dest | Out-Null
    Copy-Item -Force $f.Radice (Join-Path $dest "radice.anchor")
    if (Test-Path $f.Revoche) { Copy-Item -Force $f.Revoche (Join-Path $dest "revoche.crl") }
    if (Test-Path $f.Cert) { Copy-Item -Force $f.Cert (Join-Path $dest "server.der") }
    if (Test-Path $f.Indirizzo) { Copy-Item -Force $f.Indirizzo (Join-Path $dest "server.txt") }
    Copia-Se $f.Registri (Join-Path $dest "registri.pub")
}
function Aggiorna-Chiavette {
    $cli = Trova-Chiave "IRSS-SIM\machine.cert" $CartellaCliente
    $tec = Trova-Chiave "IRSS-SIM\technician.cert" $CartellaTecnico
    $n = 0
    if ($cli) {
        Copia-Fiducia (Join-Path $cli "IRSS-CLIENTE")
        Write-Host "Aggiornata la chiavetta del cliente: $cli"
        $n++
    } else {
        Write-Host "Chiavetta del cliente non inserita: dopo, inseriscila e lancia AGGIORNA-CHIAVI.bat" -ForegroundColor Yellow
    }
    if ($tec) {
        Copia-Fiducia (Join-Path $tec "IRSS-TECNICO")
        Write-Host "Aggiornata la chiavetta del tecnico: $tec"
        $n++
    } else {
        Write-Host "Chiavetta del tecnico non inserita: dopo, inseriscila e lancia AGGIORNA-CHIAVI.bat" -ForegroundColor Yellow
    }
    return $n
}
function Apri-Firewall {
    if ($SenzaFirewall) { return }
    netsh advfirewall firewall delete rule name="$NomeFw" | Out-Null
    $null = netsh advfirewall firewall add rule name="$NomeFw" dir=in action=allow protocol=UDP localport=$Porta profile=private
    if ($LASTEXITCODE -ne 0) { throw "regola del firewall non creata" }
    Write-Host "Firewall: consentito UDP $Porta sulle reti private."
    if (-not $SenzaTelefono) {
        netsh advfirewall firewall delete rule name="$NomeFwMedia" | Out-Null
        $null = netsh advfirewall firewall add rule name="$NomeFwMedia" dir=in action=allow protocol=UDP localport=$PortaMedia profile=private
        if ($LASTEXITCODE -ne 0) { throw "regola del firewall per il cellulare non creata" }
        Write-Host "Firewall: consentito UDP $PortaMedia (video e audio del cellulare) sulle reti private."
    }
}
function Trova-Cloudflared {
    foreach ($p in @(
            (Join-Path $B "cloudflared.exe"),
            (Join-Path $DuePc "cloudflared.exe"),
            (Join-Path $Prova "cloudflared.exe")
        )) {
        if (Test-Path $p) { return $p }
    }
    $nelPath = Get-Command cloudflared -ErrorAction SilentlyContinue
    if ($nelPath) { return $nelPath.Source }
    $dest = Join-Path $Prova "cloudflared.exe"
    Write-Host "== Scarico cloudflared (Cloudflare, GitHub ufficiale)"
    [Net.ServicePointManager]::SecurityProtocol = [Net.SecurityProtocolType]::Tls12
    Invoke-WebRequest -UseBasicParsing -OutFile $dest `
        "https://github.com/cloudflare/cloudflared/releases/latest/download/cloudflared-windows-amd64.exe"
    return $dest
}
function Avvia-Pagina-Telefono {
    Get-Process cloudflared -ErrorAction SilentlyContinue | Stop-Process -Force
    $Cf = Trova-Cloudflared
    $CfLog = Join-Path $DuePc "cloudflared.log"
    Remove-Item -ErrorAction SilentlyContinue $CfLog
    Write-Host "== Avvio del tunnel HTTPS temporaneo per la pagina del cellulare"
    Start-Process -FilePath $Cf -WorkingDirectory $DuePc -WindowStyle Minimized -ArgumentList @(
        "tunnel", "--no-autoupdate", "--logfile", (Q $CfLog), "--url", "http://127.0.0.1:8443")
    $pagina = $null
    for ($i = 0; $i -lt 60 -and -not $pagina; $i++) {
        Start-Sleep -Milliseconds 500
        if (Test-Path $CfLog) {
            $t = [regex]::Match((Get-Content -Raw $CfLog), "https://[a-z0-9-]+\.trycloudflare\.com")
            if ($t.Success) { $pagina = $t.Value }
        }
    }
    if (-not $pagina) { throw "tunnel HTTPS del cellulare non partito: vedi $CfLog" }
    Write-Host "== Pagina del telefono: $pagina/t"
    return $pagina
}
function Scrivi-Cfg-Avvio([string]$ruolo, [string]$cartellaProg, [string]$radiceUsb) {
    $ind = Join-Path $cartellaProg "server.txt"
    if (-not (Test-Path $ind)) {
        throw "manca server.txt. Sul PC del tecnico: inserisci questa chiavetta, lancia AVVIA-SERVER.bat (o AGGIORNA-CHIAVI.bat), poi rimettila qui."
    }
    foreach ($f in "server.der", "radice.anchor", "revoche.crl") {
        if (-not (Test-Path (Join-Path $cartellaProg $f))) {
            throw "manca $f in $cartellaProg. Rilancia PREPARA-DUE-PC.bat e poi AVVIA-SERVER.bat con la chiavetta inserita."
        }
    }
    $server = (Get-Content -Raw $ind).Trim()
    if ($server -notmatch '^\d+\.\d+\.\d+\.\d+:\d+$') { throw "server.txt non valido: $server" }
    $righe = @(
        "# Scritto da due-pc.ps1",
        "server = $server",
        "cert-server = server.der",
        "radice = radice.anchor",
        "revoche = revoche.crl",
        "chiave = $radiceUsb"
    )
    if (Test-Path (Join-Path $cartellaProg "registri.pub")) {
        $righe += "chiave-registri = registri.pub"
    }
    if ($ruolo -eq "tecnico") {
        $modelli = Join-Path $Prova "modelli-traduzione"
        if (Test-Path $modelli) { $righe += "modelli = $modelli" }
        $righe += "lingua = it"
        Scrivi-Cfg (Join-Path $cartellaProg "irss-tecnico.cfg") $righe
    } else {
        $righe += "lingua = en"
        Scrivi-Cfg (Join-Path $cartellaProg "irss-cliente.cfg") $righe
    }
    return $server
}

switch ($Azione) {
    "chiudi" {
        Get-Process irss-server, irss-ui-client, irss-ui-tech, cloudflared -ErrorAction SilentlyContinue | Stop-Process -Force
        Write-Host "Programmi IRSS chiusi."
        return
    }
    "prepara" {
        if (-not (Test-Path (Join-Path $Ca "radice.anchor"))) {
            throw "CA di sviluppo non trovata in $Ca. Prima programma le chiavette con 2-chiavetta-cliente.bat e 3-chiavetta-tecnico.bat."
        }
        foreach ($f in "irss-ui-client.exe", "irss-ui-tech.exe", "irss-server.exe", "irss-ca-tool.exe") {
            if (-not (Test-Path (Join-Path $B $f))) { throw "manca $f in $B. Estrai tutto il pacchetto irss-prova-windows." }
        }
        $cli = Trova-Chiave "IRSS-SIM\machine.cert" $CartellaCliente
        $tec = Trova-Chiave "IRSS-SIM\technician.cert" $CartellaTecnico
        if (-not $cli) { throw "chiavetta del cliente non trovata. Inseriscila (deve contenere IRSS-SIM\machine.cert)." }
        if (-not $tec) { throw "chiavetta del tecnico non trovata. Inseriscila (deve contenere IRSS-SIM\technician.cert)." }
        Prepara-Cartella-Server
        $caTool = Join-Path $B "irss-ca-tool.exe"
        Push-Location $Prova
        Esegui $caTool @("revoca", "--ca", "ca")
        Pop-Location

        $destCli = Join-Path $cli "IRSS-CLIENTE"
        $destTec = Join-Path $tec "IRSS-TECNICO"
        New-Item -ItemType Directory -Force $destCli | Out-Null
        New-Item -ItemType Directory -Force $destTec | Out-Null
        Copy-Item -Force (Join-Path $B "irss-ui-client.exe") $destCli
        Copy-Item -Force (Join-Path $B "irss-ui-tech.exe") $destTec
        Copy-Item -Force (Join-Path $B "due-pc.ps1") $destCli
        Copy-Item -Force (Join-Path $B "due-pc.ps1") $destTec
        Copy-Item -Force (Join-Path $B "AVVIA-CLIENTE.bat") $destCli
        Copy-Item -Force (Join-Path $B "AVVIA-TECNICO.bat") $destTec
        Copia-Fiducia $destCli
        Copia-Fiducia $destTec
        Get-ChildItem $destCli, $destTec -File | Unblock-File -ErrorAction SilentlyContinue
        Write-Host ""
        Write-Host "Chiavetta cliente pronta:  $destCli"
        Write-Host "Chiavetta tecnico pronta:  $destTec"
        Write-Host "Centralino (questo PC):    $DuePc"
        Write-Host ""
        Write-Host "Prossimo passo: lascia le due chiavette in QUESTO PC e lancia AVVIA-SERVER.bat"
        return
    }
    "aggiorna" {
        if (-not (Test-Path (Join-Path $DuePc "server.der"))) {
            throw "centralino non ancora avviato: lancia prima AVVIA-SERVER.bat"
        }
        if (-not (Test-Path (Join-Path $DuePc "server.txt"))) {
            throw "manca server.txt: rilancia AVVIA-SERVER.bat"
        }
        $n = Aggiorna-Chiavette
        if ($n -eq 0) { throw "nessuna chiavetta IRSS inserita" }
        return
    }
    "server" {
        Serve-Admin
        Prepara-Cartella-Server
        if (-not (Test-Path (Join-Path $Ca "radice.anchor"))) {
            throw "CA di sviluppo non trovata in $Ca. Prima programma le chiavette."
        }
        $serverExe = Join-Path $DuePc "irss-server.exe"
        if (-not (Test-Path $serverExe)) { $serverExe = Join-Path $B "irss-server.exe" }
        $caTool = Join-Path $DuePc "irss-ca-tool.exe"
        if (-not (Test-Path $caTool)) { $caTool = Join-Path $B "irss-ca-tool.exe" }
        if (-not (Test-Path $serverExe)) { throw "manca irss-server.exe" }

        $rete = Ip-Lan
        Write-Host "== Questo PC in rete: $($rete.Ip)  porta UDP $Porta"
        if ($rete.Profilo -and $rete.Profilo.NetworkCategory -eq "Public") {
            Write-Host "La rete e' Pubblica: il firewall puo' bloccare il cliente. Impostazioni, Rete e Internet, Wi-Fi, la tua rete, Rete privata." -ForegroundColor Yellow
        }

        Push-Location $Prova
        Esegui $caTool @("revoca", "--ca", "ca")
        Pop-Location

        Get-Process irss-server, cloudflared -ErrorAction SilentlyContinue | Stop-Process -Force
        Start-Sleep -Milliseconds 400
        Apri-Firewall

        $ExtraServer = @()
        if (-not $SenzaTelefono) {
            $Pagina = Avvia-Pagina-Telefono
            $ExtraServer = @(
                "--web", "127.0.0.1:8443",
                "--web-indirizzo", $Pagina,
                "--media", "0.0.0.0:$PortaMedia",
                "--media-pubblico", "$($rete.Ip):$PortaMedia"
            )
        }

        $cert = Join-Path $DuePc "server.der"
        $chiave = Join-Path $DuePc "server.key"
        Start-Process -FilePath $serverExe -WorkingDirectory $DuePc -ArgumentList (@(
            "avvia", "--ascolta", "0.0.0.0:$Porta",
            "--cert-server", (Q $cert),
            "--chiave-server", (Q $chiave),
            "--radice", (Q (Join-Path $Ca "radice.anchor")),
            "--revoche", (Q (Join-Path $Ca "revoche.crl")),
            "--dati", (Q (Join-Path $DuePc "dati"))
        ) + $ExtraServer)
        $ok = $false
        for ($i = 0; $i -lt 50; $i++) {
            Start-Sleep -Milliseconds 200
            if ((Test-Path $cert) -and (Get-Process irss-server -ErrorAction SilentlyContinue)) { $ok = $true; break }
        }
        if (-not $ok) { throw "il centralino non e' partito" }
        Scrivi-Cfg (Join-Path $DuePc "server.txt") @("$($rete.Ip):$Porta")
        Write-Host "Centralino in ascolto su $($rete.Ip):$Porta"
        Write-Host "Certificato stabile: $cert  (la chiave resta solo in $chiave, mai sulle chiavette)"
        Write-Host ""
        Aggiorna-Chiavette | Out-Null
        Write-Host ""
        Write-Host "Ora:"
        Write-Host "  1. Togli la chiavetta del CLIENTE, mettila nel PC cliente (stesso Wi-Fi), apri IRSS-CLIENTE\AVVIA-CLIENTE.bat"
        Write-Host "  2. Su questo PC lascia la chiavetta del TECNICO e apri IRSS-TECNICO\AVVIA-TECNICO.bat"
        Write-Host "  3. Cliente: PIN 123456. Tecnico: PIN 222222. Poi codice, Connect, ACCEPT."
        if (-not $SenzaTelefono) {
            Write-Host "  4. Cellulare (stesso Wi-Fi): sul cliente Connect phone, oppure sul tecnico Show the QR to the customer."
            Write-Host "     Il QR compare sul PC del cliente. Il telefono inquadra il QR e apre la pagina."
        }
        Write-Host "Per fermare tutto: CHIUDI-DUE-PC.bat"
        return
    }
    "cliente" {
        $cartella = $B
        $radice = Split-Path $cartella -Parent
        if (-not $radice.EndsWith("\")) { $radice = $radice + "\" }
        if (-not (Test-Path (Join-Path $radice "IRSS-SIM\machine.cert"))) {
            throw "AVVIA-CLIENTE.bat va lanciato dalla chiavetta del cliente, cartella IRSS-CLIENTE. Prima PREPARA-DUE-PC.bat sul PC del tecnico."
        }
        $exe = Join-Path $cartella "irss-ui-client.exe"
        if (-not (Test-Path $exe)) { throw "manca irss-ui-client.exe sulla chiavetta. Rilancia PREPARA-DUE-PC.bat." }
        Get-ChildItem $cartella -File | Unblock-File -ErrorAction SilentlyContinue
        $server = Scrivi-Cfg-Avvio "cliente" $cartella $radice
        Write-Host "Cliente verso $server  chiave $radice"
        Write-Host "PIN di prova: 123456"
        Start-Process -FilePath $exe -WorkingDirectory $cartella -ArgumentList @(
            "finestra", "--config", (Q (Join-Path $cartella "irss-cliente.cfg")))
        return
    }
    "tecnico" {
        $cartella = $B
        $radice = Split-Path $cartella -Parent
        if (-not $radice.EndsWith("\")) { $radice = $radice + "\" }
        if (-not (Test-Path (Join-Path $radice "IRSS-SIM\technician.cert"))) {
            throw "AVVIA-TECNICO.bat va lanciato dalla chiavetta del tecnico, cartella IRSS-TECNICO. Prima PREPARA-DUE-PC.bat sul PC del tecnico."
        }
        $exe = Join-Path $cartella "irss-ui-tech.exe"
        if (-not (Test-Path $exe)) { throw "manca irss-ui-tech.exe sulla chiavetta. Rilancia PREPARA-DUE-PC.bat." }
        Get-ChildItem $cartella -File | Unblock-File -ErrorAction SilentlyContinue
        $server = Scrivi-Cfg-Avvio "tecnico" $cartella $radice
        Write-Host "Tecnico verso $server  chiave $radice"
        Write-Host "PIN di prova: 222222"
        Start-Process -FilePath $exe -WorkingDirectory $cartella -ArgumentList @(
            "finestra", "--config", (Q (Join-Path $cartella "irss-tecnico.cfg")))
        return
    }
}
