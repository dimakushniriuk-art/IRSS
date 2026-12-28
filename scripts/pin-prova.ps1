# SOLO SVILUPPO. Genera o riusa un PIN di prova di 6 cifre.
# Il valore resta nel file locale pin-prova\ (fuori da Git). Non si stampa.
# Non mettere un PIN fisso in questo file.

function Get-PinCasuale {
    $bytes = New-Object byte[] 4
    $rng = [System.Security.Cryptography.RandomNumberGenerator]::Create()
    try {
        $rng.GetBytes($bytes)
    } finally {
        $rng.Dispose()
    }
    $n = [BitConverter]::ToUInt32($bytes, 0) % 1000000
    return ('{0:D6}' -f $n)
}

function Get-PinProva {
    param(
        [Parameter(Mandatory = $true)][string]$Cartella,
        [Parameter(Mandatory = $true)][ValidateSet("cliente", "tecnico", "admin")][string]$Ruolo,
        [switch]$ChiaveEsiste
    )
    $dir = Join-Path $Cartella "pin-prova"
    $file = Join-Path $dir "$Ruolo.pin"
    if (Test-Path -LiteralPath $file) {
        $letto = (Get-Content -LiteralPath $file -Raw -ErrorAction Stop).Trim()
        if ($letto -match '^\d{6}$') { return $letto }
    }
    if ($ChiaveEsiste) {
        throw "La chiave di prova c'e' gia' e manca il file PIN locale in pin-prova. Le finestre attuali non chiedono PIN. Per i comandi vecchi che chiedono --pin, rifare la chiave di prova."
    }
    New-Item -ItemType Directory -Force -Path $dir | Out-Null
    $pin = Get-PinCasuale
    $utf8 = New-Object System.Text.UTF8Encoding $false
    [System.IO.File]::WriteAllText($file, $pin, $utf8)
    return $pin
}
