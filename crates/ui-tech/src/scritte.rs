//! Prova che le scritte delle finestre abbiano tutte l'italiano.

/// Ogni testo mostrato con `t`, `tm` o scritto in chat ha la sua traduzione.
#[test]
#[allow(clippy::unwrap_used)]
fn ogni_scritta_ha_l_italiano() {
    let sorgenti = [
        include_str!("app.rs"),
        include_str!("viewer.rs"),
        include_str!("viewer/barra.rs"),
        include_str!("viewer/disegno.rs"),
        include_str!("viewer/riepilogo.rs"),
        include_str!("../../ui-client/src/app.rs"),
        include_str!("../../ui-client/src/window.rs"),
        include_str!("../../ui-client/src/finestre.rs"),
        include_str!("../../ui-common/src/chat.rs"),
        include_str!("../../ui-common/src/forma.rs"),
        include_str!("cellulare.rs"),
        include_str!("rapporto.rs"),
        include_str!("cronologia.rs"),
        include_str!("rete.rs"),
        include_str!("stato.rs"),
        include_str!("audio.rs"),
    ];
    let inizi = [
        "(t(",
        "(tr(",
        " tr(",
        "self.c(",
        " t(",
        "tm(&format!(",
        "push_chat(",
        "push_chat(format!(",
        "avvisi.push(",
        "avvisi.push(format!(",
    ];
    let mut visti = 0;
    for sorgente in sorgenti {
        for inizio in inizi {
            for pezzo in sorgente.split(inizio).skip(1) {
                let Some(dopo) = pezzo.trim_start().strip_prefix('"') else {
                    continue;
                };
                let testo = scritta(dopo);
                visti += 1;
                assert!(
                    ters_industry_ui_common::lingua::TESTI
                        .iter()
                        .any(|(en, _)| *en == testo),
                    "manca l'italiano di: {testo}"
                );
            }
        }
    }
    assert!(visti > 150, "lette solo {visti} scritte");
}

/// Il testo fino alle virgolette di chiusura, con i valori ridotti a `{}`.
fn scritta(dopo: &str) -> String {
    let mut testo = String::new();
    let mut valore = false;
    let mut c = dopo.chars();
    while let Some(x) = c.next() {
        match x {
            '\\' => testo.extend(c.next()),
            '"' => break,
            '{' => {
                valore = true;
                testo.push_str("{}");
            }
            '}' => valore = false,
            _ if valore => {}
            x => testo.push(x),
        }
    }
    testo
}
