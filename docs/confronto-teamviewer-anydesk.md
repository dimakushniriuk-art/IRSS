> Nota 0C: documento storico. Dove compare **IRSS** è il nome in uso al momento dei fatti. Il prodotto si chiama TERS Industry.

# Confronto con TeamViewer e AnyDesk

Procedura per Dima. Si fa sullo stesso PC Windows, con la stessa rete, senza clienti veri.

## Prima
- Un PC Windows 10/11 con IRSS di prova (`docs/collaudo-windows.md`).
- TeamViewer e AnyDesk installati solo per la misura, poi da togliere.
- Cronometro e, se c'è, un limite di rete (per esempio 1 Mbit/s e 150 ms).

## Cosa misurare
Per IRSS, poi TeamViewer, poi AnyDesk, sulla stessa macchina e la stessa rete:

1. Tempo dal codice / ID fino alla prima immagine.
2. Ritardo mouse → schermo (muovere una finestra e guardare quando si aggiorna).
3. Nitidezza del testo fermo dopo 3 secondi.
4. Invio di un file da 20 MB.
5. Chat: un messaggio e la risposta.
6. Caduta di rete di 5 secondi: la sessione riprende?
7. Cosa vede un osservatore sulla macchina (indicatore di sessione, chi comanda).

## Come annotare
| Voce | IRSS | TeamViewer | AnyDesk |
|---|---|---|---|
| Prima immagine (s) | | | |
| Mouse → schermo (ms) | | | |
| Testo nitido | | | |
| File 20 MB (s) | | | |
| Chat | | | |
| Ripresa dopo caduta | | | |
| Indicatore sull'operatore | | | |

## Dopo
Togliere TeamViewer e AnyDesk dal PC di prova. Non usare account di clienti. Mandare la tabella a chi tiene `docs/stato.md`.
