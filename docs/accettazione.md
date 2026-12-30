# TERS Industry: prove di accettazione

Che cosa il programma deve garantire e quale prova automatica lo controlla. Le prove usano chiavi
simulate. Quelle con «PC» vanno ripetute da Dima: vedi [collaudo-windows.md](collaudo-windows.md).

| # | Che cosa deve succedere | Prove automatiche | Dove |
|---|---|---|---|
| A1 | Dopo il collegamento il codice vecchio non vale più e ne nasce uno nuovo | `codice_durante_la_sessione_e_invito_del_collega`, `revoca_codice_ne_emette_uno_nuovo_e_il_vecchio_non_vale` | server, cliente |
| A2 | Un secondo tecnico entra senza che il cliente faccia nulla; il cliente vede un avviso | `codice_durante_la_sessione_e_invito_del_collega`, `due_tecnici_sulla_stessa_macchina`, `invitato_vede_lo_schermo_ma_il_comando_vuole_un_nuovo_consenso` | server, cliente |
| A3 | Un tecnico esce e gli altri continuano | `primo_tecnico_esce_il_secondo_continua`, `chiave_del_primo_tecnico_lascia_il_secondo` | cliente |
| A4 | Uscito l’ultimo, servono codice nuovo e nuovo Consenti | `rifiuto_poi_codice_riusato_rifiutato_e_codice_nuovo`, `un_si_nato_prima_dello_stop_non_vale`; seconda assistenza nel gruppo `servizi` | cliente, servizio |
| A5 | Al massimo tre tecnici insieme | `quarto_tecnico_rifiutato`, `tre_tecnici_e_il_quarto_rifiutato` | server |
| A6 | Chiave scaduta, bloccata, sconosciuta, di altro ruolo o di altra macchina: rifiutata | `certificato_scaduto`, `soggetto_bloccato_non_fa_login`, `tecnico_revocato_dopo_il_login`, `certificato_di_altra_ca`, `certificato_tecnico_non_vale_come_macchina`, `amministratore_non_fa_login_da_tecnico`, `macchina_sconosciuta`, `tecnico_non_abilitato_per_il_cliente` | certificati, server |
| A7 | Codice errato, scaduto, usato o revocato: stesso messaggio | `tecnico_non_autorizzato_e_messaggio_unico`, `codice_scaduto_revocato_o_gia_usato_e_non_valido` | server |
| A8 | Cinque errori bloccano per 15 minuti | `cinque_errori_bloccano` | server |
| A9 | Due usi dello stesso codice insieme: ne passa uno | `due_tecnici_stesso_codice_ne_passa_uno`, `secondo_tecnico_non_prende_lo_stesso_codice` | server |
| A10 | Messaggio reinviato o modificato: rifiutato | `richiesta_ripetuta_rifiutata`, `registrazione_ripetuta_e_nonce_riusato_rifiutati`, `firma_con_campo_cambiato_rifiuta`, `consenso_parziale_e_campo_cambiato`, `sfida_di_login_monouso` | server |
| A11 | Il server presenta un tecnico falso: il PC del cliente se ne accorge | `tecnico_falso_scoperto_dal_cliente`, `relay_intermediario_scoperto`, `certificato_diverso_da_quello_mostrato_non_entra` | cliente, trasporto |
| A12 | Nessun codice in registro, archivio o file temporanei | `debug_api_non_stampa_il_codice`, `disco_e_riavvio_senza_il_codice`, `registro_senza_codice_e_riavvio_svuota` | server |
| A13 | Nessuna porta in ascolto sul PC del tecnico e su quello del cliente | `nessuna_porta_in_ascolto_sui_due_pc` | robustezza |
| A14 | Rete assente 30 secondi: l’assistenza riprende, i comandi vecchi si buttano | `rete_assente_trenta_secondi_riprende_senza_comandi_vecchi` | cliente |
| A15 | Rete assente oltre il tempo: l’assistenza si chiude | `rete_assente_oltre_la_ripresa_chiude` | cliente. La prova usa 30 secondi, il valore vero è 2 minuti |
| A16 | Un file interrotto riprende da dove era e arriva uguale | `il_file_riprende_dopo_una_caduta`, `riprova_continua_da_dove_era`, `contenuto_alterato_rifiutato_e_scartato` | file |
| A17 | Rapporto PDF nella lingua di ciascuno | `pdf_con_testi_e_immagini`, `ogni_scritta_ha_l_italiano` | finestre |
| A18 | REC parte solo se il cliente vede l’avviso | `rec_prima_del_fotogramma_e_chat_file_non_sul_server`, `registrazione_parte_solo_dopo_rec_e_si_ferma_se_manca` | cliente, tecnico |
| A19 | Ogni stop chiude davvero: Termina, tasti, chiave tolta, blocco dal server | `stop_con_coda_piena_chiude_senza_il_messaggio_end`, `combinazione_tenuta_due_secondi_ferma`, `chiave_tolta_durante_la_sessione_chiude_entro_un_secondo`, `chiave_tolta_chiude_anche_gli_invitati_e_con_la_rete_ferma`, `blocco_chiude_le_sessioni_aperte`, `ogni_stop_porta_a_inerte` | cliente, server, servizio; PC |
| A20 | Uno stop vale anche per un sì in arrivo e per la ripresa dopo il riavvio | `un_si_nato_prima_dello_stop_non_vale`, `stop_e_tempo_tolgono_il_biglietto` | servizio |
| A21 | Una chiave funziona solo sui PC approvati | `un_pc_nuovo_lavora_solo_dopo_la_chiave_madre`, `approvazione_e_rimozione_restano_dopo_il_riavvio` | server |
| A22 | Con il servizio di Windows l’assistenza è la stessa e il cliente può concedere solo di vedere | `assistenza_intera_col_servizio`, `solo_vedere_e_programma_chiuso`, `rifiuto_codice_nuovo_e_annulla`, `chiave_tolta_chiude_col_servizio` | cliente, servizio; PC |

`scripts/accettazione.py` controlla a ogni invio che le prove elencate qui esistano ancora.
