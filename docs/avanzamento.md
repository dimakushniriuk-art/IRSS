# TERS Industry: avanzamento dei punti

Ultimo punto finito: **C48, C51, C53**
Punto in corso: **6.3**
Prossima azione precisa: T05 e T06, poi il resto del programma del tecnico.

Niente segreti in questo file.

## Tabella principale

| Punto | Stato | Commit | Prova eseguita | Note |
|---|---|---|---|---|
| 2D CI servizi | fatto | d2337b4 | gruppo `servizi` su `d2337b4`: 5 prove servizio, Consenti avviata, clic simulato rifiutato, percorso ok, remove senza servizi rimasti | Il clic vero resta C1E.6. Gruppo `check` su `d2337b4`: clippy `-D warnings` |
| 2D CI check | parziale | d2337b4 | gruppo `check` su `d2337b4`: clippy senza sim-usb, `needless_borrow` e `expect_used` | Clippy corretto in locale. Gruppo da rilanciare |
| 2D C1E.6 clic vero | serve Dima | | | Collaudo sul PC |
| 2D C1E.3 tocco | serve Dima | | | Se il tocco è marcato iniettato, annotare; non si indebolisce il rifiuto |
| 0.1 | parziale | a908383 | CI #225 su `94ca7fd`: solo `leggeri` verde; check, servizi, telefono, traduzione, pacchetto saltati | `servizi` a mano: dispatch HTTP 403, da rilanciare |
| 0.2 | parziale | f3790f2 | `senza_cartella_modelli_il_traduttore_resta_spento` | Pacchetto Windows senza modelli da creare con gruppo `pacchetto` |
| 0.3 | fatto | 668f20a | `cmp` AGENTS/CLAUDE, controllo nome | `unsafe` solo in `sessione-nt` |
| 0.4 | fatto | 94ca7fd | formato, clippy e test del tecnico; controlli nome, PIN e documentazione | Questo file |
| 1.0 | parziale | 3221709 | `consenti_secs_predefinito_e_modificabile`; clippy `sessione-nt`; check Windows GNU | Codice, Consenti alto, chat, stop e seconda assistenza già nel programma. Attesa Consenti 120 s, `consenti-secs` 30–600. Finestra Windows da ripassare con `servizi` |
| 1.1 | parziale | ebfde7a | `comando_valido_passa`, `comando_rifiutato`, `tubo_aiuto_assente_senza_consenso`; clippy e check Windows GNU | Aiuto elevato dopo consenso completo; comandi solo dalla rete. Finestra di amministratore e gruppo `servizi` da provare. Clic vero: serve Dima |
| 1.2 | parziale | ee0e42b | `tasto_windows_passa`, `combinazione_stop_del_tecnico_si_scarta`, `combinazione_iniettata_non_ferma` | Tasto Windows nel filtro e nel tecnico. Stop del tecnico scartato. Rilascio a fine aiuto. Prova Windows con `servizi` |
| 1.3 | parziale | 43a200b | `winlogon_niente_tasti_mouse_si`, `winlogon_clic_su_tastiera_schermo_rifiutato`, `desktop_e_aiuto`; clippy e check Windows GNU | Aiuto SYSTEM su Winlogon, solo mouse. Tasti e testo del tecnico scartati. Clic sulla tastiera a schermo scartati. Accesso/UAC veri: gruppo `servizi` e collaudo |
| 1.4 | parziale | 4afe406 | `sas_politica`, `sas_parte_solo_con_consenso_completo`, `inerte_rifiuta_schermo_comandi_sas`; clippy e check Windows GNU | SAS dal tecnico alla rete al servizio. Politica salvata in installazione. SendSAS vero: gruppo `servizi` |
| 1.5 | parziale | | `biglietto_valido_passa`, `rifiuti_del_biglietto`, `seconda_ripresa_e_gia_usata`, `altro_tecnico_non_riprende`, `consuma_su_disco_non_scrivibile_fallisce`, `ripresa_riuscita_chiede_ancora_la_risposta_firmata`, `ripresa_con_disco_non_scrivibile_si_rifiuta` | Dopo il biglietto la rete manda la risposta firmata, senza nuova finestra. Se `consuma` fallisce la ripresa si nega. Riavvio Windows vero: gruppo `servizi` e collaudo |
| 1.6 | parziale | | `combinazione_tenuta_due_secondi_ferma`, `combinazione_iniettata_non_ferma`, `comando_rifiutato` | Gli aiuti armano la combinazione fisica e chiedono ferma. Chiave tolta già vista dal servizio. Stop su UAC, oscuramento e rete assente: gruppo `servizi` e collaudo |
| 1.7 | parziale | | `install_fuori_program_files_rifiuta`; clippy Windows GNU di `remove` | Remove aspetta lo stato fermo fino a 30 secondi, altrimenti errore. Stop non resta su Consenti. Lo script CI stampa il primo errore e poi quello della rimozione. Gruppo `servizi` da rilanciare: dispatch ancora 403 |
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
| 2.2 | parziale | | `pdf_con_testi_e_immagini`, `token_chiari_ters` | Nome esteso nel PDF. Tecnico nero, cliente blu. Loghi kit 2.0: serve Dima |
| 2.3 | fatto | | `rec_vale_solo_se_la_barra_e_mostrata` | Termina in alto, testo intero, 48 punti. A schermo oscurato: nome, Termina, combinazione. Codice grande a gruppi di 4 con copia |
| 3.1 | fatto | | `forme_testo_e_qr_andata_e_ritorno`, `due_tecnici_insieme_e_caccia`, `tutti_i_tecnici_comandano_insieme`, `rinnovo_e_riserva_di_un_certificato_buono`; 46 prove cliente; prove server | Vecchio codice e invito rifiutati. Due tecnici insieme. Comandi senza PIN. Script e testi restano al 3.2 |
| 3.2 | fatto | | `certificato_di_altra_ca_e_vecchio_codice_rifiutati`; `documentazione.py --controlla`; `controlla-pin.py` | Script sul flusso `collega`, senza PIN. Testi e aiuti aggiornati. Prove di rifiuto del vecchio codice tenute |
| 3.3 | fatto | 8db6287 | `forme_testo_e_qr_andata_e_ritorno`; `due_tecnici_insieme_e_caccia`; `certificato_di_altra_ca_e_vecchio_codice_rifiutati`; `controlla-nome.py`; `abusi`; clippy e test dei crate del blocco | Eccezioni del vecchio nome solo nei documenti storici. Prefissi vecchi fuori dal codice corrente. Vecchio codice rifiutato. Due tecnici insieme |
| 4.1 | fatto | | `master_dello_stesso_cliente_entra_e_l_altra_no`; `master_stesso_cliente_apre_altra_no`; 47 prove cliente; prove server | Chiave propria o master dello stesso cliente. Master di altro cliente rifiutata. Uso master evidenziato nel log |
| 4.2 | parziale | | `piv_senza_hardware_rifiuta`; `senza_chiave_la_macchina_non_si_apre`; rilascio senza `sim-usb` rifiuta | Servizio, rete e biglietto aprono la chiave da `ChiaveMacchina::apri`. Senza chiave vera il rilascio rifiuta. Chiave vera: serve Dima |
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
| 5.2 | parziale | | `manutenzione_rifiuta_nuova_assistenza_e_lascia_chiudere`; `due_centralini_sulla_stessa_cartella_non_rompono_il_registro`; `servizio_server_solo_windows`; clippy Windows GNU | Servizio, manutenzione, seconda istanza, installatore che non cancella i dati. Pagina telefono in errore: il centralino resta acceso. Prova installata solo su GitHub, gruppo `servizi` |
| 5.3 | fatto | | `console_web_si_rifiuta`; `help_esce_con_zero`; prove login amministratore e blocco | Console web tolta. `--console` si rifiuta. Resta la pagina del telefono |
| 5.4 | fatto | | `aggiunta_senza_madre_si_rifiuta`; `aggiunta_con_madre_e_blocco_senza_madre`; `blocco_chiude_la_sessione_aperta` | Finestra locale: cerca, aggiunge con chiave madre, blocca e rimuove senza madre, legge il registro. I13: una persona in laboratorio |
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
| 6.3 | in corso | | | T05–T09, T11, T12, T17–T24, T26, T27, T29, T30, T32, T35–T39, T41–T46 |
| 6.4 | da fare | | | B08, B09, B11–B13, B16–B19, B23–B31, B33, B34, B39, B42–B45, B49, B50 |
| 7.1 | da fare | | | |
| 7.2 | da fare | | | |
| 7.3 | da fare | | | Prova 24 ore: serve Dima |
| 7.4 | da fare | | | |
| 7.5 | da fare | | | |
| 7.6 | da fare | | | Elenco collaudo; esecuzione serve Dima |
| 8 | da fare | | | Solo dopo i blocchi 0–7 |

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

## Punti bloccati

| Punto | Errore | Tentativi | Ipotesi rimasta | Che cosa servirebbe |
|---|---|---|---|---|
| 0.1 dispatch `servizi` | HTTP 403 Resource not accessible by integration | 2 | il token dell'integrazione non può avviare workflow a mano | permesso di dispatch, oppure Dima lancia il gruppo |
