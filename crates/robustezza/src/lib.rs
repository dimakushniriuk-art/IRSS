//! TERS Industry - prove di robustezza (passo 13). Le prove sono in `tests/`, il
//! simulatore di rete scarsa in [`rete`], la misura in `examples/rete-scarsa.rs`:
//! dati casuali e dati validi alterati vengono passati a ogni funzione che
//! legge qualcosa arrivato dalla rete, da un file o dall'utente. Nessuna deve
//! andare in panico, bloccarsi o accettare un oggetto firmato alterato.
#![forbid(unsafe_code)]

pub mod misura;
pub mod misura_file;
pub mod rete;
