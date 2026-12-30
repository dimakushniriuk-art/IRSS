//! Binario `ters-industry-rete`. Account `NT SERVICE\ters-industry-rete`.
#![forbid(unsafe_code)]

use std::process::ExitCode;
use ters_industry_sessione_nt::{ACCOUNT_RETE, NOME_SERVIZIO_RETE};

const HELP: &str = "ters-industry-rete: network process (NT SERVICE\\ters-industry-rete)

Commands:
  (none)
      run as a Windows service
  query
      print whether the service is installed
  install
      install with virtual account NT SERVICE\\ters-industry-rete. Administrator.
      Refuses if the executable is not in Program Files, or if the file or
      folder is writable by normal users.
  remove
      stop and delete the service.
  collega --config FILE
      connect to the broker, verify the technician, open the encrypted channel.
      Screen and commands stay off. Lab only.
";

fn main() -> ExitCode {
    // Un servizio non passa a un altro eseguibile: Windows vedrebbe chiudersi il
    // processo avviato e un file di testo deciderebbe che cosa gira con i suoi permessi.
    ters_industry_proto::marca_in_esecuzione();
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{HELP}");
        return ExitCode::SUCCESS;
    }
    match args.first().map(String::as_str) {
        None => avvia(),
        Some("query") => query(),
        Some("install") => installa(),
        Some("remove") => rimuovi(),
        Some("collega") => collega(&args[1..]),
        Some(altro) => {
            eprintln!("comando sconosciuto: {altro}");
            ExitCode::from(2)
        }
    }
}

#[cfg(not(windows))]
fn avvia() -> ExitCode {
    eprintln!("ters-industry-rete gira solo su Windows");
    ExitCode::from(1)
}

#[cfg(not(windows))]
fn query() -> ExitCode {
    println!("{NOME_SERVIZIO_RETE} ({ACCOUNT_RETE}): non installato (non Windows)");
    ExitCode::SUCCESS
}

#[cfg(not(windows))]
fn installa() -> ExitCode {
    eprintln!("install solo su Windows");
    ExitCode::from(1)
}

#[cfg(not(windows))]
fn rimuovi() -> ExitCode {
    eprintln!("remove solo su Windows");
    ExitCode::from(1)
}

fn collega(args: &[String]) -> ExitCode {
    let mut config = None;
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--config" {
            config = args.get(i + 1).cloned();
            i += 2;
        } else {
            i += 1;
        }
    }
    let Some(config) = config else {
        eprintln!("manca --config FILE");
        return ExitCode::from(2);
    };
    let cfg = match ters_industry_rete::ConfigRete::load(std::path::Path::new(&config)) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    let stop = std::sync::atomic::AtomicBool::new(false);
    let rt = match tokio::runtime::Runtime::new() {
        Ok(r) => r,
        Err(e) => {
            eprintln!("{e}");
            return ExitCode::from(1);
        }
    };
    // Prova da terminale: niente finestra e niente schermo, il codice si legge qui.
    let (ponte, richieste) = ters_industry_rete::Ponte::nuovo();
    let coll = ters_industry_rete::Collegamenti {
        ponte,
        richieste,
        schermo: ters_industry_rete::Schermo::default(),
        consenti: &|nome, solo_vista| {
            println!("tecnico verificato: {nome}, solo vista: {solo_vista}");
            ters_industry_sessione_nt::Risposta::SoloVista
        },
    };
    match rt.block_on(ters_industry_rete::attendi_e_collega(&cfg, &stop, coll)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(1)
        }
    }
}

#[cfg(windows)]
fn avvia() -> ExitCode {
    windows_run::avvia()
}

#[cfg(windows)]
fn query() -> ExitCode {
    match windows_run::stato() {
        Ok(s) => {
            println!("{NOME_SERVIZIO_RETE}: {s}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(1)
        }
    }
}

#[cfg(windows)]
fn installa() -> ExitCode {
    match windows_run::installa() {
        Ok(()) => {
            println!("installato {NOME_SERVIZIO_RETE} come {ACCOUNT_RETE}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(1)
        }
    }
}

#[cfg(windows)]
fn rimuovi() -> ExitCode {
    match windows_run::rimuovi() {
        Ok(()) => {
            println!("rimosso {NOME_SERVIZIO_RETE}");
            ExitCode::SUCCESS
        }
        Err(e) => {
            eprintln!("{e}");
            ExitCode::from(1)
        }
    }
}

#[cfg(windows)]
mod windows_run {
    use super::*;
    use std::ffi::OsString;
    use std::time::Duration;
    use windows_service::service::{
        ServiceAccess, ServiceControl, ServiceControlAccept, ServiceErrorControl, ServiceExitCode,
        ServiceInfo, ServiceStartType, ServiceState, ServiceStatus, ServiceType,
    };
    use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
    use windows_service::service_dispatcher;
    use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};
    use windows_service::{Error, define_windows_service};

    const TIPO: ServiceType = ServiceType::OWN_PROCESS;

    define_windows_service!(ffi_service_main, servizio_main);

    pub fn avvia() -> ExitCode {
        match service_dispatcher::start(NOME_SERVIZIO_RETE, ffi_service_main) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::from(1)
            }
        }
    }

    /// Ultimo motivo per cui la rete si è chiusa, per l'IT. Niente codici né chiavi.
    fn annota(motivo: &str) {
        let dir =
            ters_industry_sessione_nt::dati_rete(&ters_industry_sessione_nt::base_programdata());
        let _ = std::fs::write(dir.join("ultimo-errore.txt"), format!("{motivo}\r\n"));
    }

    fn servizio_main(_args: Vec<OsString>) {
        let _ = esegui();
    }

    fn esegui() -> Result<(), Error> {
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let event_handler = move |control| -> ServiceControlHandlerResult {
            match control {
                ServiceControl::Stop => {
                    let _ = tx.send(());
                    ServiceControlHandlerResult::NoError
                }
                ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
                _ => ServiceControlHandlerResult::NotImplemented,
            }
        };
        let stato = service_control_handler::register(NOME_SERVIZIO_RETE, event_handler)?;
        stato.set_service_status(ServiceStatus {
            service_type: TIPO,
            current_state: ServiceState::Running,
            controls_accepted: ServiceControlAccept::STOP,
            exit_code: ServiceExitCode::Win32(0),
            checkpoint: 0,
            wait_hint: Duration::default(),
            process_id: None,
        })?;
        let stop = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let stop_t = std::sync::Arc::clone(&stop);
        let lavoro = std::thread::spawn(move || {
            let cfg_path = std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|d| d.join("ters-industry-rete.cfg")));
            let Some(cfg_path) = cfg_path.filter(|p| p.is_file()) else {
                while !stop_t.load(std::sync::atomic::Ordering::SeqCst) {
                    std::thread::sleep(std::time::Duration::from_millis(200));
                }
                return;
            };
            let (ponte, richieste) = ters_industry_rete::Ponte::nuovo();
            let schermo = ters_industry_rete::Schermo::default();
            let fili = ters_industry_rete::avvia_fili(ponte.clone(), schermo.clone());
            // Una configurazione sbagliata o la chiavetta assente si dicono nella
            // finestra del cliente, non si tacciono.
            let cfg = match ters_industry_rete::ConfigRete::load(&cfg_path) {
                Ok(c) => c,
                Err(e) => {
                    schermo.finisci();
                    annota(&e);
                    ponte.fine(&e);
                    fili.finisci();
                    return;
                }
            };
            if let Ok(rt) = tokio::runtime::Runtime::new() {
                let esito = rt.block_on(ters_industry_rete::attendi_e_collega(
                    &cfg,
                    &stop_t,
                    ters_industry_rete::Collegamenti {
                        ponte,
                        richieste,
                        schermo,
                        consenti: &|nome, solo_vista| {
                            ters_industry_sessione_nt::chiedi_consenti(nome, solo_vista)
                                .unwrap_or(ters_industry_sessione_nt::Risposta::No)
                        },
                    },
                ));
                if let Err(e) = esito {
                    annota(&e);
                }
            }
            fili.finisci();
        });
        loop {
            if rx.try_recv().is_ok() {
                break;
            }
            if lavoro.is_finished() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(200));
        }
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
        // Windows sa che si sta chiudendo e per quanto può durare.
        stato.set_service_status(ServiceStatus {
            service_type: TIPO,
            current_state: ServiceState::StopPending,
            controls_accepted: ServiceControlAccept::empty(),
            exit_code: ServiceExitCode::Win32(0),
            checkpoint: 1,
            wait_hint: Duration::from_secs(20),
            process_id: None,
        })?;
        let _ = lavoro.join();
        stato.set_service_status(ServiceStatus {
            service_type: TIPO,
            current_state: ServiceState::Stopped,
            controls_accepted: ServiceControlAccept::empty(),
            exit_code: ServiceExitCode::Win32(0),
            checkpoint: 0,
            wait_hint: Duration::default(),
            process_id: None,
        })?;
        Ok(())
    }

    pub fn stato() -> Result<String, String> {
        let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
            .map_err(|e| e.to_string())?;
        match manager.open_service(NOME_SERVIZIO_RETE, ServiceAccess::QUERY_STATUS) {
            Ok(svc) => {
                let s = svc.query_status().map_err(|e| e.to_string())?;
                Ok(format!("{:?}", s.current_state))
            }
            Err(_) => Ok("non installato".into()),
        }
    }

    pub fn installa() -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        ters_industry_sessione_nt::installazione_ammessa(&exe).map_err(|e| e.to_string())?;
        let manager = ServiceManager::local_computer(
            None::<&str>,
            ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE,
        )
        .map_err(|e| e.to_string())?;
        let info = ServiceInfo {
            name: OsString::from(NOME_SERVIZIO_RETE),
            display_name: OsString::from("TERS Industry Rete"),
            service_type: TIPO,
            start_type: ServiceStartType::OnDemand,
            error_control: ServiceErrorControl::Normal,
            executable_path: exe,
            launch_arguments: vec![],
            dependencies: vec![],
            account_name: Some(OsString::from(ACCOUNT_RETE)),
            account_password: None,
        };
        let svc = manager
            .create_service(&info, ServiceAccess::QUERY_STATUS | ServiceAccess::DELETE)
            .map_err(|e| e.to_string())?;
        // L'account esiste solo ora. Senza cartella protetta il servizio non resta.
        if let Err(e) = ters_industry_sessione_nt::prepara_dati_rete() {
            let _ = svc.delete();
            return Err(e.to_string());
        }
        Ok(())
    }

    pub fn rimuovi() -> Result<(), String> {
        let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
            .map_err(|e| e.to_string())?;
        let svc = manager
            .open_service(
                NOME_SERVIZIO_RETE,
                ServiceAccess::QUERY_STATUS | ServiceAccess::STOP | ServiceAccess::DELETE,
            )
            .map_err(|_| "non installato".to_string())?;
        let _ = svc.stop();
        let scadenza = std::time::Instant::now() + std::time::Duration::from_secs(30);
        loop {
            let stato = svc.query_status().map_err(|e| e.to_string())?;
            if stato.current_state == ServiceState::Stopped {
                break;
            }
            if std::time::Instant::now() >= scadenza {
                return Err("la rete non si è fermata entro 30 secondi".into());
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        svc.delete().map_err(|e| e.to_string())?;
        ters_industry_sessione_nt::togli_dati_rete().map_err(|e| e.to_string())
    }
}
