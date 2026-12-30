//! Tubo locale tra la finestra dell'IT e il server che gira come servizio.
//! Lo aprono solo SYSTEM e gli amministratori del PC. Nessuna porta di rete.

use std::io::{Error, Read, Result as Io, Write};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use ters_industry_server::Broker;
use ters_industry_server::it::{Domanda, Risposta, Sportello, chiedi, servi};
use ters_industry_sessione_nt::{
    TUBO_SERVER_IT, Tubo, connetti_tubo_senza_delega, crea_tubo, crea_tubo_primo,
};

/// Proprietario amministratori, nessuna eredità, nessun altro.
const SDDL: &str = "O:BAD:P(A;;GA;;;SY)(A;;GA;;;BA)";
/// La finestra chiede ogni mezzo secondo: un capo muto si lascia andare.
const MUTO: Duration = Duration::from_secs(60);
const RISPOSTA: Duration = Duration::from_secs(5);

struct Filo {
    tubo: Tubo,
    attesa: Duration,
}

impl Read for Filo {
    fn read(&mut self, buf: &mut [u8]) -> Io<usize> {
        self.tubo
            .leggi_entro(buf, self.attesa)
            .map_err(|e| Error::other(e.to_string()))
    }
}

impl Write for Filo {
    fn write(&mut self, buf: &[u8]) -> Io<usize> {
        self.tubo
            .scrivi(buf)
            .map(|()| buf.len())
            .map_err(|e| Error::other(e.to_string()))
    }
    fn flush(&mut self) -> Io<()> {
        Ok(())
    }
}

/// Apre lo sportello. Il primo tubo deve essere nostro: se il nome è già preso
/// da un altro programma ci si rifiuta, invece di dividerlo.
pub fn apri_sportello(broker: Arc<Mutex<Broker>>) -> Result<(), String> {
    // Il servizio di prima può essere ancora in uscita: il nome si libera tra poco.
    let mut giri = 0;
    let mut libero = loop {
        match crea_tubo_primo(SDDL, TUBO_SERVER_IT) {
            Ok(t) => break t,
            Err(e) if giri >= 50 => return Err(e.to_string()),
            Err(_) => {
                giri += 1;
                std::thread::sleep(Duration::from_millis(100));
            }
        }
    };
    std::thread::Builder::new()
        .name("sportello-it".into())
        .spawn(move || {
            loop {
                if libero.accetta().is_err() {
                    libero.disconnetti();
                    std::thread::sleep(Duration::from_millis(200));
                    continue;
                }
                // La nuova istanza nasce prima di cedere questa: il nome resta sempre nostro.
                let nuovo = loop {
                    match crea_tubo(SDDL, TUBO_SERVER_IT) {
                        Ok(t) => break t,
                        Err(_) => std::thread::sleep(Duration::from_millis(200)),
                    }
                };
                let tubo = std::mem::replace(&mut libero, nuovo);
                let mut sportello = Sportello::new(broker.clone());
                let _ = std::thread::Builder::new()
                    .name("sportello-it-capo".into())
                    .spawn(move || {
                        let mut filo = Filo { tubo, attesa: MUTO };
                        servi(&mut filo, &mut sportello, crate::window::ora);
                        filo.tubo.disconnetti();
                    });
            }
        })
        .map(|_| ())
        .map_err(|e| e.to_string())
}

/// Capo della finestra. Si ricollega da solo se il servizio è ripartito.
#[derive(Default)]
pub struct Collegamento {
    filo: Option<Filo>,
}

impl Collegamento {
    /// Una domanda al servizio.
    pub fn chiedi(&mut self, domanda: &Domanda) -> Result<Risposta, String> {
        // La sfida vale solo sul collegamento che l'ha chiesta.
        let ripeti = matches!(
            domanda,
            Domanda::Stato | Domanda::Elenco(_) | Domanda::Registro | Domanda::Sfida
        );
        for giro in 0..2 {
            let mut filo = match self.filo.take() {
                Some(f) => f,
                None => Filo {
                    tubo: connetti_tubo_senza_delega(TUBO_SERVER_IT).map_err(|_| {
                        "TERS Industry: il server gira come servizio ma non risponde. Apri questa finestra come amministratore. / TERS Industry: the server runs as a service but does not answer. Open this window as administrator."
                            .to_owned()
                    })?,
                    attesa: RISPOSTA,
                },
            };
            match chiedi(&mut filo, domanda) {
                Ok(r) => {
                    self.filo = Some(filo);
                    return Ok(r);
                }
                Err(e) if giro == 1 || !ripeti => return Err(format!("TERS Industry: {e}")),
                Err(_) => {}
            }
        }
        Err("TERS Industry: il servizio non risponde. / TERS Industry: the service does not answer.".into())
    }
}
