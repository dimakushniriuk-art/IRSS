> Nota 0C: documento storico. Dove compare **IRSS** è il nome in uso al momento dei fatti. Il prodotto si chiama TERS Industry.

# Informativa privacy (bozza)

IRSS serve all'assistenza remota su macchine. Questa bozza va riletta prima del pilota.

## Chi
Titolare: Dima Kushniriuk. IRSS è un progetto personale.

## Quali dati
- Nome della macchina, del cliente e del tecnico, dai certificati.
- Orari di richiesta, «Accetta», inizio e fine sessione.
- Registro di sessione: chat (testo e immagini), file (nome, dimensione, SHA-256), permessi, chi aveva il comando. Il registro è firmato e cifrato; il centralino lo conserva senza leggerlo.
- Il centralino non vede schermo, chat né file in chiaro: il canale è cifrato da capo a capo.

## Perché
Aprire la sessione solo dopo «Accetta», chiudere se la chiave manca o è revocata, e lasciare una traccia per i controlli.

## Dove
Centralino previsto in UE. I registri cifrati stanno sul centralino; le copie in chiaro restano sui PC di chi ha la chiave dei registri.

## Quanto
Registri di sessione: da definire con il pilota (proposta: 12 mesi). Registro eventi del centralino: finché serve al controllo.

## Diritti
Accesso, rettifica, cancellazione, nei limiti di ciò che serve a sicurezza e obblighi. Scrivere al titolare.

## Cellulare
Il telefono invia video e voce solo dopo il QR mostrato sulla macchina. L'indirizzo con il segreto non va nella chat né nel registro.
