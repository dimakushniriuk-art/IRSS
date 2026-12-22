# Rete: QUIC, TCP e proxy

Il centralino ascolta la stessa porta in UDP (QUIC) e TCP (TLS). Il client prova QUIC per circa 2 secondi; se UDP è bloccato passa a TLS/TCP. Con `proxy` usa solo TCP e HTTP CONNECT.

Molte reti industriali lasciano passare solo TCP/443 o un proxy in uscita. Sul ripiego TCP lo schermo passa sul flusso ordinato. Il telefono resta su QUIC/UDP per il media.

Se il centralino non risponde, il cliente riprova con attesa 1-2-4-8 secondi e lo mostra in finestra. Il certificato del centralino è fissato: se cambia, i programmi lo rifiutano.

Il cliente esce solo in connessione uscente: sulla macchina non c’è una porta in ascolto.

## Schermate

Centralino di laboratorio in ascolto su UDP e TCP, con console, pagina telefono e media:

![Porte UDP e TCP](porte-udp-tcp.png)

Comandi di rete di `irss-server`:

![Comandi rete](comandi-rete.png)

Il programma del tecnico mostra se il centralino è raggiungibile e il ritardo:

![Centralino raggiungibile](centralino-raggiungibile.png)
