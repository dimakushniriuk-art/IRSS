# IRSS: blocchi di lavoro (22 dicembre 2026)

Elenco unico di ciò che resta da fare in codice, dati e documenti, diviso in 13 blocchi. L’ordine consigliato è **1 → 13**. Le prove su Windows vero, chiavette, telefoni e dominio restano fuori da questi blocchi.

Ogni blocco si chiude con piano, stato, decisioni, commit, push e pull request. Il blocco successivo parte solo dopo conferma.

## 1. Sessione 1 a 1, codice e interfaccia `[x]`
- Puntatore remoto visibile nella finestra del tecnico.
- Più monitor: elenco, cambio, invio dello schermo scelto.
- Cattura Windows più veloce (DXGI / Windows.Graphics.Capture).
- Schermo su datagrammi QUIC, per non aspettare un pacchetto perso.
- Layout di tastiera diversi tra tecnico e macchina.
- Riconnessione automatica se cade la rete, sulla sessione già accettata.
- «Annulla» del tecnico comunicato al centralino.
- Lettura del QR da file immagine; fotocamera dopo, quando ci sarà il PC.
- Profilo predefinito «solo visualizzazione» nella finestra «Accetta».
- Screenshot salvabile dal tecnico.

## 2. File `[x]`
- Finestra per scegliere il file e la cartella di arrivo.
- Invio di intere cartelle.
- Più file insieme, con coda, avanzamento e annulla.
- Gestore file locale/remoto, se resta nel prodotto.

## 3. Rete e centralino `[x]`
- Ripiego TCP/443 se UDP è bloccato.
- Supporto proxy in uscita.
- Certificato stabile del centralino.
- Revoca, durata massima e inattività comunicate a sessione aperta.
- Riconnessione del cliente al centralino: visibile e robusta.
- Centralino predisposto per il dominio HTTPS.

## 4. Dati del centralino `[x]`
- Archivio vero (SQLite sul centralino; PostgreSQL solo se SQLite non basta).
- Schema: macchine, tecnici, certificati, revoche, sessioni, richieste, blocchi, registri.
- Migrazione dai file attuali.
- Backup e ripristino automatici.

## 5. Console del server `[x]`
- Interfaccia web solo HTTPS, login amministratore con chiave.
- Pagine: macchine, tecnici, sessioni, richieste, revoche, registro.
- Azioni: chiudi sessione, blocca, carica certificati e revoche firmati.
- Vista salute. La console non legge schermo, chat, file né registri di sessione cifrati.

## 6. Log automatico `[x]`
- Completare i buchi del registro di sessione.
- Registrare ogni azione della console.
- Firma periodica della catena.
- Consultazione, verifica ed esportazione. Il registro non si modifica.

## 7. Chiavi, senza hardware vero `[x]`
- Interfaccia della postazione CA, separata dal server.
- Emissione, rinnovo, revoca, chiave di riserva.
- Sul centralino solo file già firmati.
- PIV e FIDO2 dietro l’interfaccia già esistente; YubiKey vere dopo.
- CA di sviluppo solo per laboratorio.

## 8. Fino a 10 tecnici sulla stessa macchina `[x]`
- Invito, «Accetta», sola visione, gettone di comando.
- Elenco partecipanti, togliere comando, cacciare, passaggio a un collega.
- Chat di gruppo, registro con i nomi, video inviato una volta.

## 9. Fino a 100 sessioni `[x]`
- Centralino e relay capaci di 100 sessioni.
- Più macchine in schede, console live, revoca che chiude le sessioni.
- Limiti di banda e connessioni; simulatore di carico in laboratorio.

## 10. Interfacce tecnico e cliente `[x]`
- Schede per più sessioni, barra partecipanti, indicatori.
- Errori dei livelli bassi in inglese.
- Lettura QR da immagine nella finestra del tecnico (già nel blocco 1; qui il resto dell’interfaccia).

## 11. Pacchetto e aggiornamenti `[x]`
- Installatore Windows per il pilota, anche senza firma.
- Aggiornamenti dal centralino con manifesto firmato.
- Modelli di traduzione nel pacchetto, con manifesto.
- Misura automatica di dimensione e memoria in CI.

## 12. Cellulare e traduzione, lato codice `[~]`
- Opus: prove automatiche sul codec fatte; il telefono resta su G.711 finché `opus-rs` ha `unsafe`.
- Prova automatica delle 15 lingue con frasi tecniche.
- Arabo solo quando il testo misto si legge dritto (ancora fuori).

## 13. Qualità e documenti, senza prove sul PC `[x]`
- Procedura di confronto con TeamViewer/AnyDesk.
- Procedura CRA per difetti e vulnerabilità.
- Build riproducibili su Windows in CI.
- Fuzzing e misure in CI, dove girano senza hardware.
- Bozza informativa privacy e bozza manuale per il costruttore.
- Piano, stato e decisioni aggiornati con console, database, 10 tecnici, 100 sessioni.

## Fuori da questi blocchi
- Collaudo Windows 10/11 sul PC di Dima.
- Chiavette / YubiKey vere.
- Dominio e certificato HTTPS pubblico.
- Telefoni veri.
- Approvazione testi, glossario, PDF.
- Secondo revisore e secondo custode CA.
- Pentest, legale, certificazione.
