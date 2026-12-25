@echo off
rem TERS - passo 9: chiude centralino, cliente, tecnico e tunnel cloudflared.
powershell -NoProfile -Command "Get-Process ters-server, ters-ui-client, ters-ui-tech, cloudflared -ErrorAction SilentlyContinue | Stop-Process -Force; Write-Host 'Programmi TERS chiusi.'"
pause
