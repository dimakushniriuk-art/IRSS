# Design OS TERS Industry — involucro PowerShell per Windows.
# Uso: powershell -File scripts\design-os.ps1 doctor
param(
    [Parameter(Position = 0)]
    [ValidateSet("setup", "doctor", "backup", "restore", "audit", "test", "visual", "accessibility", "performance", "validate", "update", "report", "status")]
    [string]$Comando = "doctor"
)
$ErrorActionPreference = "Stop"
$root = Split-Path -Parent $PSScriptRoot
$py = Get-Command python -ErrorAction SilentlyContinue
if (-not $py) { $py = Get-Command python3 -ErrorAction SilentlyContinue }
if (-not $py) { $py = Get-Command py -ErrorAction SilentlyContinue }
if (-not $py) { Write-Error "Python non trovato"; exit 1 }
& $py.Source (Join-Path $root "scripts\design-os.py") $Comando
exit $LASTEXITCODE
