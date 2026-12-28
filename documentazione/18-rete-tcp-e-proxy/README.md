# Rete: QUIC, TCP e proxy

Il centralino ascolta la stessa porta in UDP (QUIC) e TCP (TLS). Se Windows rifiuta la porta effimera (errore 10013), il bind riprova fino a 8 volte, anche quando il rifiuto arriva solo sul TCP della stessa porta. Il client prova QUIC per circa 2 secondi; se UDP è bloccato passa a TLS/TCP. Con `proxy` usa solo TCP e HTTP CONNECT.

Molte reti industriali lasciano passare solo TCP/443 o un proxy in uscita. Sul ripiego TCP lo schermo passa sul flusso ordinato. Il telefono resta su QUIC/UDP per il media. Se lo stesso capo rientra prima che arrivi l’altro, il relay chiude l’attesa TCP precedente.

Se il centralino non risponde, il cliente riprova con attesa 1-2-4-8 secondi e lo mostra in finestra. Il certificato del centralino è fissato: se cambia, i programmi lo rifiutano.

Il cliente esce solo in connessione uscente: sulla macchina non c’è una porta in ascolto.

Su Unix la chiave privata del centralino resta leggibile solo dal proprietario (`0600`).

## Schermate

Centralino di laboratorio in ascolto su UDP e TCP, con console, pagina telefono e media:

![Porte UDP e TCP](porte-udp-tcp.png)

Comandi di rete di `ters-industry-server`:

![Comandi rete](comandi-rete.png)

Il programma del tecnico mostra se il centralino è raggiungibile e il ritardo:

![Centralino raggiungibile](centralino-raggiungibile.png)

<!-- inizio-auto -->
## Aggiornamento automatico

Questa sezione la scrive `python scripts/documentazione.py --aggiorna`.
Il testo sopra e le schermate si rivedono a mano quando cambia il comportamento.

- Impronta dei sorgenti: `de37e8a40de08d12c4488a8ebea0cbb11903606dd208144a747d3ce97ae36107`
- Sorgenti: `crates/transport`, `crates/server`
- Programmi: `ters-industry-server`

### Comandi di `ters-industry-server`

```
(aiuto non letto: [WinError 193] %1 non è un'applicazione di Win32 valida)
```

<!-- fine-auto -->
