> Nota 0C: documento storico. Dove compare **IRSS** è il nome in uso al momento dei fatti. Il prodotto si chiama TERS Industry.

# TERS Industry – Technical Equipment Remote Support

## Che cos'è
IRSS è un programma per l'assistenza a distanza sulle macchine industriali.
Un tecnico può vedere lo schermo del PC di una macchina, usarne mouse e
tastiera, scambiare file e scrivere in chat con l'operatore, anche se i due
parlano lingue diverse. È pensato per essere **il più sicuro possibile, veloce,
chiaro e leggero**.

## Chi lo usa
- **Il cliente**: l'operatore davanti alla macchina, con una chiave di sicurezza IRSS inserita nel PC.
- **Il tecnico**: l'assistenza, con la sua chiave personale.
- **Il centralino**: un server che mette in contatto i due, ma non può leggere niente di ciò che si scambiano.

## Come funziona una sessione
1. **Il codice.** Il cliente genera un codice di assistenza firmato dalla sua chiave. Il codice vale 10 minuti e si usa una volta sola.
2. **Il tecnico si presenta.** Il tecnico entra con la sua chiave, inserisce il codice e chiede cosa vuole fare: solo vedere, usare mouse e tastiera, scambiare file.
3. **«Accetta».** Sul PC del cliente compare una finestra con il nome del tecnico e la richiesta. Il cliente accetta tutto, accetta di meno o rifiuta. Senza risposta, dopo 2 minuti la richiesta viene rifiutata.
4. **Canale cifrato.** Si apre un collegamento cifrato da un capo all'altro, legato alle due chiavi. Nessuno dei due PC apre porte in ingresso.
5. **Lavoro.** Il tecnico vede lo schermo e, se è stato permesso, usa mouse e tastiera. La chat è libera, con immagini e file, e viene tradotta in automatico sul PC del tecnico. L'originale resta sempre visibile.
6. **Istruzioni critiche.** Quando conta la sicurezza delle persone, il tecnico invia un'istruzione critica o un testo di sicurezza già approvato. Il cliente deve confermare di averlo capito.
7. **Chiusura.** Basta un clic su «Termina» o togliere la chiave: la sessione si chiude in meno di un secondo. Ogni passo resta in un registro che non si può alterare.

## Perché è sicuro
- **Tre conferme fisiche:** la chiave del cliente, la chiave del tecnico e l'«Accetta» del cliente.
- **Il cliente decide e vede tutto:** cosa permettere, chi è collegato, come chiudere.
- **Il centralino non può leggere né aggiungere permessi:** le risposte sono firmate dalle chiavi.
- **Regole sul PC del cliente:** se il permesso manca, nessun comando passa; il tasto Windows è bloccato; gli appunti del tecnico non arrivano.
- **Controlli sui dati:** file verificati con l'impronta SHA-256, modelli di traduzione verificati prima dell'uso.
- **Pensato per le norme:** progettato per IEC 62443 e per il Cyber Resilience Act europeo (Classe I).
- **Codice tutto nostro:** scritto in Rust, senza codice "unsafe", solo licenze permissive.

## Cosa è pronto (in sviluppo)
- Codici firmati, login con le chiavi, «Accetta» firmato e centralino con registro a catena.
- Canale cifrato legato alle chiavi e chiusura immediata.
- Schermo, mouse e tastiera.
- File con ripresa e controllo.
- Chat libera con immagini e istruzioni critiche.
- Traduzione locale in italiano, inglese, tedesco, francese e spagnolo.
- Finestre per il tecnico e per il cliente.
- Ogni modifica è controllata in automatico su Linux e Windows.

## Cosa manca
- Prova sul PC Windows reale.
- Chiavi hardware vere (YubiKey e FIDO2): oggi sono simulate con chiavette USB.
- Video più leggero (VP8).
- Installatore e aggiornamenti firmati.
- Test di sicurezza indipendenti.
- Pilota con un cliente.
- Certificazione.
