//! IRSS - prove di robustezza (passo 13). Il codice è tutto in `tests/`:
//! dati casuali e dati validi alterati vengono passati a ogni funzione che
//! legge qualcosa arrivato dalla rete, da un file o dall'utente. Nessuna deve
//! andare in panico, bloccarsi o accettare un oggetto firmato alterato.
#![forbid(unsafe_code)]
