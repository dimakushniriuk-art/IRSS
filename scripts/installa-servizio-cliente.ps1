# TERS Industry - installa, aggiorna o toglie il servizio sul PC del cliente.
# SOLO SVILUPPO: chiavi simulate. Non cancella chiavi, rapporti o file ricevuti.
#
# Si avvia dalla chiavetta del cliente con INSTALLA-SERVIZIO.bat o TOGLI-SERVIZIO.bat.
# Cosa installa in C:\Program Files\TERS Industry:
#   - il programma del cliente, con l'icona sul desktop e nel menu Start;
#   - il servizio di Windows, che mostra "Consenti" e fa vedere al tecnico anche
#     le finestre di amministratore;
#   - gli indirizzi e i certificati pubblici della cartella "licenza".
# La chiave resta sulla chiavetta: qui non si copia mai.
param(
    [ValidateSet("prima", "aggiorna", "togli")]
    [string]$Azione = "prima",
    # Cartella "TERS Industry" della chiavetta del cliente.
    [string]$Origine = "",
    # Solo per le prove: cartella che fa da chiavetta, al posto della ricerca.
    [string]$ChiavettaProva = ""
)
$ErrorActionPreference = "Stop"
if ([string]::IsNullOrWhiteSpace($PSScriptRoot)) {
    Write-Host "Non incollare questo file in PowerShell. Avvia INSTALLA-SERVIZIO.bat dalla chiavetta."
    exit 1
}
$io = New-Object Security.Principal.WindowsPrincipal([Security.Principal.WindowsIdentity]::GetCurrent())
if (-not $io.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)) {
    throw "serve l'amministratore: avvia INSTALLA-SERVIZIO.bat / administrator needed: run INSTALLA-SERVIZIO.bat"
}
if ([string]::IsNullOrWhiteSpace($Origine)) { $Origine = Split-Path -Parent $PSScriptRoot }
# "Program Files" si chiede a Windows: la variabile d'ambiente la puo' cambiare chi avvia.
$Dest = Join-Path ([Environment]::GetFolderPath("ProgramFiles")) "TERS Industry"
$Servizi = @("ters-industry-servizio.exe", "ters-industry-rete.exe", "ters-industry-aiuto.exe", "ters-industry-aiuto-winlogon.exe")
$Licenza = @("server.der", "radice.anchor", "revoche.crl")
$Svc = Join-Path $Dest "ters-industry-servizio.exe"
$Rete = Join-Path $Dest "ters-industry-rete.exe"
$Cliente = Join-Path $Dest "ters-industry-client.exe"
$Utf8 = New-Object System.Text.UTF8Encoding $false
$Collegamenti = @(
    (Join-Path ([Environment]::GetFolderPath("CommonDesktopDirectory")) "TERS Industry.lnk"),
    (Join-Path ([Environment]::GetFolderPath("CommonPrograms")) "TERS Industry.lnk"),
    (Join-Path ([Environment]::GetFolderPath("CommonStartup")) "TERS Industry.lnk")
)

function Esegui([string]$exe, [string[]]$argomenti, [string]$errore) {
    $ErrorActionPreference = "Continue"
    $testo = & $exe @argomenti 2>&1 | Out-String
    $codice = $LASTEXITCODE
    $ErrorActionPreference = "Stop"
    if ($codice -ne 0) { throw "$errore ($codice) $testo" }
    return $testo
}

function Installato([string]$nome) {
    return [bool](Get-Service $nome -ErrorAction SilentlyContinue)
}

function InCorso([string]$nome) {
    $s = Get-Service $nome -ErrorAction SilentlyContinue
    return ($s -and $s.Status -ne "Stopped")
}

# I programmi installati in questa cartella, non altri con lo stesso nome.
function ProgrammiVivi {
    return @(Get-Process -Name "ters-industry-*" -ErrorAction SilentlyContinue |
        Where-Object { $_.Path -and $_.Path.StartsWith($Dest + "\", [StringComparison]::OrdinalIgnoreCase) })
}

function Ferma {
    foreach ($s in "ters-industry-servizio", "ters-industry-rete") {
        if (InCorso $s) { Stop-Service $s -Force -ErrorAction SilentlyContinue }
    }
    # "Fermo" arriva un attimo prima che il programma esca: finche' gira il file
    # non si puo' sostituire.
    for ($i = 0; $i -lt 60; $i++) {
        $vivi = ProgrammiVivi
        if ($vivi.Count -eq 0) { return }
        if ($i -eq 20) { $vivi | Stop-Process -Force -ErrorAction SilentlyContinue }
        Start-Sleep -Milliseconds 250
    }
    throw "un programma TERS Industry non si chiude: riavvia il PC e riprova"
}

function ControllaOrigine {
    foreach ($f in $Servizi) {
        if (-not (Test-Path -LiteralPath (Join-Path $Origine "servizio\$f"))) { throw "manca servizio\$f nella cartella $Origine" }
    }
    foreach ($f in "ters-industry-client.exe", "ters-industry-cliente.cfg") {
        if (-not (Test-Path -LiteralPath (Join-Path $Origine $f))) { throw "manca $f nella cartella $Origine" }
    }
    foreach ($f in $Licenza) {
        if (-not (Test-Path -LiteralPath (Join-Path $Origine "licenza\$f"))) { throw "manca licenza\$f nella cartella $Origine" }
    }
}

# Scrivono solo Windows e gli amministratori; gli utenti leggono e avviano. I
# nomi dei gruppi cambiano con la lingua di Windows, i numeri no.
function ChiudiCartella {
    New-Item -ItemType Directory -Force -Path $Dest, (Join-Path $Dest "licenza") | Out-Null
    Esegui "icacls.exe" @($Dest, "/setowner", "*S-1-5-32-544", "/T", "/C", "/Q") "proprietario della cartella" | Out-Null
    Esegui "icacls.exe" @($Dest, "/inheritance:r", "/grant:r", "*S-1-5-18:(OI)(CI)F", "*S-1-5-32-544:(OI)(CI)F", "*S-1-5-32-545:(OI)(CI)RX") "permessi della cartella" | Out-Null
    # I file gia' presenti riprendono i permessi della cartella.
    Esegui "icacls.exe" @((Join-Path $Dest "*"), "/reset", "/T", "/C", "/Q") "permessi dei file" | Out-Null
}

# Il servizio di rete ha un account suo, che nasce con l'installazione.
function ApriAllaRete {
    Esegui "icacls.exe" @($Dest, "/grant", "NT SERVICE\ters-industry-rete:(OI)(CI)RX") "permessi del servizio di rete" | Out-Null
}

function ScriviConfigurazioni {
    $cfg = Get-Content -LiteralPath (Join-Path $Origine "ters-industry-cliente.cfg") -Encoding UTF8
    [IO.File]::WriteAllText((Join-Path $Dest "ters-industry-cliente.cfg"), (($cfg -join "`r`n") + "`r`n"), $Utf8)
    $server = $cfg | Where-Object { $_ -match "^\s*server\s*=" } | Select-Object -First 1
    if (-not $server) { throw "ters-industry-cliente.cfg non ha l'indirizzo del server" }
    $proxy = @($cfg | Where-Object { $_ -match "^\s*proxy\s*=" } | Select-Object -First 1)
    $usb = "auto"
    if ($ChiavettaProva) { $usb = $ChiavettaProva }
    $rete = @(
        "# Servizio di rete TERS Industry. Scritto da installa-servizio-cliente.ps1.",
        $server.Trim()) + $proxy + @(
        "cert-server = licenza\server.der",
        "radice = licenza\radice.anchor",
        "revoche = licenza\revoche.crl",
        "usb = $usb"
    )
    [IO.File]::WriteAllText((Join-Path $Dest "ters-industry-rete.cfg"), (($rete -join "`r`n") + "`r`n"), $Utf8)
    $svcCfg = Join-Path $Dest "ters-industry-servizio.cfg"
    # Il tempo della finestra Consenti scelto dall'IT resta com'e'.
    $attesa = @()
    if (Test-Path -LiteralPath $svcCfg) {
        $attesa = @(Get-Content -LiteralPath $svcCfg -Encoding UTF8 | Where-Object { $_ -match "^\s*consenti-secs\s*=" } | Select-Object -First 1)
    }
    [IO.File]::WriteAllText($svcCfg, ((@("usb = $usb") + $attesa) -join "`r`n") + "`r`n", $Utf8)
}

function CopiaProgrammi {
    foreach ($f in $Servizi) {
        Copy-Item -LiteralPath (Join-Path $Origine "servizio\$f") -Destination (Join-Path $Dest $f) -Force
    }
    Copy-Item -LiteralPath (Join-Path $Origine "ters-industry-client.exe") -Destination $Cliente -Force
    foreach ($f in $Licenza) {
        Copy-Item -LiteralPath (Join-Path $Origine "licenza\$f") -Destination (Join-Path $Dest "licenza\$f") -Force
    }
    $togli = Join-Path $Origine "servizio\installa-servizio-cliente.ps1"
    if (Test-Path -LiteralPath $togli) { Copy-Item -LiteralPath $togli -Destination $Dest -Force }
    ScriviConfigurazioni
}

function CreaCollegamenti {
    $shell = New-Object -ComObject WScript.Shell
    foreach ($l in $Collegamenti) {
        $c = $shell.CreateShortcut($l)
        $c.TargetPath = $Cliente
        $c.WorkingDirectory = $Dest
        $c.Description = "TERS Industry"
        # All'accesso il programma si apre solo se un'assistenza riprende dopo
        # un riavvio. Altrimenti si chiude senza farsi vedere.
        if ($l -eq $Collegamenti[2]) { $c.Arguments = "dopo-riavvio" }
        $c.Save()
    }
}

function AvviaServizio {
    Start-Service ters-industry-servizio
    for ($i = 0; $i -lt 40; $i++) {
        if ((Get-Service ters-industry-servizio).Status -eq "Running" -and (Test-Path "\\.\pipe\TERS-Industry-ferma")) { return }
        Start-Sleep -Milliseconds 250
    }
    throw "il servizio installato non risponde"
}

function InstallaServizi {
    if (-not (Installato "ters-industry-servizio")) {
        Esegui $Svc @("install") "installazione del servizio non riuscita" | Out-Null
    }
    if (-not (Installato "ters-industry-rete")) {
        Esegui $Rete @("install") "installazione del servizio di rete non riuscita" | Out-Null
    }
    ApriAllaRete
    # Se cade riparte da solo.
    Esegui "sc.exe" @("failure", "ters-industry-servizio", "reset=", "60", "actions=", "restart/5000") "ripartenza automatica" | Out-Null
}

function TogliTutto {
    Ferma
    $errori = @()
    foreach ($c in @(@($Svc, "ters-industry-servizio"), @($Rete, "ters-industry-rete"))) {
        if (-not (Installato $c[1])) { continue }
        try {
            if (Test-Path -LiteralPath $c[0]) { Esegui $c[0] @("remove") "rimozione di $($c[1])" | Out-Null }
            else { Esegui "sc.exe" @("delete", $c[1]) "rimozione di $($c[1])" | Out-Null }
        } catch { $errori += "$_" }
    }
    foreach ($l in $Collegamenti) { Remove-Item -LiteralPath $l -Force -ErrorAction SilentlyContinue }
    if ($errori.Count -gt 0) { throw ($errori -join "`n") }
    # Solo cio' che questo script ha messo.
    $nostri = $Servizi + @("ters-industry-client.exe", "ters-industry-cliente.cfg", "ters-industry-rete.cfg", "ters-industry-servizio.cfg", "installa-servizio-cliente.ps1", "in-esecuzione")
    foreach ($f in $nostri) { Remove-Item -LiteralPath (Join-Path $Dest $f) -Force -ErrorAction SilentlyContinue }
    foreach ($f in $Licenza) { Remove-Item -LiteralPath (Join-Path $Dest "licenza\$f") -Force -ErrorAction SilentlyContinue }
    foreach ($d in (Join-Path $Dest "licenza"), $Dest) {
        if ((Test-Path -LiteralPath $d) -and -not (Get-ChildItem -LiteralPath $d -Force)) { Remove-Item -LiteralPath $d -Force }
    }
}

switch ($Azione) {
    "togli" {
        TogliTutto
        Write-Host "TERS Industry: servizio e programma tolti da questo PC. Rapporti e file ricevuti restano nei Documenti."
    }
    default {
        ControllaOrigine
        if (InCorso "ters-industry-rete") {
            throw "c'e' un'assistenza in corso: chiudila e riprova / support session in progress: end it and try again"
        }
        $nuova = -not (Installato "ters-industry-servizio")
        try {
            Ferma
            ChiudiCartella
            CopiaProgrammi
            InstallaServizi
            CreaCollegamenti
            AvviaServizio
        } catch {
            $perche = $_
            # Una prima installazione a meta' non resta sul PC.
            if ($nuova) {
                try { TogliTutto } catch { Write-Host "Pulizia non completa: $_" }
            }
            throw $perche
        }
        if ($nuova) {
            Write-Host "TERS Industry: servizio installato. Il programma e' sul desktop."
        } else {
            Write-Host "TERS Industry: servizio aggiornato."
        }
        Write-Host "Per l'assistenza lascia la chiavetta inserita."
    }
}
exit 0
