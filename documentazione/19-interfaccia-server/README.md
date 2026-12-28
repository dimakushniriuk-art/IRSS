# Interfaccia del server

`ters-industry-server` senza argomenti apre la finestra del centralino e lo accende. Non serve la riga di comando. La finestra dice se il centralino è acceso, su quale indirizzo ascolta e lo stato di registro, archivio ed elenco di revoca.

Lasciare aperta la finestra: se si chiude, il server si spegne. Cliente e tecnico si collegano a questo centralino.

Senza `ters-industry-server.cfg` usa la cartella del programma: `ca/`, `dati/` e `server.der`, in ascolto su `127.0.0.1:4433`. Se manca la CA di sviluppo e nella stessa cartella c’è `ters-industry-ca-tool`, la crea. Il file di configurazione rifiuta chiavi ripetute, valori vuoti e chiavi sconosciute, come i file del cliente e del tecnico. Il comando `avvia` resta per chi lavora da terminale.

La finestra accende anche la pagina del telefono: HTTPS sulla porta 8443 e media UDP 3478. Il certificato è di prova, nella cartella dati. Il QR usa l’indirizzo della rete locale quando il centralino ascolta su `0.0.0.0`.

I testi della finestra del server sono in italiano, come gli altri comandi di `ters-industry-server`.

## Schermate

Finestra del server acceso in laboratorio:

![Finestra del server acceso](finestra-accesa.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `3934a1ff57757576abbe37709c6d963a1f0161cec9d09de1269f5def088abafb`
- Sorgenti: `crates/server`
- Programmi: `ters-industry-server`

### Comandi di `ters-industry-server`

```
(aiuto non letto: [WinError 193] %1 non è un'applicazione di Win32 valida)
```

<!-- fine-auto -->
