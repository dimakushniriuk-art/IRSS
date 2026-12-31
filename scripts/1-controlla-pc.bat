@echo off
rem TERS Industry - passo 1: controlla il pacchetto e il PC prima delle prove (solo sviluppo).
rem Non cambia nulla nel sistema: toglie solo il blocco "scaricato da Internet"
rem dai file di questa cartella, cosi' Windows non li ferma a ogni avvio.
cd /d "%~dp0"
powershell -NoProfile -ExecutionPolicy Bypass -Command ^
  "$ok = $true;" ^
  "Write-Host '== Windows:' (Get-CimInstance Win32_OperatingSystem).Caption (Get-CimInstance Win32_OperatingSystem).BuildNumber;" ^
  "Write-Host '== PowerShell:' $PSVersionTable.PSVersion;" ^
  "Get-ChildItem -LiteralPath '%~dp0' -File | Unblock-File;" ^
  "foreach ($f in 'ters-industry-server.exe','ters-industry-client.exe','ters-industry-technician.exe','ters-industry-ca-tool.exe','prova-windows.ps1','programma-chiavetta.ps1','configura-chiavetta.ps1','pin-prova.ps1','configura-chiavetta-cliente.bat','configura-chiavetta-tecnico.bat') { if (Test-Path -LiteralPath ('%~dp0' + $f)) { Write-Host '   OK      ' $f } else { Write-Host '   MANCA   ' $f -ForegroundColor Red; $ok = $false } };" ^
  "$r = Get-NetRoute -DestinationPrefix '0.0.0.0/0' -ErrorAction SilentlyContinue | Sort-Object RouteMetric | Select-Object -First 1;" ^
  "if ($r) { $ip = (Get-NetIPAddress -AddressFamily IPv4 -InterfaceIndex $r.InterfaceIndex | Select-Object -First 1).IPAddress; $p = Get-NetConnectionProfile -InterfaceIndex $r.InterfaceIndex -ErrorAction SilentlyContinue; Write-Host '== Rete:' $p.Name '- profilo' $p.NetworkCategory '- indirizzo' $ip; if ($p.NetworkCategory -eq 'Public') { Write-Host '   Per la prova col cellulare conviene il profilo Privato (Impostazioni, Rete e Internet, Wi-Fi, la tua rete).' -ForegroundColor Yellow } } else { Write-Host '== Rete: nessuna connessione (serve solo per la prova col cellulare)' -ForegroundColor Yellow };" ^
  "$py = Get-Command py, python -ErrorAction SilentlyContinue | Select-Object -First 1;" ^
  "if ($py) { Write-Host '== Python trovato (serve solo per 4-modelli-traduzione):' $py.Source } else { Write-Host '== Python non trovato: serve solo per 4-modelli-traduzione (facoltativo)' };" ^
  "if ($ok) { Write-Host ''; Write-Host 'TUTTO PRONTO. Prossimo passo: 2 e 3 (chiavette, facoltativi) oppure 5-prova-base.' -ForegroundColor Green } else { Write-Host ''; Write-Host 'Mancano file: riscarica il pacchetto ters-industry-prova-windows e estrailo tutto.' -ForegroundColor Red }"
pause
