> Nota 0C: documento storico. Dove compare **IRSS** è il nome in uso al momento dei fatti. Il prodotto si chiama TERS Industry.

# Esame del codice del 23 dicembre 2026

Esame di tutto il codice chiesto da Dima: sicurezza, sessioni, rete, file, chat, traduzione, aggiornamenti, telefono, script. Qui c'è cosa è stato corretto e cosa resta aperto.

Come leggere le prove:
- **prima/dopo**: la prova falliva sul codice vecchio e passa su quello nuovo.
- **prova nuova**: la prova passa oggi, ma non è stata fatta girare sul codice vecchio.
- **letto**: difetto visto nel codice, non riprodotto.

## Corretto

| Area | Difetto | Prova |
|---|---|---|
| Centralino | Un accesso alla console senza chiave valida bloccava il centralino | prima/dopo |
| Centralino | Un elenco di revoca più vecchio poteva riabilitare chi era revocato | prima/dopo |
| Centralino | Sessioni abbandonate e stanze che restavano aperte; registro interrotto a metà che non ripartiva | prima/dopo |
| Rete | Dopo una caduta, file e schermo si fermavano per sempre | prima/dopo |
| Rete | Se si perdeva l'ultima immagine, il tecnico restava su uno schermo vecchio | prima/dopo |
| Rete | Macchina su QUIC e tecnico su TCP: schermo nero | prima/dopo |
| Cliente | Un centralino ostile poteva far entrare un tecnico mai accettato dal cliente; un tecnico cacciato poteva tenere mouse e tastiera; chiave tolta e fine sessione che aspettavano gli invitati | prova nuova |
| Cliente | Tasti che restavano premuti dopo una caduta o un cambio di comando | prova nuova |
| Cliente | File e codici del telefono copiati anche agli invitati in sola visione | prova nuova |
| Chat | Un solo «Confirm» poteva confermare due istruzioni critiche diverse | prova nuova |
| Tecnico | Mouse e tastiera usati durante la caduta partivano al ritorno della rete | prova nuova |
| Tecnico | Tab, Spazio e Invio restavano nella finestra invece di andare alla macchina | prova nuova, finestre vere |
| Tecnico | Chiudere la finestra lasciava appese le altre sessioni, fuori anche dalla cronologia | finestre vere |
| Tecnico | «Ask for control» visibile anche se il cliente non aveva concesso il controllo: al cliente non arrivava nulla | prova nuova, finestre vere |
| Tecnico | Il `.cfg` scritto da `prova-windows.ps1` era rifiutato («line 1: missing «=»»): la finestra del tecnico non partiva (correzione ripresa dal ramo `cursor/fix-tecnico-cfg-bom-3d61`) | prima/dopo |
| Tecnico | Microfono acceso verso un cliente mentre si lavorava con un altro | letto |
| File | Il cliente poteva leggere la cartella di arrivo del tecnico, con i file di altri clienti; registri di sessione prelevabili | prova nuova |
| File | Trasferimento perso dopo una caduta; ora riprende (1,2 GB, rete ferma 15 s, SHA-256 uguale) | prova nuova, finestre vere |
| File | Impronta sbagliata non mostrata; file cambiato durante l'invio dato per buono; disco riempito fino a zero | prova nuova |
| CA | Rinnovo di un certificato non emesso da questa CA o revocato; elenco dei revocati illeggibile trattato come vuoto | prova nuova |
| Traduzione | Un messaggio con certi caratteri chiudeva il programma del tecnico; «-5 °C» o «≥ 6 bar» potevano perdere segno o unità | prova nuova |
| Aggiornamenti | Lo scarico di programmi veri si interrompeva (oltre 20 richieste al secondo); un'interruzione poteva impedire di reinstallare | prova nuova |
| Telefono | Microfono negato: la fotocamera restava accesa | prima/dopo in Chromium |
| Telefono | Invito scaduto rimandato sempre uguale | letto |
| Schermo | Il puntatore lasciava una scia a schermo fermo (Windows) | letto; compila per Windows |
| Schermo | Un messaggio con riquadri ripetuti poteva occupare circa 0,6 GB | prova nuova |
| Installatore | Sostituiva la configurazione già presente | prova nuova |
| Installatore | Copiava i `.bat` senza gli script `.ps1` e `.py` che chiamano: dalla cartella installata non partivano | prima/dopo |
| Chiavi | File di chiave privata scritti con i permessi predefiniti (leggibili da altri utenti Unix) | prova nuova (`chiave_privata_solo_proprietario`) |
| Chiavette | Formattazione per lettera senza ricontrollare il disco USB | letto; ricontrollo prima di `Format-Volume` |
| Traduzione | Un modello non elencato in `PACCHETTO.sha256` si caricava lo stesso | prova nuova (`modello_fuori_dal_pacchetto_rifiutato`) |
| Telefono | Un solo indirizzo poteva occupare tutte le 512 connessioni della pagina | letto; tetto 32 per IP |
| Telefono | La pagina ignorava le righe di impronta scritte in modo anomalo | letto; ora rifiuta come il tecnico |
| Centralino | `ters-industry-server.cfg` accettava chiavi ripetute e valori vuoti | prova nuova (`parse_rifiuta_chiave_ripetuta_e_vuota`) |

## Aperto

### Da decidere (Dima)

- **Chiave del tecnico tolta a sessione aperta:** la sessione continua. Il programma dice «Remove the key and IRSS locks», [interfaccia-tecnico.md](interfaccia-tecnico.md) sembra ammetterlo. Chiudere la sessione è più sicuro, ma un contatto difettoso interromperebbe il lavoro.

### Alta

- **La qualità dello schermo non si adatta su QUIC.** Le immagini nei datagrammi non entrano nella misura della banda, quindi il video resta alla banda di partenza. Visto dal vivo: 293–373 kbit/s sulla stessa macchina, senza limiti di rete. Va corretto a parte, perché tocca la taratura della rete scarsa (PR #31 e #32). `crates/transport/src/flow.rs`, `channel.rs`.

### Media (letti, non riprodotti)

- La finestra di scelta file si apre mentre lo stato della sessione è bloccato: finché è aperta, «Block» e «End» non rispondono (`ui-common/src/lib.rs`).
- I file in arrivo si accumulano in memoria se il disco è più lento della rete (`ui-common/src/link.rs`).
- Lo script dei modelli accetta conversioni da richieste di chiunque su Hugging Face.
- L'installatore, se un programma è in uso, si ferma a metà e lascia versioni miste.
- Windows: se la cattura si blocca (driver video riavviato, cambio di risoluzione) non riparte.
- Il testo non torna nitido finché qualcosa sullo schermo si muove.
- Aggiornamenti: `ters-industry-updater` installa la nuova versione e la segna in `attiva.txt`, ma nessun programma legge quel file per avviarla: resta in uso la vecchia.
- Telefono: a sessione finita o revocata il centralino non chiude da sé il collegamento col telefono; lo fa solo il programma del tecnico (`transport/src/telefono.rs`).
- Un registro di sessione consegnato dopo più di 7 giorni è rifiutato e ritentato senza fine; cambiando cartella dei file, quelli in attesa restano indietro.
- Immagini grandi decodificate nella finestra; nessun limite ai rapporti ricevuti; PDF con testo lungo che esce dal riquadro e immagini con lo stesso nome scambiate.
- I testi di sicurezza aspettano dietro le traduzioni in corso.
- Centralino: i rifiuti anonimi si scrivono su disco senza limite; 14 copie orarie coprono circa 14 ore; il gettone tolto va al primo che lo chiede; i tecnici si distinguono per nome; il login di 8 ore scade anche a sessione aperta; l'ora del centralino è creduta senza limiti.

### Bassa

- Se la conferma di fine file si perde in una caduta, il file arriva due volte, il secondo come «(1)».
- `attendi` (comando di prova) salva il registro solo alla fine.
- I pezzi dei trasferimenti abbandonati restano per sempre in `.ters-industry-parziali` e occupano disco.
- Un invitato appena entrato non sa se mouse e tastiera sono abilitati.
- Il telefono non è avvisato subito quando il tecnico lo stacca.
- Telefono: chi intercetta la rete del telefono può occupare gli 8 indirizzi video, che non si liberano (`transport/src/telefono.rs`).
- Il prefisso `IRSS1-` del codice distingue maiuscole e minuscole.

## Controllato e trovato corretto

Legame del canale TLS con le chiavi, cifratura dello schermo, percorsi dei file (niente uscita dalla cartella), firma e scadenza degli aggiornamenti, invito del telefono usabile una volta, pagina web del telefono, limiti del decodificatore video.

Queste prove sono su Linux con chiavi simulate. Windows vero, YubiKey e telefoni veri restano da provare con Dima.
