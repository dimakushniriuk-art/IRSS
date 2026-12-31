@echo off
rem TERS Industry - passo 9: chiude centralino, cliente, tecnico e tunnel cloudflared.
powershell -NoProfile -Command "Get-Process ters-industry-server, ters-industry-client, ters-industry-technician, cloudflared -ErrorAction SilentlyContinue | Stop-Process -Force; Write-Host 'Programmi TERS Industry chiusi.'"
pause
