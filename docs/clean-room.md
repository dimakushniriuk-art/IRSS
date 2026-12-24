# Registro clean room

Chi scrive codice IRSS non legge codice con licenza copyleft (GPL, AGPL, LGPL). Si consultano solo documentazione, specifiche, RFC e API pubbliche. Ogni consultazione rilevante si registra qui.

| Data | Persona | Fonte consultata | Licenza | Uso fatto |
|---|---|---|---|---|
| 2026-12-21 | Claude | Documentazione e firme pubbliche delle API di `xcap` 0.10, `enigo` 0.6, `egui`/`eframe` 0.38, `lz4_flex` 0.14 | Apache-2.0 / MIT | Uso delle API come dipendenze; nessun codice copiato |
| 2026-12-21 | Claude | Documentazione pubblica delle API di `image` 0.25 (decodifica, miniature) ed `egui::Window` | MIT / Apache-2.0 | Uso delle API come dipendenze; nessun codice copiato |
| 2026-12-21 | Claude | API pubbliche di `candle-core`/`candle-nn`/`candle-transformers` 0.11 (modello Marian) e l'esempio `marian-mt` del repository candle | MIT / Apache-2.0 | Ciclo di decodifica «greedy» scritto da zero sulla base dell'esempio (licenza permissiva); nessun codice GPL letto |
| 2026-12-21 | Claude | Documentazione dei formati SentencePiece (modello unigram) e dei modelli OPUS-MT su Hugging Face | Apache-2.0 / CC-BY-4.0 | Formato del vocabolario e algoritmo di Viterbi scritti da zero |
| 2026-12-21 | Claude | Documentazione delle API di `p256` (ECDH), `hkdf` 0.13, `aes-gcm` 0.11 (RustCrypto) | MIT / Apache-2.0 | Uso delle API come dipendenze; nessun codice copiato |
| 2026-12-21 | Claude | Documentazione pubblica di `proptest` 1.x e del metodo STRIDE | MIT / Apache-2.0; metodo pubblico | Prove e analisi scritte da zero |
| 2026-12-21 | Claude | Documentazione, README, PROVENANCE.md e NOTICE dei crate `vp8-encoder`/`vp8-decoder` 0.1.3; formule BT.601 per RGB↔YUV (pubbliche) | MIT/Apache-2.0 + BSD-3-Clause | Uso delle API come dipendenze; conversione colori scritta da zero |
| 2026-12-21 | Claude | Documentazione pubblica delle API di `qrcodegen` 1.8 (Project Nayuki) e dello standard QR (modi, livelli di correzione) | MIT | Uso delle API come dipendenza; immagine e margine scritti da zero |
| 2026-12-21 | Claude | `cargo cyclonedx --help` (strumento `cargo-cyclonedx` 0.5.10) e documentazione di `quinn::Incoming` (retry, refuse) | Apache-2.0 / MIT | Solo uso degli strumenti e delle API; nessun codice copiato |
| 2026-12-22 | Claude | Codice e documentazione di `str0m` 0.26, `str0m-proto` 0.8, `str0m-rust-crypto` 0.7, `dimpl` 0.9 | MIT OR Apache-2.0 | Fornitore di crittografia adattato da `str0m-rust-crypto` (vedi attribuzioni.md); resto solo uso delle API |
| 2026-12-22 | Claude | README e API pubbliche di `opus-rs` 0.1.42 (conteggio dei blocchi `unsafe`) | BSD-3-Clause | Solo valutazione, non usato |
| 2026-12-22 | Cursor | API pubbliche di `opus-rs` 0.1.42 (`OpusEncoder`, `OpusDecoder`, `encode_i16`, `decode`) e conteggio `unsafe` nel sorgente | BSD-3-Clause | Prove automatiche del codec; il telefono resta su G.711 perché il crate ha ancora `unsafe` |
| 2026-12-22 | Cursor | API pubbliche di `opus-rs` 0.1.42 usate dal collegamento; `libfuzzer-sys` solo nel crate `fuzz/` | BSD-3-Clause; MIT/Apache-2.0 | Opus nel telefono; fuzzing CI. Nessun codice copiato |
| 2026-12-22 | Claude | Norma ITU-T G.711 (legge µ), MDN per WebRTC/getUserMedia/SubtleCrypto, articolo webrtc.ventures su WebTransport | Pubblici | Codifica G.711 e pagina web scritte da zero |
| 2026-12-22 | Claude | Documentazione delle API di `hyper` 1.x, `hyper-util`, `http-body-util`, `rustls::pki_types::pem`; RFC 8489 (STUN), RFC 8445 (ICE lite) | MIT / Apache-2.0; RFC pubbliche | Uso delle API come dipendenze; lettura di USERNAME STUN scritta da zero |
| 2026-12-22 | Claude | Elenco dei modelli Helsinki-NLP su Hugging Face (API pubblica) e schede di opus-mt-en-zh, en-ar, en-zlw, tc-big-en-pt | CC-BY-4.0 / Apache-2.0 | Solo nomi dei modelli e simboli di lingua; nessun codice |
| 2026-12-22 | Claude | Sorgente di `epaint` 0.38.1 (uso di `harfrust` per la forma del testo) | MIT OR Apache-2.0 | Solo per capire come mostra arabo e hindi; nessun codice copiato |
| 2026-12-22 | Claude | Documentazione e API pubbliche di `krilla` 0.8.2, `skrifa` 0.42, `jiff` 1.1, `windows-registry` 0.101 | MIT OR Apache-2.0 (jiff: Unlicense OR MIT) | Rapporto PDF: solo uso delle API; impaginazione e a capo scritti da zero |
| 2026-12-22 | Claude | Nessuna fonte esterna per il trasferimento veloce dei file: solo API già note di `lz4_flex` 0.14 e `sha2`; misure fatte con il simulatore di rete di IRSS | MIT / Apache-2.0 | Protocollo e misure scritti da zero; nessun codice di altri programmi di trasferimento letto |
| 2026-12-22 | Claude | Documentazione ed esempi di `cpal` 0.18.2 (`feedback.rs`) | Apache-2.0 | Uso delle API come dipendenza; ricampionamento e code scritti da zero |
| 2026-12-22 | Claude | Documentazione di Cloudflare Quick Tunnels (developers.cloudflare.com) | documentazione pubblica | Solo uso del programma `cloudflared` come strumento esterno di prova, non incluso in IRSS |
| 2026-12-22 | Cursor | Documentazione e API pubbliche di `xcap` 0.10 (`video_recorder`, Windows.Graphics.Capture), `rqrr` 0.11 (`PreparedImage::prepare`, `detect_grids`, `decode`), `rfd` 0.18 (`FileDialog`), `aes-gcm` 0.11 | Apache-2.0 / MIT; rqrr anche ISC | Uso delle API come dipendenze; nessun codice copiato. Datagrammi schermo, lettura QR da immagine e screenshot scritti da zero |
| 2026-12-22 | Cursor | API pubbliche di `rfd` 0.18 (`pick_files`, `pick_folder`) già usata nel blocco 1 | MIT | Dialoghi file e cartella della chat scritti da zero; nessun codice di altri gestori file letto |
| 2026-12-22 | Cursor | API pubbliche di `rcgen` 0.14 (`CertificateParams`, `KeyPair`), `tokio-rustls` 0.26, RFC 9110 (HTTP CONNECT) | MIT / Apache-2.0; RFC pubblica | Certificato stabile, TLS su TCP e proxy CONNECT scritti da zero; nessun codice di altri relay letto |
| 2026-12-22 | Cursor | Documentazione e API pubbliche di `rusqlite` 0.44 e SQLite (`VACUUM INTO`, WAL) | MIT; SQLite di pubblico dominio | Archivio del centralino scritto da zero; nessun codice di altri database letto |
| 2026-12-22 | Cursor | Documentazione e API pubbliche di `fs4` 0.12 (`available_space`), `hyper` 1.x già in uso, `rcgen` 0.14 (solo prove) | MIT OR Apache-2.0 | Vista disco della console e prove HTTPS scritte da zero; nessun codice di altre console letto |
| 2026-12-24 | Cursor | Documentazione pubblica di `winsafe` 0.0.29 (`BlockInput`, `EnumWindows`, `SetWindowDisplayAffinity`) e di Windows (`WDA_EXCLUDEFROMCAPTURE`) | MIT; API di Windows | Blocco dell’input locale e esclusione della finestra di privacy dalla cattura; nessun codice copiato |
