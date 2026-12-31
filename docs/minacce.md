# TERS Industry: analisi delle minacce (STRIDE)

Versione 0.2, 30 dicembre 2026. Base per il passo 13 e per il penetration test (passo 14).
Si aggiorna a ogni cambiamento di architettura.

## Cosa proteggiamo
- La **macchina del cliente**: nessuno deve comandarla senza le tre prove (chiave del cliente nella macchina, chiave del tecnico, «Accetta» del cliente).
- Le **persone vicino alla macchina**: le istruzioni critiche devono arrivare giuste e confermate.
- I **dati della sessione** (schermo, file, chat): leggibili solo dai due capi.
- Le **chiavi**: CA, aggiornamenti, registri (offline); chiavi di tecnico e macchina (hardware).
- I **registri**: prova di chi ha fatto cosa, non falsificabili.

## Confini di fiducia
1. Internet ↔ centralino (relay + API): chiunque può connettersi. Il centralino **non è fidato** per i contenuti.
2. Centralino ↔ capi: il canale interno TLS 1.3 è legato alle chiavi hardware; il relay vede solo byte cifrati.
3. Tecnico ↔ macchina: il PC del cliente controlla ogni comando (profilo, frequenza, tasti); non si fida del tecnico.
4. Postazione offline della CA ↔ resto del mondo: passa solo ciò che è firmato a mano (certificati, revoche, aggiornamenti).

## Minacce e difese

| # | Tipo | Minaccia | Difesa | Prova | Stato |
|---|---|---|---|---|---|
| S1 | Falsificazione | Qualcuno si spaccia per tecnico | Login con firma su sfida casuale (60 s, una volta), certificato della CA | `centralino_senza_chiave_nessun_accesso` (sequenze casuali: mai login) | fatto (FIDO2 vero da fare) |
| S2 | Falsificazione | Codice di assistenza letto o rubato | Vale una volta e per un’ora, blocco dopo 5 errori in 15 minuti; servono comunque chiave, PC approvato e consenso | `codici.rs` | fatto |
| S3 | Falsificazione | Centralino che inventa un «Accetta» | Decisione firmata dalla chiave del cliente | test broker | fatto |
| S4 | Falsificazione | Centralino che si mette in mezzo | Exporter TLS firmato dalle chiavi hardware dei due capi | test transport (relay ostile) | fatto |
| T1 | Manomissione | Certificato, QR, manifesto o registro alterati | Firme P-256 con separazione dei domini | 4 prove «ogni bit cambiato» (`abusi.rs`) | fatto |
| T2 | Manomissione | File alterato durante il trasferimento | SHA-256 riletto dal disco; file scartato | `file_ostili_restano_nella_cartella` | fatto |
| T3 | Manomissione | Aggiornamento falso o vecchio | Manifesto firmato da chiave offline, niente downgrade, scadenza | test updater + `manifesto_aggiornamento_alterato_rifiutato` | fatto |
| T4 | Manomissione | Modello di traduzione alterato | Manifesto SHA-256 dei modelli e del pacchetto; `PACCHETTO.sig` se c’è `aggiornamenti.pub`; un modello fuori elenco fa rifiutare il pacchetto | test translate (`modello_fuori_dal_pacchetto_rifiutato`) | fatto |
| R1 | Ripudio | Il tecnico nega un'azione | Registro firmato da entrambi i capi + SHA-256 nel registro a catena del centralino | test broker e proto | fatto |
| I1 | Divulgazione | Il centralino legge la sessione | TLS 1.3 da capo a capo dentro il relay | test transport | fatto |
| I2 | Divulgazione | Il centralino legge i registri | Cifrati per la chiave dei registri offline | `registro_di_sessione_alterato_rifiutato` | fatto |
| I3 | Divulgazione | Gli appunti del tecnico finiscono sulla macchina | Copia/Incolla inviati come tasti, mai il contenuto | test input | fatto |
| I4 | Divulgazione | File scritto fuori dalla cartella (`..\`, `C:\`, `CON`) | Nomi ripuliti, mai sovrascrivere | `file_ostili_restano_nella_cartella`, `nomi_di_file_sicuri` | fatto |
| D1 | Negazione del servizio | Raffica di richieste anonime al centralino | Massimo 10 000 sfide aperte, poi «occupato» | `raffica_di_sfide_anonime_limitata` | fatto |
| D2 | Negazione del servizio | Dati malformati che bloccano un programma | Limiti di dimensione su ogni formato, nessun panico | 7 prove con dati casuali (20 000 casi ciascuna) | fatto |
| D3 | Negazione del servizio | Raffica di connessioni | Indirizzo verificato (QUIC retry), 256 connessioni insieme e 256 nuove ogni 10 s per indirizzo pubblico, modificabili; 10 000 in tutto, 20 richieste al secondo per connessione | `relay_limita_le_connessioni_per_indirizzo`, `relay_chiude_chi_manda_troppe_richieste` | fatto |
| E1 | Elevazione | Il tecnico comanda con «solo visione» | Il PC del cliente rifiuta ogni comando | `solo_visione_nessun_comando` | fatto |
| E2 | Elevazione | Raffica di comandi o tasti pericolosi (Win, F13+) | Massimo 400 eventi/s, tasti filtrati | `raffica_di_comandi_tagliata` | fatto |
| E3 | Elevazione | Il centralino allarga i permessi | Il profilo concesso può solo ridursi, ed è firmato | test broker | fatto |
| E4 | Elevazione | Istruzioni critiche accavallate o confermate dal tecnico | Una alla volta, solo il cliente conferma | `istruzioni_critiche_non_si_accavallano` | fatto |
| E5 | Elevazione | Uso di una chiavetta simulata in produzione | Simulazione non compilabile in rilascio; CA di sviluppo rifiutata | CI | fatto |
| S5 | Falsificazione | Il centralino fa entrare un tecnico mai accettato dal cliente | Il PC del cliente confronta il certificato con quello accettato | prove del cliente (`ui-client/src/prove.rs`) | fatto |
| I5 | Divulgazione | Un cliente legge dal PC del tecnico i file di altri clienti | Solo il PC del cliente risponde a elenco e prelievo; registri mai condivisi | test files | fatto |
| E6 | Elevazione | Comandi dati durante una caduta di rete eseguiti dopo | Scartati alla riconnessione; tasti rilasciati | test transport e viewer | fatto |
| T5 | Manomissione | Elenco di revoca vecchio che riabilita un revocato | Il centralino rifiuta un elenco più vecchio | `difetti_centralino.rs` | fatto |
| S6 | Falsificazione | Chiave rubata usata su un altro PC | Il server accetta la chiave solo dai PC approvati con la chiave madre | `crates/server/tests/pc.rs` | fatto (chiavi vere da provare) |
| S7 | Falsificazione | Un programma sul PC occupa per primo il nome di un tubo locale e si finge il servizio | Chi si collega controlla chi ha creato il tubo: solo SYSTEM, amministratori o il servizio di rete | `il_tubo_di_un_utente_qualunque_non_e_fidato` | fatto (nelle versioni di prova vale anche l’utente che le avvia) |
| E7 | Elevazione | Il tecnico resta o rientra dopo uno stop dato nel momento sbagliato (sì in arrivo, riavvio) | Un sì vale solo se da quando è stato chiesto non c’è stato uno stop; lo stop cancella il biglietto di ripresa | `un_si_nato_prima_dello_stop_non_vale`, `stop_e_tempo_tolgono_il_biglietto` | fatto |
| D4 | Negazione del servizio | Il tecnico chiede di continuo pezzi di schermo già mandati | Ogni immagine si rimanda al massimo 4 volte, solo tra le ultime 48 e 4 MB | `la_storia_rimanda_uguale_con_un_limite`, `richieste_rotte_si_rifiutano` | fatto |
| E8 | Elevazione | Un programma dell’utente si finge il programma del cliente e chiede mouse e tastiera, o li manda da sé | La rete accetta da quel tubo solo voci note, mai comandi né schermo; il consenso firmato non cresce; con «Solo vedere» anche l’aiuto rifiuta | `dal_cliente_solo_cio_che_puo_dire`, `il_cliente_non_puo_parlare_da_rete`, `solo_vedere_e_programma_chiuso` | fatto |
| I6 | Divulgazione | Un programma dell’utente legge dal tubo le password scritte dal tecnico | Al programma del cliente si dice che c’è stato un tasto, non quale | `assistenza_intera_col_servizio` | fatto |
| D5 | Negazione del servizio | Il programma del cliente o il tecnico riempiono la memoria del servizio | Al massimo 96 KiB in viaggio per verso, messaggi fino a 2 MiB, posto reso solo dopo la consegna | `chi_non_legge_ferma_chi_manda`, `messaggi_oltre_misura_si_rifiutano`, `posto_inventato_si_nega` | fatto |

## Rischi aperti (accettati per ora)
- Chiavi di tecnico e macchina simulate da file: si chiudono con YubiKey e FIDO2 veri (passo 6).
- Chiavi di CA, aggiornamenti e registri su file di sviluppo: vanno su hardware offline prima del pilota.
- Programmi non firmati con Authenticode: scelta «Aspettare» di Dima (vedi decisioni).
- Il decodificatore di immagini (`image`) è un punto delicato: formati limitati e dimensioni massime; da sottoporre a fuzzing prolungato.
- Crittografia post-quantistica: da valutare.
- Il nome nella finestra Consenti arriva dal processo di rete, che ha verificato il certificato. Se quel processo fosse compromesso potrebbe mostrare un altro nome: il servizio non rifà la verifica.
- Il server decide quali tecnici servono un cliente. Un server compromesso potrebbe proporre un tecnico vero dello stesso produttore ma non assegnato a quel cliente: il PC del cliente mostra nome e azienda, la scelta resta alla persona.
- Un PC con un virus già amministratore non si può proteggere del tutto.

## Vulnerabilità note nelle librerie
Le dipendenze restano solo con licenza permissiva. Dal 30/12/2026 `scripts/licenze.py` lo controlla a ogni invio e mette nel pacchetto i testi delle licenze e l’elenco dei componenti. `cargo-deny`, tolto il 26/12, non è tornato. `scripts/difetti-noti.py` confronta le versioni usate con l’elenco pubblico RustSec prima di creare il pacchetto.
