#!/usr/bin/env bash
# Prova da capo a capo del telefono: centralino vero (relay QUIC, porta media,
# pagina web con CSP) + tecnico in rete + Chromium con fotocamera e microfono
# finti. Esce con errore se video o audio non passano.
set -euo pipefail
cargo build --locked -p ters-industry-server --example prova-telefono-centralino
LOG=$(mktemp)
# Firefox non usa 127.0.0.1 per ICE: la porta media va su un'interfaccia vera.
if [ "${BROWSER:-chromium}" = firefox ] && [ -z "${MEDIA_IP:-}" ]; then
  export MEDIA_IP=$(hostname -I | awk '{print $1}')
fi
./target/debug/examples/prova-telefono-centralino 30 > "$LOG" 2>&1 &
TEC=$!
for _ in $(seq 50); do grep -q INDIRIZZO "$LOG" && break; sleep 0.2; done
URL=$(grep INDIRIZZO "$LOG" | cut -d' ' -f2)
node scripts/prova-telefono.mjs "$URL" 6 || { cat "$LOG"; exit 1; }
wait "$TEC"
cat "$LOG" | grep -v INDIRIZZO
RIS=$(grep RISULTATO "$LOG")
IMG=$(echo "$RIS" | sed -E 's/.*immagini=([0-9]+).*/\1/')
AUD=$(echo "$RIS" | sed -E 's/.*pacchetti_audio=([0-9]+).*/\1/')
if [ "$IMG" -lt 50 ] || [ "$AUD" -lt 100 ]; then
  echo "Troppo poco: immagini=$IMG pacchetti_audio=$AUD"; exit 1
fi
echo "Prova del telefono riuscita: immagini=$IMG pacchetti_audio=$AUD"
