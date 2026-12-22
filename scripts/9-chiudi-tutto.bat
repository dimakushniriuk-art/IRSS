@echo off
rem IRSS - passo 9: chiude centralino, cliente, tecnico e tunnel cloudflared.
powershell -NoProfile -Command "Get-Process irss-server, irss-ui-client, irss-ui-tech, cloudflared -ErrorAction SilentlyContinue | Stop-Process -Force; Write-Host 'Programmi IRSS chiusi.'"
pause
