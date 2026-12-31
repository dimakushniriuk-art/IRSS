# TERS Industry: avanzamento dei punti

Ultimo punto finito: **11** (motore nuovo dello schermo: immagine identica muovendo il mouse)
Punto in corso: **collaudo di Dima**
Esito del 31/12/2026: preparazione e primo collegamento riusciti su due PC veri con l’interfaccia di prima.
Prossima azione precisa: Dima prova il pacchetto #342 (ramo `claude/interfaccia-2026`, fino al 14/01/2027) con [collaudo-windows.md](collaudo-windows.md): prima le parti 0–3 senza servizio, poi le altre.

Niente segreti in questo file.

## Tabella principale

| Punto | Stato | Commit | Prova eseguita | Note |
|---|---|---|---|---|
| 11 qualità dello schermo | scritto, serve Dima | questo ramo | `muovere_il_mouse_non_rovina_lo_schermo` (0 punti diversi con Wi-Fi simulato a 20 Mbit/s e 1% di perdite), `lo_schermo_fermo_non_fa_calare_la_banda`, 12 prove del motore, `rete_scarsa_sessione_reattiva`, dati casuali; clippy Linux e Windows GNU | Cattura, CPU e scheda video su Windows vero: collaudo 1.10–1.16. Nessun confronto diretto con TeamViewer e AnyDesk ancora |
| 10 interfaccia 2026 | scritto, serve Dima | 7ff78aa | `durante_la_conferma_di_movimento_non_passa_nulla`, `i_segni_coprono_solo_la_loro_zona`, `ogni_scritta_ha_l_italiano`, contrasto nei due temi; prove di chat, comuni, tecnico e cliente; clippy Linux e Windows GNU | Trasparenza, clic sotto i segni, esclusione dalla cattura e monitor diversi: solo su Windows vero |
| 2D CI servizi | fatto | 079c7c4 | gruppo `servizi` su `079c7c4`: 5 prove servizio, Consenti avviata, clic simulato rifiutato, percorso ok, remove senza servizi rimasti | Il clic vero resta C1E.6 |
| 2D CI check | fatto | 079c7c4 | gruppo `check` su `079c7c4`: fmt, clippy con e senza sim-usb, prove, rilascio, sim-usb rifiutato | Nessuna |
| 2D C1E.6 clic vero | serve Dima | | | Collaudo sul PC |
| 2D C1E.3 tocco | serve Dima | | | Se il tocco è marcato iniettato, annotare; non si indebolisce il rifiuto |
| 0.1 | fatto | a908383 | `servizi` #278, `pacchetto` #281 e `check` #279 lanciati a mano e verdi su `5dd5ae0` | Nessuna |
| 0.2 | fatto | f3790f2 | `senza_cartella_modelli_il_traduttore_resta_spento`; pacchetto #281 verde, 28 MB | Nessuna |
| 0.3 | fatto | 668f20a | `cmp` AGENTS/CLAUDE, controllo nome | `unsafe` solo in `sessione-nt` |
| 0.4 | fatto | 94ca7fd | formato, clippy e test del tecnico; controlli nome, PIN e documentazione | Questo file |
| SIC1 cartelle dati | fatto | | gruppo `servizi` #274: permessi letti su Windows; `marca_illeggibile_vale_come_usata`, `servizio_e_rete_hanno_cartelle_distinte`, `cartelle_dati_chiuse_all_utente` | Biglietti in `servizio`, chiusa anche alla rete. Certificato in `rete`. Permessi per identificativo, senza ereditarietà. |
| SIC2 versione attiva | fatto | | `versione_con_percorso_si_rifiuta` | Servizi, aiuti e server avviato come servizio non passano a un altro eseguibile. In `attiva.txt` niente percorsi |
| SIC3 log | fatto | | `il_motivo_resta_e_il_codice_no` | Resta il motivo, si toglie solo il codice. Una riga di inizio per collegamento |
| SIC4 Consenti | fatto | | clippy Windows GNU | Italiano e inglese, nome e azienda dal certificato, sempre in primo piano. Confermato dal gruppo `servizi`; clic vero C1E.6 |
| 1.0 | scritto, serve Dima | 3221709 | `consenti_secs_predefinito_e_modificabile`; clippy `sessione-nt`; check Windows GNU | Codice, Consenti alto, chat, stop e seconda assistenza già nel programma. Attesa Consenti 120 s, `consenti-secs` 30–600. Finestra Windows da ripassare con `servizi` |
| 1.1 | scritto, serve Dima | ebfde7a | `comando_valido_passa`, `comando_rifiutato`, `tubo_aiuto_assente_senza_consenso`; clippy e check Windows GNU | Aiuto elevato dopo consenso completo; comandi solo dalla rete. Finestra di amministratore e gruppo `servizi` da provare. Clic vero: serve Dima |
| 1.2 | scritto, serve Dima | ee0e42b | `tasto_windows_passa`, `combinazione_stop_del_tecnico_si_scarta`, `combinazione_iniettata_non_ferma` | Tasto Windows nel filtro e nel tecnico. Stop del tecnico scartato. Rilascio a fine aiuto. Prova Windows con `servizi` |
| 1.3 | scritto, serve Dima | 43a200b | `winlogon_niente_tasti_mouse_si`, `winlogon_clic_su_tastiera_schermo_rifiutato`, `desktop_e_aiuto`; clippy e check Windows GNU | Aiuto SYSTEM su Winlogon, solo mouse. Tasti e testo del tecnico scartati. Clic sulla tastiera a schermo scartati. Accesso/UAC veri: gruppo `servizi` e collaudo |
| 1.4 | scritto, serve Dima | 4afe406 | `sas_politica`, `sas_parte_solo_con_consenso_completo`, `inerte_rifiuta_schermo_comandi_sas`; clippy e check Windows GNU | SAS dal tecnico alla rete al servizio. Politica salvata in installazione. SendSAS vero: gruppo `servizi` |
| 1.5 | scritto, serve Dima | | `biglietto_valido_passa`, `rifiuti_del_biglietto`, `seconda_ripresa_e_gia_usata`, `altro_tecnico_non_riprende`, `consuma_su_disco_non_scrivibile_fallisce`, `ripresa_riuscita_chiede_ancora_la_risposta_firmata`, `ripresa_con_disco_non_scrivibile_si_rifiuta` | Dopo il biglietto la rete manda la risposta firmata, senza nuova finestra. Se `consuma` fallisce la ripresa si nega. Riavvio Windows vero: gruppo `servizi` e collaudo |
| 1.6 | scritto, serve Dima | | `combinazione_tenuta_due_secondi_ferma`, `combinazione_iniettata_non_ferma`, `comando_rifiutato` | Gli aiuti armano la combinazione fisica e chiedono ferma. Chiave tolta già vista dal servizio. Stop su UAC, oscuramento e rete assente: gruppo `servizi` e collaudo |
| 1.7 | scritto, serve Dima | | `install_fuori_program_files_rifiuta`; clippy Windows GNU di `remove` | Remove aspetta lo stato fermo fino a 30 secondi, altrimenti errore. Stop non resta su Consenti. Lo script CI stampa il primo errore e poi quello della rimozione. Gruppo `servizi` da rilanciare: dispatch ancora 403 |
| C01 | fatto | | `radice_di_laboratorio_ammessa_in_laboratorio`, `radice_di_laboratorio_rifiutata_in_produzione`, `certificato_di_sviluppo_rifiutato_in_produzione` | Laboratorio in sviluppo e profilo `prova`; produzione in rilascio. Radice, certificati e chiavi di laboratorio rifiutati in produzione |
| C17, C19, T10 | fatto | | `richiesta_annullata_non_accetta_la_successiva`, `rifiuto_con_coda_piena`, `annulla_prima_del_consenso_rifiuta_il_consenso`, `annulla_dopo_consenso_vince_se_il_tecnico_non_e_entrato` | C17 e C19 già nel programma. T10: Annulla vince su Consenti finché il tecnico non è entrato |
| C21, C22, C23, T13 | fatto | | `stop_con_coda_piena_chiude_senza_il_messaggio_end`, `dopo_lo_stop_oscuramento_e_blocco_non_tornano`, `blocco_del_cliente_passa_anche_senza_coda` | End e blocco senza coda. Stop spegne oscuramento, blocco, video e file. Clic vero a schermo oscurato: collaudo |
| C24 | fatto | | `un_clic_valido`, `clic_iniettato_si_nega`, `rettangolo_end_e_origine_del_puntatore` | Consenti alto e finestra: solo origine fisica. Senza hook su Windows si nega. Clic vero: C1E.6 serve Dima |
| C32, T33 | fatto | | `rete_assente_trenta_secondi_riprende_senza_comandi_vecchi`, `rete_assente_oltre_la_ripresa_chiude` | Ripresa entro `resume-secs`; oltre, sessione chiusa. Prova di chiusura con 30 s, stesso codice del valore 120 |
| C33 | fatto | | `chiave_tolta_chiude_anche_gli_invitati_e_con_la_rete_ferma` | Chiave cliente tolta: sessione e invitati chiusi entro 1 s |
| C39, B32 | fatto | | `cellulare_codice_dal_tecnico_e_stato_al_cliente` | Stacca telefono sempre in vista; solo origine fisica. A fine sessione il telefono si chiude |
| C42, T28 | già risolto | | `rec_prima_del_fotogramma_e_chat_file_non_sul_server`, `rec_vale_solo_se_la_barra_e_mostrata`, `registrazione_parte_solo_dopo_rec_e_si_ferma_se_manca` | REC sulla barra e sullo schermo oscurato. Senza conferma la registrazione non parte |
| T01, T02, I24 | fatto | | `senza_chiave_niente_cronologia_ne_schede` | Senza chiave niente cronologia né colonna con i dati |
| T14, T15, T16 | fatto | | `a_fine_sessione_si_rilascia_tutto`, `comando_di_sessione_resta_inviato_finche_la_macchina_non_conferma`, `senza_immagine_i_comandi_non_partono` | Tasti rilasciati. Comando inviato distinto da applicato. Senza immagine i comandi si fermano, con avviso |
| B41, D53 | fatto | | `registro_di_sessione_conservato_solo_dai_due_capi`, `registro_nuovo_non_finisce_sul_disco_e_quello_vecchio_resta` | Assistenza nuova: tecnico, cliente, macchina, inizio e fine. Chat e file non restano sul centralino |
| I25 | fatto | | `pc_cliente_verifica_la_chiave_da_solo`, `chiave_rimossa` | Il PC del cliente apre e verifica la chiave da solo |
| 2.1 | fatto | | `invito_vale_due_minuti`, `invito_monouso_e_pacchetti_solo_verso_il_telefono`, `invito_scaduto_usato_o_revocato_si_rifiuta` | QR su richiesta, una volta, 2 minuti. Usato, scaduto o revocato: rifiutato |
| 2.2 | fatto | 6600189 | `pdf_con_testi_e_immagini`, `token_chiari_ters`, `le_immagini_del_marchio_si_aprono`; finestre e PDF guardati | Nome esteso nel PDF. Loghi del kit 2.0: icone dei programmi, finestre, rapporto, pagina del telefono. Tecnico nero, cliente blu |
| 2.3 | fatto | | `rec_vale_solo_se_la_barra_e_mostrata` | Termina in alto, testo intero, 48 punti. A schermo oscurato: nome, Termina, combinazione. Codice grande a gruppi di 4 con copia |
| 3.1 | fatto | | `forme_testo_e_qr_andata_e_ritorno`, `due_tecnici_insieme_e_caccia`, `tutti_i_tecnici_comandano_insieme`, `rinnovo_e_riserva_di_un_certificato_buono`; 46 prove cliente; prove server | Vecchio codice e invito rifiutati. Due tecnici insieme. Comandi senza PIN. Script e testi restano al 3.2 |
| 3.2 | fatto | | `certificato_di_altra_ca_e_vecchio_codice_rifiutati`; `documentazione.py --controlla`; `controlla-pin.py` | Script sul flusso `collega`, senza PIN. Testi e aiuti aggiornati. Prove di rifiuto del vecchio codice tenute |
| 3.3 | fatto | 8db6287 | `forme_testo_e_qr_andata_e_ritorno`; `due_tecnici_insieme_e_caccia`; `certificato_di_altra_ca_e_vecchio_codice_rifiutati`; `controlla-nome.py`; `abusi`; clippy e test dei crate del blocco | Eccezioni del vecchio nome solo nei documenti storici. Prefissi vecchi fuori dal codice corrente. Vecchio codice rifiutato. Due tecnici insieme |
| 4.1 | fatto | | `master_dello_stesso_cliente_entra_e_l_altra_no`; `master_stesso_cliente_apre_altra_no`; 47 prove cliente; prove server | Chiave propria o master dello stesso cliente. Master di altro cliente rifiutata. Uso master evidenziato nel log |
| 4.2 | scritto, serve Dima | | `piv_senza_hardware_rifiuta`; `senza_chiave_la_macchina_non_si_apre`; rilascio senza `sim-usb` rifiuta | Servizio, rete e biglietto aprono la chiave da `ChiaveMacchina::apri`. Senza chiave vera il rilascio rifiuta. Chiave vera: serve Dima |
| C05, T04 | fatto | | `elenco_bloccati_si_aggiorna_e_il_vecchio_si_rifiuta`; `avviso_elenco_mostra_da_quando`; 49 prove cliente; 31 prove tecnico | Elenco riletto a programma aperto. Copia più vecchia, non firmata o di altra CA rifiutata. Se non si aggiorna, la finestra dice da quando |
| T03, I21 | fatto | | `radice_di_laboratorio_rifiutata_in_produzione`; `laboratorio_accetta_dev_e_produzione_lo_rifiuta`; `produzione_non_crea_ca_di_laboratorio`; rilascio `ca-tool init --dev` esce con messaggio TERS Industry | Laboratorio e produzione separati. In produzione: radice, certificati, chiavi e programmi di prova rifiutati. Il centralino di rilascio non crea la CA di laboratorio |
| I01, I29 | fatto | | `persona_dispositivo_e_certificato_sono_distinti`; `rinnovo_tiene_la_persona_e_cambia_il_certificato`; 19 prove proto; 9 prove ca-tool | `person_id` stabile, diverso dal nome visibile. Persona, seriale chiave e seriale certificato sono distinti. Il rinnovo tiene la persona e cambia il certificato |
| I14, I15, I26 | fatto | | `senza_chiave_madre_non_si_aggiunge`; `con_chiave_madre_si_aggiunge`; `chiave_madre_diversa_non_aggiunge`; `revoca_non_chiede_la_chiave_madre`; `pin_rifiutato_fuori_dalla_postazione_madre`; `server_non_crea_la_ca`; `server_non_tiene_la_chiave_madre` | Aggiungere una chiave richiede la chiave madre. La revoca no. Il server non crea la CA e non tiene la chiave madre. Nessun PIN sui comandi |
| I18 | fatto | | `emissione_completa_solo_dopo_prova`; `prova_rifiuta_certificato_di_un_altra_chiave` | Dopo la scrittura si verifica il certificato e si chiede una firma di presenza. Se la prova fallisce, il certificato si toglie |
| I22, I23 | fatto | | `compiti_macchina_e_tecnico_separati`; `controllo_avvio_con_certificato` | Macchina e master: presenza, apertura cliente, Consenti. Tecnico: presenza, apertura, Collegati. Il compito dell’altra chiave si rifiuta |
| I31 | fatto | | `rinnovo_tiene_il_vecchio_poi_vale_solo_il_nuovo` | Dopo il rinnovo il vecchio resta 7 giorni. Poi entra in revoca e vale solo il nuovo |
| I33, I34 | fatto | | `smarrita_senza_chiave_originale`; `smarrita_seriale_sconosciuto_si_rifiuta`; `riserva_macchina_provata` | Smarrimento senza la chiave originale. Riserva macchina emessa e provata |
| I35 | fatto | | `ritiro_revoca_tutte_le_chiavi_della_persona`; `ritiro_persona_sconosciuta_si_rifiuta` | A fine incarico si revocano tutte le chiavi e i certificati della persona. Un’altra persona resta valida |
| I36, I37, I38 | fatto | | `revoca_confermata_solo_se_applicata_e_storico_resta`; `elenco_bloccati_si_aggiorna_e_il_vecchio_si_rifiuta` (cliente, tecnico, rete) | Revoca confermata solo se il seriale è nell’elenco firmato. Lo storico resta. Una copia più vecchia si rifiuta |
| 4.3 | fatto | | `azienda_ruolo_e_clienti_restano_distinti`; `inventario_e_catalogo_e_incidente`; `catalogo_rifiuta_cliente_sconosciuto`; `anteprima_senza_conferma_non_firma`; `anteprima_cambiata_chiede_nuova_conferma`; `piu_certificati_non_si_scelgono_da_soli`; `rinnovo_senza_conferma_diritti_si_rifiuta`; `rinnovo_con_clienti_ridotti`; `incidente_resta_parziale_se_sede_offline`; `radice_successiva_accetta_il_certificato_nuovo`; 49 prove cliente; 31 prove tecnico; prove server | Azienda, ruolo e clienti distinti e mostrati in Consenti. Inventario, catalogo, anteprima, rinnovo con diritti confermati, incidente. Più chiavi o più certificati: si rifiuta la scelta implicita. Apertura, canale e centralino accettano la radice successiva. I17: una persona. I27: nessun PIN |
| 5.1 | fatto | | `produzione_senza_radice_dice_cosa_manca`; `produzione_senza_certificato_non_lo_crea`; `file_assente_in_laboratorio_resta_laboratorio`; `server_non_crea_la_ca` | Senza materiale il server si ferma e dice che cosa manca. In laboratorio resta la fascia. Pronto solo dopo la prima firma del registro |
| 5.2 | scritto, serve Dima | | `manutenzione_rifiuta_nuova_assistenza_e_lascia_chiudere`; `due_centralini_sulla_stessa_cartella_non_rompono_il_registro`; `servizio_server_solo_windows`; clippy Windows GNU | Servizio, manutenzione, seconda istanza, installatore che non cancella i dati. Pagina telefono in errore: il centralino resta acceso. Dal 30/12 la finestra gestisce il servizio acceso e la cartella è chiusa agli utenti. Prova `ci-server-windows.ps1` nel gruppo `servizi`: verde, #288 su `b9e53f4` |
| 5.3 | fatto | | `console_web_si_rifiuta`; `help_esce_con_zero`; prove login amministratore e blocco | Console web tolta. `--console` si rifiuta. Resta la pagina del telefono |
| 5.4 | fatto | | `la_madre_firma_una_sfida_e_un_altra_chiave_no`; `la_firma_madre_vale_una_volta_per_un_certificato_e_un_azione`; `chiave_rimossa_non_rientra_finche_non_si_aggiunge`; `sostituita_la_vecchia_e_la_riserva_non_entrano`; `sblocco_col_nome_toglie_il_blocco_della_persona`; `una_copia_vecchia_non_riabilita_una_chiave_tolta`; finestra guardata a schermo | Rifatto il 30/12: la chiave madre firma, rimozione e sostituzione durano, conferma prima di togliere. I13: una persona in laboratorio |
| 5.5 | fatto | | `settimana_a_cavallo_sta_nel_mese_del_giorno`; `riga_alterata_si_vede`; `codice_e_percorso_non_si_scrivono`; `giorno_nuovo_si_collega_al_precedente`; `tronca_non_spezza_un_carattere` | Un file al giorno. Ogni evento resta; si toglie solo il dato riservato. Ora locale con scarto UTC. Il giorno nuovo si collega al precedente. Ogni collegamento scrive il cliente |
| 5.6 | fatto | | `disco_guasto_rifiuta_login_e_lascia_bloccare` | Disco non scrivibile: niente nuove assistenze, blocco ancora possibile, avviso in finestra |
| 5.7 | fatto | | `copia_corrotta_non_si_ripristina`; `dopo_ripristino_il_blocco_resta`; `backup_e_ripristino_dell_archivio` | Copia controllata prima del ripristino. Dopo il ripristino i blocchi del registro restano |
| B07, B10, I12, B21 | fatto | | `blocco_chiude_le_sessioni_aperte`; `dopo_ripristino_il_blocco_resta`; `una_revoca_non_torna_indietro` | Blocco, revoca e chiusura confermati solo dopo il salvataggio. Un errore non dichiara riuscita |
| B14, B15 | fatto | | `disco_guasto_rifiuta_login_e_lascia_bloccare`; `disco_guasto_non_carica_una_chiave`; `inoltro_consenso_e_relay` | Stesso rifiuto su login, collegamento e consenso se il disco non scrive. Il consenso si pubblica solo dopo il salvataggio |
| B20, B22 | fatto | | `due_tecnici_insieme_e_caccia`; `tecnico_bloccato_esce_dalla_stanza`; `macchina_resta_dopo_il_riavvio_senza_nuovo_login` | L’uscita di un tecnico non chiude gli altri. Dopo il riavvio le stanze si ricostruiscono senza aumentare i permessi |
| I03 | fatto | | `blocco_per_nome_rifiuta_gli_omonimi` | Due persone con lo stesso nome: il blocco per nome si rifiuta. L’identificativo stabile colpisce una sola persona |
| I40 | fatto | | `disco_guasto_rifiuta_login_e_lascia_bloccare`; `disco_guasto_non_carica_una_chiave` | In guasto si chiude e si blocca. Non si apre e non si aggiunge una chiave |
| 6.1 | fatto | | `invio_legge_un_blocco_alla_volta`; `programma_aperto_rifiuta_aggiornamento`; `programma_aperto_nella_cartella_versione_rifiuta`; `programma_chiuso_non_blocca_aggiornamento`; test cliente 49; clippy Windows GNU | Scelta file fuori dal filo della finestra. File a blocchi da 1 MiB. Aggiornamento rifiutato se un programma è aperto. Cattura Windows riparte dopo 30 fotogrammi fermi. Avvio da `attiva.txt`. Misure prova dopo LTO e strip: Windows GNU cliente 14,69 MB, tecnico 22,06 MB; Linux cliente 16,13 MB, tecnico 24,13 MB |
| C02, C03, C04 | fatto | | `configurazione_mancante_dice_ters_industry`; test cliente 50; finestra senza config su Xvfb | Configurazione mancante, più chiavi e apertura lenta: messaggio TERS Industry nella finestra. L’apertura della chiave non blocca il disegno. Riprova rilegge il file |
| C06 | fatto | | finestra cliente su Xvfb con tecnico di laboratorio | In sessione si vedono il nome verificato e Termina, con «Chiude subito la sessione». La sessione resta nella lingua della finestra |
| C07, C08, C10 | fatto | | `revoca_codice_ne_emette_uno_nuovo_e_il_vecchio_non_vale`; finestra su Xvfb | Il codice compare solo dopo «Mostra codice». Nascondere non lo revoca. Revoca ne emette uno nuovo e il precedente non vale. Copia e bozza email, senza dire che l’email è partita |
| C11 | fatto | | finestra su Xvfb, centralino fermato e riacceso | Senza rete prima del collegamento la finestra dice che il server non risponde e che riprova da sola. Al ritorno del centralino torna pronta |
| C13, C14 | fatto | | finestra e terminale su Xvfb; richiesta di laboratorio | La richiesta non porta la finestra davanti e non apre il dialogo da sola. Il testo resta nell’altra finestra. Il dialogo dice «Richiesta da … per …» e che la condivisione parte dopo consenso e controllo del canale |
| C16, C18, C20 | fatto | | `richiesta_annullata_non_accetta_la_successiva`; `interrompere_apertura_non_apre_il_desktop`; finestra su Xvfb | Sola visione: premessa e «Condividi solo lo schermo»; con i file, «Condividi schermo e file». Annulla del tecnico: una sola «Richiesta non più disponibile». Scadenza reale di 2 minuti: «Tempo scaduto». Dopo l’invio le scelte restano ferme. Rifiuta durante l’apertura chiude la sessione e il tecnico non entra |
| C26 | fatto | | finestra su Xvfb, chat aperta | In alto e sulla barra: «Blocca comandi» e «Termina assistenza». Il blocco col mouse e da tastiera lascia lo schermo. Termina da tastiera chiude subito, senza conferma |
| C27 | fatto | | `input_guasto_non_apre_il_dispositivo`; finestra su Xvfb | Apertura del dispositivo fallita: permesso concesso, dispositivo non disponibile, ultimo errore. Nessun indicatore di comando acceso. Schermo e Termina restano. Il tecnico vede lo stesso avviso, senza «Ask for control». Sessione normale: i comandi si accendono ancora |
| C28 | fatto | | finestra su Xvfb, due tecnici | Con Elena collegata, l’ingresso di Bruno mostra «Bruno L di tecnico è entrato. Ci sono 2 persone collegate.» Elena resta. Il secondo tecnico entra senza un nuovo consenso, come deciso il 26/12 |
| C30 | fatto | | finestra su Xvfb, tre persone | Elena ha «Termina per tutti (3)»; Bruno e Carla hanno «Rimuovi questa persona». Togliere Bruno lascia Elena e Carla. Togliere Carla lascia Elena. «Termina per tutti (1)» chiude la sessione |
| C31 | fatto | | `due_tecnici_insieme_e_caccia`; finestra su Xvfb con azione ritardata | Due rimozioni rapide: note 1 e 2 distinte. L’elenco locale toglie subito la persona. Dopo il ritardo cliente ed Elena vedono solo Elena. Un secondo Kick sulla stessa persona restituisce l’elenco attuale |
| C34, C35, C36, C37 | fatto | 2b84ef1 | finestra su Xvfb: tessera «concessi all'inizio · scambio attivo ora», pausa del tecnico, invio di `prova.txt`, secondo invio `prova (1).txt`, trascinamento di un'immagine con conferma e Annulla, «Apri cartella» apre la cartella; `coda_piena_non_perde_il_messaggio` | Conferma prima dell'invio. Coda piena: il messaggio resta e si può riprovare. |
| C40, C41 | fatto | 721a5dc | finestra su Xvfb e pagina su Chrome: QR mostrato, «Nascondi codice» toglie il QR, «Revoca codice» lo toglie; pagina senza codice: codice non valido; codice revocato: non vale più, usato, scaduto o revocato; `cellulare_solo_nei_sensi_previsti`, `cellulare_codice_dal_tecnico_e_stato_al_cliente`, `invito_scaduto_usato_o_revocato_si_rifiuta`, `codice_vecchio_e_spiegato` | Nascondere non revoca. Revocare chiude l’invito sul centralino. |
| C43, C44, C45, C46 | fatto | | finestra su Xvfb: chiusura della finestra, riepilogo con tecnico, durata, mouse e file; file lasciato in conferma segnato «Non inviato»; il tecnico vede la sessione finita | La chiusura termina davvero e non salta il riepilogo. |
| C48 | fatto | | finestra su Xvfb: italiano e inglese; gestore file, chat e avvisi di rete nella lingua della finestra; `riga_sistema_segue_la_lingua` | Gestore a due colonne, scelta file, coda e righe di sessione seguono `lingua-ui`. Il tecnico resta in inglese |
| C49 | fatto | | `contrasto_testo_cliente` | Testo piccolo del cliente almeno 4,5:1 su chiaro e scuro. Il blu di riempimento resta `#1F78F0`; il testo sul pulsante è inchiostro |
| C50 | fatto | | finestra su Xvfb a 640 px, larghezza minima | Barra: sessione, chat, Blocca e Termina interi. Sotto 760 px la barra nasconde la frase di aiuto e le icone di stato |
| C51 | fatto | | finestra su Xvfb: Tab arriva al campo chat e alle icone file; contorno verde visibile; Spazio o Invio restano sui pulsanti | Campo chat, percorso file, icone e pulsanti di sessione mostrano il fuoco |
| C53 | fatto | | finestra su Xvfb: blocco, pausa file, pausa video, rete assente e ripresa; `chiave_tolta_chiude_anche_gli_invitati_e_con_la_rete_ferma` | Ogni passaggio scrive una riga di stato. Pausa del centralino breve: ripresa. Riavvio del centralino: la sessione non torna, perché lo stato sta in memoria |
| 6.2 | fatto | | | C02–C53 del programma cliente chiusi in laboratorio |
| T05 | fatto | | finestra su Xvfb con due chiavi: la finestra chiede quale usare; scelta di `ters-key-a` apre la sessione nuova; `piu_chiavi_chiedono_una_scelta`, `scelta_resta_sulla_stessa_chiave_se_cambia_ordine` | Con più chiavi non si apre da sola. L’apertura non sta nel disegno. L’ordine nuovo non cambia la chiave già scelta |
| T06 | fatto | | finestra su Xvfb: Blocca console nasconde codice e sessioni recenti; Sblocca torna alla schermata; `inattivita_non_chiude_la_sessione`, `blocco_nasconde_i_dati_e_non_chiude` | Il blocco manuale non chiude. L’inattività non chiude (D41). Blocco di Windows e preavviso di inattività della scheda restano da fare |
| T07 | fatto | | finestra su Xvfb: prima del collegamento «Name from the code, not yet checked»; in sessione «Cliente C07 · MAC-C07» con «Confirmed»; `nome_previsto_e_verificato_devono_coincidere`, `nome_rifiutato_chiede_un_codice_nuovo` | Il nome del codice è indicativo. In sessione valgono cliente e macchina del certificato. Se non coincidono, la sessione non si apre e si chiede un codice nuovo |
| T08 | fatto | | finestra su Xvfb: cliente A con mouse e file; cliente B con le due caselle spente; richiesta «Il tecnico chiede: schermo»; sola visione, comandi e file indisponibili; `permessi_del_cliente_successivo_ripartono_spenti`, `consenso_non_supera_quanto_chiesto`, `consenso_oltre_il_chiesto_si_rifiuta` | Ogni cliente riparte dalla sola visione. Il consenso non supera quanto chiesto |
| T09 | fatto | | finestra su Xvfb: codice su due righe; QR da immagine; immagine senza QR; vecchio invito; scadenza «The code expires in 59:23» con l’ora del server; `codice_su_piu_righe_e_invito_vecchio`, `orologio_del_pc_non_cambia_la_scadenza_del_server`, `qr_valido_e_immagine_senza_qr`, `codice_durante_la_sessione_e_invito_del_collega` | Incolla e immagine nello stesso riquadro. La cronologia non tiene il codice. L’orologio del PC non decide la scadenza |
| T11 | fatto | | finestra su Xvfb con due clienti: durante l’attesa di B si torna a A e si scrive in chat; all’accettazione di B il titolo resta su A e la scheda di B dice Ready; apertura solo dal clic; `attesa_usa_ora_del_server`, `attesa_non_blocca_le_altre_sessioni` | La richiesta in corso ha macchina, identificativo, stato e tempo rimasto secondo il server. Il consenso arrivato altrove non sposta il fuoco |
| T12 | fatto | | finestra su Xvfb: rifiuto «Ask for a new code»; scadenza «Use the code now shown on the customer PC»; centralino spento «Server not reachable… The code was not used»; certificato mancante «Program not configured»; copia tecnica senza codice, token o PIN; `errori_dopo_invio_hanno_un_recupero_distinto`, `copia_tecnica_senza_segreti` | Dopo Collegati ogni errore ha fase, richiesta e consumo del codice. La lettura del codice resta generica |
| T17 | fatto | | `adatta_mostra_tutti_i_bordi`; finestra su Xvfb: Adatta 990×556 con bande, quattro angoli e centro; Riempi taglia e mostra «Fill crops the edges»; 1:1 resta | Adatta usa il minore dei due rapporti. I clic nelle bande non partono. Riempi resta esplicito |
| T18 | fatto | | `zoom_e_formati_tengono_i_bordi`; finestra su Xvfb a 1280×800: −, Fit, + e Reset view interi; 125%, 150%, 200%; selettore «Screen 1 · 1280×720» e «Screen 2 · 1024×768»; Reset view torna ad Adatta con i bordi di Screen 2 | Laboratorio: niente DPI vero, verticale, ultrawide, distacco fisico né griglia. Il puntatore in sola visione non è stato cliccato; la prova unità tiene il centro a 125%. Ritratto, ultrawide e distacco sono nella prova unità |
| T19 | fatto | | Finestra su Xvfb a 800×800: barra compatta con destinazione, Confirmed, View only, Release, More ed End; il bordo alto dello schermo remoto resta visibile. More apre le azioni rare. Ctrl+Maiusc+B passa alla barra intera e il bordo alto resta visibile. Finestra a 1920×1040: stesso bordo alto sotto la barra. Un clic sulla barra non cambia lo schermo | Lo schermo sintetico non ha un menu remoto da aprire. Il menu vero resta da collaudare su Windows. Release in sola visione resta spento |
| T20 | fatto | | `stato_distingue_fuoco_e_permesso`, `la_scorciatoia_rilascia_e_non_arriva_alla_macchina`, `passando_a_un_altra_finestra_i_tasti_si_rilasciano`; finestra su Xvfb: View only e Keys: this PC; dopo il consenso You can control; clic sullo schermo You are controlling e Keys: customer; clic in chat scrive in locale e torna a Keys: this PC; Ctrl+Maiusc+F9 rilascia; a 800 px la barra compatta mostra ancora lo stato | Ctrl+Maiusc+Esc apre Gestione attività su Windows e questo desktop lo intercetta. Ctrl+Alt+F8 qui diventa il cambio console. Lo schermo sintetico non mostra i caratteri remoti. Colleague controlling è nella prova unità: un solo tecnico in laboratorio |
| T21 | fatto | | `schede_distinguono_nomi_uguali_e_cliente_lungo`; finestra su Xvfb: schede «Cliente C07 · MAC-C07» e «Cliente T11 · MAC-T11»; clic e Tab+Invio cambiano scheda; a 800 px l’elenco è verticale | Laboratorio: due macchine, non dieci. Nomi uguali, cliente lungo, non letti, controllo, chiamata e REC sono nella prova unità |
| T22 | fatto | | `chiusura_nascosta_da_un_solo_avviso`; finestra su Xvfb: A in REC, B visibile; A terminata dal cliente; un avviso «closed. Recording saved.»; file WebM 18 s; timer di A fermo a 0:20; B resta selezionata e il suo tempo continua; Blocca console nasconde i dati | La chiusura arriva tra due fotogrammi: l’avviso parte la prima volta che la scheda risulta chiusa. Laboratorio: due macchine |
| T23 | fatto | | `passa_solo_il_responsabile_e_nessuno_esce`, `se_il_responsabile_esce_resta_un_responsabile`, `passa_solo_il_responsabile_e_solo_se_c_e_un_collega`; 55 prove cliente, 51 tecnico, prove server | Un solo responsabile; passa la responsabilità senza cambiare permessi e senza far uscire nessuno. Se esce, la prende chi è entrato prima. Tolto il vecchio gettone. «Colleague controlling» viene dal PC del cliente. Finestra con due tecnici da ripassare |
| T24 | fatto | | `omonimi_si_distinguono`, `omonimi_e_responsabile_si_vedono` | Azioni sulla sessione, non sul nome. Omonimi con azienda, poi numero. Il centralino riconosce la persona dalla chiave |
| T26 | già risolto | | prove di `link.rs` sull’originale | Sotto ogni messaggio tradotto resta il testo originale; traduzione incerta segnalata; senza modelli il testo resta originale con avviso. Modelli veri: gruppo `traduzione` |
| T27 | fatto | | `stato_audio_dice_chi_sente_e_tutti_i_guasti` | La finestra del telefono dice se il cliente sente e mostra tutti i guasti, non solo il primo |
| T36 | fatto | | `l_esito_lo_sceglie_il_tecnico` | Nessun esito già scelto: senza scelta il rapporto non si salva |
| T37 | fatto | | clippy, prove tecnico | Se il file non si salva la sessione resta aperta e i testi restano. Il riepilogo dice se è partito anche verso il cliente, senza dire «consegnato» |
| T29 | fatto | | `riprova_continua_da_dove_era`; 24 prove file | Ogni esito dice verso, stato nella lingua della finestra e percorso vero. «Riprova» sui file non partiti |
| T30 | fatto | | `riprova_continua_da_dove_era`, `il_file_riprende_dopo_una_caduta`, `non_si_sovrascrive_un_file_esistente` | Annullato a metà: la parte arrivata resta e il nuovo invio continua da lì, senza doppioni |
| T38 | fatto | | `ogni_chiave_vede_solo_la_sua_cronologia`, `senza_chiave_niente_cronologia_ne_schede` | Un file per persona. Cambiando la cartella dei file la cronologia non si perde più. Il vecchio file comune non si legge più |
| T39 | fatto | | `un_rapporto_scritto_non_si_perde_in_silenzio` | Uscendo con un rapporto scritto e non salvato si chiede conferma. Finestra da ripassare |
| T32 | già risolto | | `finestra_cresce_senza_coda_e_cala_con_la_coda`, `datagrammi_fanno_salire_la_banda_del_video`, `rete_scarsa_sessione_reattiva` | Banda e risoluzione del video seguono la rete misurata |
| T41, T42 | fatto | | `contrasto_testo_tecnico` | Nel tema scuro del tecnico alcune scritte erano bianche su fondo quasi bianco: ora il colore si sceglie dal fondo. Almeno 4,5:1 nei due temi |
| T43 | già risolto | | T18, T19 su Xvfb a 800 px | Barra compatta, dialoghi e riepilogo che si impilano |
| T44 | scritto, serve Dima | | `cargo tree` nel gruppo `pacchetto`: lettore solo nel tecnico | Pulsanti solo icona con nome e contorno con Tab. Il lettore di schermo si accende con la funzione `lettore`, solo compilando il tecnico da solo. Da sentire con l’Assistente vocale di Windows |
| T45 | fatto | e25035e | `ogni_scritta_ha_l_italiano`, `i_valori_restano_e_lo_sconosciuto_resta_inglese`; percorso intero guardato a schermo in italiano, tema chiaro, e attesa anche in tema scuro | Tutte le finestre del tecnico in italiano o inglese, cambio subito. Le frasi fisse stanno in `ui-common/src/lingua.rs`. Chat e rapporto PDF hanno la loro lingua |
| T46 | fatto | | `la_barra_non_dice_che_si_puo_comandare_se_non_e_vero`, `un_guasto_si_dice_anche_mentre_si_annota` | Le regole su chi può comandare stanno in `ui-tech/src/stato.rs`, senza finestra. Prima barra e chat le calcolavano a parte: a rete caduta la barra diceva ancora «Puoi comandare» |
| T35 | fatto | | esempio `insieme`; `un_pezzo_perso_si_chiede_e_sblocca_le_immagini_dopo`, `un_immagine_grande_su_linea_lenta_non_e_persa`, `ultimo_aggiornamento_perso_si_richiede` | La misura ha trovato blocchi dello schermo di 3-5 secondi su 10 e 4 Mbit/s: un solo pacchetto perso costava un’immagine intera. Ora si rimandano solo i pezzi persi |
| 6.3 | fatto | | | T44 da provare con l’Assistente vocale |
| PC approvati (D18, D19) | fatto | 22136aa | `un_pc_nuovo_lavora_solo_dopo_la_chiave_madre`, `il_certificato_decide_i_clienti_del_tecnico`, `chi_non_ha_la_chiave_del_pc_non_chiede`, `approvazione_e_rimozione_restano_dopo_il_riavvio`, `una_chiave_non_riempie_l_attesa`; provato a schermo da zero | Mancava: un PC nuovo si poteva ammettere solo scrivendo a mano un file sul server. Ora il PC chiede da solo e l’IT approva dalla finestra con la chiave madre |
| Sessione interrotta | fatto | 25557cb | `codice_durante_la_sessione_e_invito_del_collega` | Dopo una chiusura improvvisa, per 15 minuti il tecnico entrava come «collega» e non poteva chiedere mouse e file |
| 6.4 | fatto | | `tests/stato.rs`, `tests/collegamento.rs`, `tests/it.rs` | |
| B08, B09 | fatto | | `il_blocco_ricorda_data_autore_e_motivo_dopo_un_riavvio`; `blocco_vecchio_senza_data_non_mostra_il_1970`; `tolto_il_blocco_si_dice_se_resta_la_revoca` | Nessuna |
| B11 | fatto | | `elenco_nuovo_ma_piu_vecchio_si_segnala_e_non_si_usa`; `elenco_in_scadenza_avvisa_prima` | Nessuna |
| B12, B13 | fatto | | `chiave_conosciuta_non_vuol_dire_collegata` | Un solo profilo IT, per scelta |
| B16, B18 | già risolto | | `rifiuto_brucia_il_codice`; `annulla_dopo_consenso_vince_se_il_tecnico_non_e_entrato`; `risposta_tardiva_non_cambia_l_esito` | Nessuna |
| B17 | già risolto | | `consenso_scade_con_orologio_finto`; conto alla rovescia in `window.rs` del cliente e `app.rs` del tecnico, con l’orologio del server | Nessuna |
| B19, B23, B25 | fatto | | `accettata_non_vuol_dire_collegata_e_ogni_pc_conta_da_solo` | Nessuna |
| B24 | fatto | | `il_posto_si_libera_anche_se_nessuno_chiama` | Nessuna |
| B26 | già risolto | | prova del limite di 100 sessioni in `broker.rs`; `due_tecnici_stesso_codice_ne_passa_uno`; `quarto_tecnico_rifiutato` | Nessuna |
| B27, B28 | fatto | | `relay_limita_le_connessioni_per_indirizzo` | Misura su una sede vera: serve Dima |
| B29, B31 | fatto | | finestra guardata a schermo | Quantità di dati e tipo di rete, mai qualità inventate |
| B30 | fatto | | esempio `insieme`, 15 secondi per prova, ambiente cloud | Schermo, file e telefono insieme: vedi tabella sotto |
| B33 | fatto | | esempio `carico`, archivio su disco: con 100 sessioni accesso p50 1,78 ms, p99 2,43 ms; battito p50 0,41 ms | Il battito scrive una riga sola. Il resto riscrive le tabelle, ma costa circa 2 ms: non si cambia. Da rifare sul PC del server |
| B34 | fatto | | `si_firma_mentre_il_server_scrive`; `la_copia_non_ferma_il_server`; `carico` con 167 copie di seguito: accesso p99 3,35 ms, battito p99 0,54 ms | Da rifare sul PC del server |
| B39 | fatto | | `la_misura_conta_le_sottocartelle_e_dice_se_e_parziale`; `disco_quasi_pieno_ferma_le_nuove_assistenze_e_poi_riparte` | Nessuna |
| B42 | fatto | | `si_firma_mentre_il_server_scrive`; `un_rifiuto_non_e_un_guasto_e_una_copia_fallita_si` | Nessuna |
| B43, B44, B45 | fatto | | finestra guardata a schermo | La console che rileggeva tutto non c’è più. Un errore di lettura si dice, non diventa elenco vuoto |
| B49, B50 | fatto | | `un_rifiuto_non_e_un_guasto_e_una_copia_fallita_si` | Date locali ovunque, scarto UTC nel log |
| 7.1 | fatto | | `scripts/accettazione.py`; `nessuna_porta_in_ascolto_sui_due_pc` | 21 garanzie con le loro prove in [accettazione.md](accettazione.md). A ogni invio si controlla che le prove citate esistano |
| 7.2 | fatto | | `scripts/licenze.py`; dati casuali | Vedi tabella 7.2 sotto |
| 7.3 | fatto, resta Dima | | esempio `insieme` con 1, 2, 3 e 6 assistenze | Misure sotto. Prova di 24 ore: serve Dima |
| 7.4 | fatto | | `un_si_nato_prima_dello_stop_non_vale`, `stop_e_tempo_tolgono_il_biglietto`, `solo_un_processo_alto_mette_l_etichetta_alta`, `l_aiuto_manda_lo_schermo_e_si_chiude_con_la_rete`, `dopo_lo_stop_si_alza_e_non_si_preme` | Riletti servizio, tubi, aiuti, processo di rete, `unsafe`, biglietto, installatore, aggiornamento e log. Elenco sotto |
| 7.5 | fatto | | | Riscritto il manuale del costruttore; nuovi [manuale IT](manuale-it.md) e [istruzioni per l’operatore](istruzioni-operatore.md) |
| 7.6 | elenco fatto, serve Dima | | | [collaudo-windows.md](collaudo-windows.md): un solo elenco, prima lo stop |
| 8 | fatto | 291e689 | gruppo `completo` #310, senza traduzione: codice, servizi su Windows, telefono su tre browser, pacchetto. Tutto verde al primo giro | Pacchetto di 29 MB, disponibile fino al 13/01/2027. Dopo `291e689` sono cambiati solo documenti |
| 9 | fatto | a4ee9b9 | `prove_servizio.rs` (5 prove, anche sul tubo vero di Windows), `ci-installa-servizio.ps1`, `check` e `telefono` nel #328 su `a4ee9b9`, `servizi` #330 su `641f7ea`, `pacchetto` #332 su `4454e4a`: verdi | Con il servizio l’assistenza ha tutte le funzioni: chat, file, REC, colleghi, ripresa, blocco, scelta dello schermo, qualità. Scelta «Solo vedere». Installatore sulla chiavetta del cliente |

## Tentativi

| Punto | Errore, prima riga | Causa ipotizzata | Modifica provata | Esito |
|---|---|---|---|---|
| 2D CI servizi | finestra Consenti non trovata | PowerShell 5.1 passa `$null` a FindWindow come stringa vuota | Cerca classe `TERSConsenti` e titolo `TERS Industry` | superato: Consenti trovato |
| 2D CI servizi | prova utente normale senza esito ok | lo script pretendeva `4 passed`; ora le prove sono 5 | Accetta `ok` con zero fallimenti | superato |
| 2D CI servizi | dopo remove resta il servizio | errore vero nascosto; rete non scriveva il certificato macchina in Program Files | Certificato in ProgramData; finally stampa il log del percorso | superato: codice e Consenti arrivati |
| 2D CI servizi | clic simulato non arrivato: Consenti ancora aperta | clic a `L+70,T+100` cade sopra Allow, sulla barra del titolo | Cerca il pulsante Allow e clicca al centro | da rilanciare: il giro `b8d93fb` si è fermato prima, alla pulizia iniziale |
| 2D CI servizi | `rimozione servizio=1 rete=1` e `non installato` | `Rimuovi` all'avvio pretendeva uscita 0 anche se i servizi non c'erano ancora | Se l'uscita dice `non installato`, la pulizia iniziale non è un errore; gli altri errori restano | superato |
| 2D CI servizi | rete non avviata su richiesta: START_PENDING | dopo `inheritance:r` l'account `NT SERVICE\ters-industry-rete` non era nell'ACL | Lettura per l'account rete sulla cartella e sull'exe; in errore si stampa `queryex` | da rilanciare |
| 1.7 remove | servizio ancora presente dopo remove | delete subito dopo stop, senza attendere fermo; finally nascondeva il primo errore | Attesa fino a 30 s; stop chiude Consenti; lo script stampa primo errore e poi rimozione | superato: gruppo `servizi` su `d2337b4`, uscita 0 e servizi assenti dopo remove |
| 1.7 Consenti | finestra Consenti non avviata dal servizio | il servizio non avrebbe lanciato Consenti | Letto il codice: il servizio lancia `consenti --nome`. Sul giro `343dcfa` Consenti è partito; il codice del percorso non è arrivato | ipotesi non confermata |

| 9 installatore | la rete si è spenta da sola | Al primo avvio Windows crea l’account del servizio: 14–19 secondi | Attesa più lunga nella prova; il programma del cliente aspetta già 30 secondi e riprova | superato |
| 9 installatore | Stop-Service non riuscito | Con il server irraggiungibile la rete finiva prima il tentativo di collegamento | Lo stop taglia il tentativo entro 2 secondi; la chiusura è dichiarata a Windows | superato: difetto vero |
| 9 servizio | nuova assistenza chiesta mentre la rete si chiude | Il servizio la dava per avviata e restava fermo | La richiesta resta valida finché la rete non è ripartita | superato: difetto trovato rileggendo |

## Punti bloccati

| Punto | Errore | Tentativi | Ipotesi rimasta | Che cosa servirebbe |
|---|---|---|---|---|
| 0.1 dispatch `servizi` | HTTP 403 Resource not accessible by integration | 2 | il token dell'integrazione non può avviare workflow a mano | permesso di dispatch, oppure Dima lancia il gruppo |

## Misure del 30/12/2026

Schermo 1920×1080 in movimento, 15 secondi per prova, rete simulata, computer con 2 processori. Non è
un PC Windows vero.

| Linea del cliente | Che cosa passa | Mouse → schermo, metà dei casi | 95% dei casi | Immagini al secondo | File |
|---|---|---|---|---|---|
| 50 Mbit/s | solo schermo | 95 ms | 101 ms | 14 | |
| 50 Mbit/s | schermo, file, telefono | 175 ms | 320 ms | 14 | 36 Mbit/s |
| 10 Mbit/s | solo schermo | 162 ms | 224 ms | 14 | |
| 10 Mbit/s | schermo, file, telefono | 246 ms | 1,2 s | 11 | 4 Mbit/s |
| 4 Mbit/s con perdite | solo schermo | 228 ms | 374 ms | 15 | |
| 4 Mbit/s con perdite | schermo e file | 420 ms | 1,4 s | 10 | 1 Mbit/s |

Prima della correzione, su 10 Mbit/s con un file il 95% arrivava a 3,8 secondi con 5 immagini al secondo.
Più sessioni insieme sulla stessa linea da 50 Mbit/s: da 1 a 3 nessuna differenza; con 6 il 95% sale a
circa 1 secondo, con il processore della prova al limite.

| 7.2 | Stato |
|---|---|
| Licenze | `scripts/licenze.py` a ogni invio: 443 librerie, tutte permissive |
| Elenco componenti e testi delle licenze | nel pacchetto: `componenti.cdx.json`, `LICENZE-TERZI.txt` |
| Due compilazioni confrontate | server su Linux: **identiche** se la cartella è la stessa. In cartelle diverse cambiano: nel programma restano i percorsi dei file generati dalle librerie grafiche (`glutin`). Da rifare per Windows |
| Dati casuali prolungati | 8 prove, 2 milioni di casi ciascuna, nessun errore nel programma. Una prova si fermava da sola per i troppi casi scartati: corretta |
| Vulnerabilità note delle librerie | `scripts/difetti-noti.py` nel gruppo `pacchetto`: con un difetto noto il pacchetto non si crea. Il 30/12 ne ha trovati 2 in `zbus`, usata solo su Linux: aggiornata. Tre librerie non sono più curate dai loro autori (`paste`, `rustybuzz`, `ttf-parser`), senza difetti noti |

## Problemi trovati nella revisione 7.4

| Dove | Problema | Correzione |
|---|---|---|
| Servizio, stop | Uno stop arrivato mentre si chiudeva la finestra Consenti poteva andare perso: il sì accendeva l’accesso completo dopo lo stop | Ogni stop apre un giro nuovo; un sì del giro prima non vale |
| Servizio, ripresa | Dopo uno stop il biglietto di ripresa restava sul disco: la rete ripartiva e il tecnico poteva rientrare senza consenso, entro 10 minuti | Lo stop e la chiave tolta cancellano il biglietto. La ripresa vale solo mentre si verifica il tecnico |
| Servizio, ripresa | Un biglietto scaduto faceva ripartire la rete di continuo | Dopo 10 minuti si toglie |
| Servizio, aiuti | Il servizio ricordava solo il numero dell’aiuto: finito quello, lo stop poteva chiudere un altro programma con lo stesso numero, e l’aiuto non ripartiva | Il servizio tiene il processo aperto; un aiuto finito riparte dopo 2 secondi |
| Tubi locali | Un programma qualunque poteva occupare il nome di un tubo e fingersi il servizio | Si controlla chi lo ha creato |
| Aggiornamento | `tasklist` cercato prima accanto al programma: un file con quel nome sarebbe partito al suo posto | Percorso pieno di Windows |
| Tubo dell’aiuto | L’aiuto gira con l’utente della macchina: con il controllo su chi ha creato il tubo, la rete lo avrebbe rifiutato nella versione definitiva | Il tubo dell’aiuto porta l’etichetta di integrità alta, che un programma normale non può mettere |
| Tasti dopo lo stop | Ctrl, Maiusc, Alt o Windows premuti dal tecnico potevano restare giù se lo stop o un guasto chiudeva l’aiuto | L’aiuto li alza sempre quando perde la rete; dopo uno stop li alza un processo a parte |
| Riavvio e Ctrl+Alt+Canc a distanza | La richiesta bloccava il processo di rete, che si sarebbe interrotto | Va su un filo a parte |
| Testo del tecnico | Un testo con «esegui», «SAS» o un percorso come `C:\` veniva scartato | Passa come testo da scrivere |
| Memoria | Con la finestra del cliente ferma, i messaggi del tecnico si accumulavano senza limite | Al massimo 256 messaggi e 1024 comandi in attesa |
| Altro utente dello stesso PC | Poteva leggere codice e chat o avviare un’assistenza | Solo chi è alla console. Fermare resta possibile a tutti |
| Consenti | Un clic destinato ad altro, mentre compariva la finestra, valeva come sì | Il pulsante risponde dopo 0,7 secondi |
| Installazione | Non si guardava il proprietario dei file, che può cambiarne i permessi | Proprietario solo SYSTEM, amministratori o Windows |
| Prove dei tubi | Non giravano mai su Windows: si compilavano soltanto | Nuovo passo nel gruppo `servizi` |
| E-mail in inglese | Diceva che il codice vale 10 minuti | Vale un’ora |

Rischio rimasto: il nome mostrato in Consenti arriva dal processo di rete. Se quel processo fosse
compromesso potrebbe mostrare un altro nome.
