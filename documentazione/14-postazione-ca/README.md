# Postazione CA

La postazione CA è separata dal centralino. Qui si firmano certificati e revoche; sul centralino si caricano solo file già firmati. La chiave della CA non deve stare sul server.

Comando: `irss-ca-tool postazione --ca DIR --dev`.

Menu: emetti macchina, emetti tecnico, emetti amministratore, rinnova, chiave di riserva, revoca.

Senza `--dev` la postazione rifiuta: la produzione richiede hardware e cerimonia a due persone. Oggi, in laboratorio, si usano le chiavette simulate. PIV e FIDO2 hanno l’interfaccia pronta; `open()` rifiuta senza YubiKey.

## Schermate

Menu della postazione di sviluppo:

![Menu postazione](menu-postazione.png)

Comandi di `irss-ca-tool`, compreso `postazione`:

![Comandi CA](comandi-ca-tool.png)
