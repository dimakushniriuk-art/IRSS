# CA e chiavette USB

La CA IRSS firma i certificati delle macchine, dei tecnici e dell’amministratore della console. Ogni sessione parte solo se la chiave è presente e il certificato è valido, non revocato e firmato dalla CA attesa.

In laboratorio si usa la CA di sviluppo (`irss-ca-tool init --ca DIR --dev`) e chiavette simulate (`sim-usb`). La simulazione non entra nei rilasci. In produzione le chiavi vere restano dietro `HwKey` / `TechKey`; senza YubiKey `open()` rifiuta.

## Cosa fa

- Crea la CA di sviluppo e l’elenco di revoca.
- Prepara una chiavetta: chiave, PIN, certificato.
- Emette certificati macchina, tecnico e amministratore.
- Rinnova, emette una chiave di riserva, revoca.
- Apre i registri di sessione cifrati (`leggi-registro`).

Togliere la chiavetta del cliente chiude la sessione in circa un secondo.

## Schermate

Comandi di `irss-ca-tool`:

![Comandi della CA](comandi-ca-tool.png)

Il programma del tecnico trova la chiave e chiede il PIN:

![Tecnico: chiave trovata](tecnico-chiave-trovata.png)

Il programma del cliente chiede il PIN della chiave della macchina:

![Cliente: PIN](cliente-pin.png)

## Limiti di laboratorio

La chiave simulata è un file copiabile; il PIN non la cifra. La CA di sviluppo ha la chiave in un file. Le YubiKey vere restano da provare con Dima.
