//! Binario del servizio TERS Industry. Senza argomenti parte come servizio.
//! Comandi: `query`, `install`, `remove`. Niente rete.
#![forbid(unsafe_code)]

use std::process::ExitCode;
use ters_industry_servizio::NOME_SERVIZIO;
#[cfg(windows)]
use ters_industry_servizio::NOME_VISIBILE;

const HELP: &str = "ters-industry-servizio: Windows service (session 0, no network)

Commands:
  (none)
      run as a Windows service (Service Control Manager)
  query
      print whether the service is installed
  install
      install as LocalSystem, automatic, no network. Requires administrator.
      Refuses if the executable is not in Program Files, or if the file or
      folder is writable by normal users.
  remove
      stop and delete the service. Requires administrator.
  consenti [--solo-vista] --nome NAME
      show the high-integrity Allow window: allow all, view only, deny. With
      --solo-vista the technician asked only to view. Started by the service.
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
        None => avvia_servizio(),
        Some("query") => query(),
        Some("install") => installa(),
        Some("remove") => rimuovi(),
        Some("consenti") => consenti(&args[1..]),
        Some(altro) => {
            eprintln!("comando sconosciuto: {altro}");
            eprintln!("{HELP}");
            ExitCode::from(2)
        }
    }
}

#[cfg(not(windows))]
fn avvia_servizio() -> ExitCode {
    eprintln!("ters-industry-servizio gira solo su Windows");
    ExitCode::from(1)
}

#[cfg(not(windows))]
fn query() -> ExitCode {
    println!("{NOME_SERVIZIO}: non installato (non Windows)");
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

fn consenti(args: &[String]) -> ExitCode {
    let mut nome = None;
    let solo_vista = args
        .iter()
        .any(|a| a == ters_industry_sessione_nt::SOLO_VISTA);
    let mut i = 0;
    while i < args.len() {
        if args[i] == "--nome" {
            nome = args.get(i + 1).cloned();
            i += 2;
        } else {
            i += 1;
        }
    }
    let Some(nome) = nome.filter(|n| !n.is_empty()) else {
        eprintln!("manca --nome");
        return ExitCode::from(2);
    };
    #[cfg(windows)]
    {
        match ters_industry_sessione_nt::mostra_consenti(&nome, solo_vista) {
            Ok(e) => {
                println!(
                    "{} iniettato={} tocco={}",
                    e.risposta.testo(),
                    u8::from(e.iniettato),
                    u8::from(e.tocco)
                );
                ExitCode::from(e.risposta.codice())
            }
            Err(err) => {
                eprintln!("{err}");
                ExitCode::from(1)
            }
        }
    }
    #[cfg(not(windows))]
    {
        let _ = (nome, solo_vista);
        eprintln!("consenti solo su Windows");
        ExitCode::from(1)
    }
}

#[cfg(windows)]
fn avvia_servizio() -> ExitCode {
    windows_run::avvia()
}

#[cfg(windows)]
fn query() -> ExitCode {
    match windows_run::stato() {
        Ok(s) => {
            println!("{NOME_SERVIZIO}: {s}");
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
            println!("installato {NOME_VISIBILE} ({NOME_SERVIZIO})");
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
            println!("rimosso {NOME_SERVIZIO}");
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
        match service_dispatcher::start(NOME_SERVIZIO, ffi_service_main) {
            Ok(()) => ExitCode::SUCCESS,
            Err(e) => {
                eprintln!("{e}");
                ExitCode::from(1)
            }
        }
    }

    fn servizio_main(_args: Vec<OsString>) {
        let _ = esegui();
    }

    fn esegui() -> Result<(), Error> {
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let event_handler = move |control| -> ServiceControlHandlerResult {
            match control {
                ServiceControl::Stop => {
                    // Lo stop non aspetta tubi né la finestra Consenti.
                    ters_industry_servizio::chiedi_stop(
                        ters_industry_servizio::MotivoStop::Cliente,
                    );
                    let pid = ters_industry_servizio::consenti_pid();
                    if pid != 0 {
                        let _ = ters_industry_sessione_nt::ferma_processo(pid);
                    }
                    let _ = tx.send(());
                    ServiceControlHandlerResult::NoError
                }
                ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
                _ => ServiceControlHandlerResult::NotImplemented,
            }
        };
        let stato = service_control_handler::register(NOME_SERVIZIO, event_handler)?;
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
        let tubi = std::thread::spawn(move || ters_industry_servizio::tubi::ciclo(stop_t));
        ters_industry_servizio::set_fase(ters_industry_servizio::Fase::Inerte);
        let exe = std::env::current_exe().ok();
        let usb = exe
            .as_deref()
            .and_then(ters_industry_sessione_nt::usb_da_cfg);
        let mut usb_vista = ters_industry_sessione_nt::usb_macchina_presente(usb.as_deref());
        let mut rete_vista = false;
        let mut aiuti = Aiuti::default();
        loop {
            if rx.try_recv().is_ok() {
                break;
            }
            let usb_ora = ters_industry_sessione_nt::usb_macchina_presente(usb.as_deref());
            if usb_vista && !usb_ora {
                ters_industry_servizio::chiedi_stop(
                    ters_industry_servizio::MotivoStop::ChiaveTolta,
                );
                ters_industry_servizio::annulla(&ters_industry_sessione_nt::base_programdata());
            }
            usb_vista = usb_ora;
            if usb_ora
                && ters_industry_servizio::avvio_chiesto()
                && !ters_industry_servizio::stop_chiesto()
            {
                // Con un'assistenza già in corso la richiesta non cambia nulla.
                if ters_industry_servizio::fase() == ters_industry_servizio::Fase::Inerte {
                    // La rete di prima si sta ancora chiudendo: la richiesta resta
                    // valida e si riprova al giro dopo.
                    if avvia_rete().is_ok() {
                        ters_industry_servizio::set_fase(
                            ters_industry_servizio::Fase::VerificaTecnico,
                        );
                        ters_industry_servizio::avvio_preso();
                    }
                } else {
                    ters_industry_servizio::avvio_preso();
                }
            }
            if usb_ora
                && !ters_industry_servizio::stop_chiesto()
                && ters_industry_servizio::fase() == ters_industry_servizio::Fase::Inerte
                && biglietto_presente()
                && avvia_rete().is_ok()
            {
                ters_industry_servizio::set_fase(ters_industry_servizio::Fase::VerificaTecnico);
            }
            if ters_industry_servizio::rete_schermo_accesa(ters_industry_servizio::fase())
                && !ters_industry_servizio::stop_chiesto()
            {
                let _ = aiuti.allinea();
            }
            if ters_industry_servizio::stop_chiesto() {
                let _ = ters_industry_servizio::applica_stop_vivo(
                    ters_industry_servizio::MotivoStop::Cliente,
                );
                let _ = ferma_rete();
                ters_industry_servizio::riarmo();
                rete_vista = false;
            }
            match stato_rete() {
                Some(true) => rete_vista = true,
                // Già tornato a riposo: non c'è niente da fermare, e una nuova
                // richiesta arrivata intanto non si perde.
                Some(false)
                    if rete_vista
                        && ters_industry_servizio::fase()
                            == ters_industry_servizio::Fase::Inerte =>
                {
                    rete_vista = false;
                }
                Some(false) if rete_vista => {
                    let _ = ters_industry_servizio::applica_stop_vivo(
                        ters_industry_servizio::MotivoStop::Cliente,
                    );
                    ters_industry_servizio::riarmo();
                    rete_vista = false;
                }
                _ => {}
            }
            std::thread::sleep(Duration::from_millis(200));
        }
        stop.store(true, std::sync::atomic::Ordering::SeqCst);
        let _ = ferma_rete();
        let _ =
            ters_industry_servizio::applica_stop_vivo(ters_industry_servizio::MotivoStop::Cliente);
        let _ = tubi.join();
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

    /// Aiuti avviati. Finché si tiene il processo, Windows non dà il suo numero
    /// a un altro: lo stop non può chiudere un programma che non c'entra.
    #[derive(Default)]
    struct Aiuti {
        alto: Option<ters_industry_sessione_nt::Processo>,
        winlogon: Option<ters_industry_sessione_nt::Processo>,
        ultimo: Option<std::time::Instant>,
    }

    impl Aiuti {
        /// Un aiuto finito si dimentica. Se è finito da solo, il prossimo
        /// parte dopo 2 secondi: un aiuto guasto non riparte a raffica.
        fn pulisci(&mut self) {
            if self.alto.as_ref().is_some_and(|p| p.finito()) {
                if ters_industry_servizio::aiuto_pid() != 0 {
                    self.ultimo = Some(std::time::Instant::now());
                }
                ters_industry_servizio::set_aiuto_pid(0);
                self.alto = None;
            }
            if self.winlogon.as_ref().is_some_and(|p| p.finito()) {
                if ters_industry_servizio::winlogon_pid() != 0 {
                    self.ultimo = Some(std::time::Instant::now());
                }
                ters_industry_servizio::set_winlogon_pid(0);
                self.winlogon = None;
            }
        }

        fn pronto(&self) -> bool {
            self.ultimo
                .is_none_or(|t| t.elapsed() >= Duration::from_secs(2))
        }

        fn allinea(&mut self) -> Result<(), String> {
            self.pulisci();
            match ters_industry_sessione_nt::quale_aiuto(ters_industry_sessione_nt::desktop_input())
            {
                Some(ters_industry_sessione_nt::DesktopInput::Winlogon) => {
                    let alto = ters_industry_servizio::aiuto_pid();
                    if alto != 0 {
                        ters_industry_servizio::ferma_aiuto_pid(alto);
                        ters_industry_servizio::set_aiuto_pid(0);
                    }
                    if ters_industry_servizio::winlogon_pid() == 0 && self.pronto() {
                        self.winlogon = Some(avvia_winlogon()?);
                    }
                }
                Some(ters_industry_sessione_nt::DesktopInput::Default) => {
                    let wl = ters_industry_servizio::winlogon_pid();
                    if wl != 0 {
                        ters_industry_servizio::ferma_aiuto_pid(wl);
                        ters_industry_servizio::set_winlogon_pid(0);
                    }
                    if ters_industry_servizio::aiuto_pid() == 0 && self.pronto() {
                        self.alto = Some(avvia_aiuto()?);
                    }
                }
                _ => {
                    let alto = ters_industry_servizio::aiuto_pid();
                    let wl = ters_industry_servizio::winlogon_pid();
                    if alto != 0 {
                        ters_industry_servizio::ferma_aiuto_pid(alto);
                        ters_industry_servizio::set_aiuto_pid(0);
                    }
                    if wl != 0 {
                        ters_industry_servizio::ferma_aiuto_pid(wl);
                        ters_industry_servizio::set_winlogon_pid(0);
                    }
                }
            }
            Ok(())
        }
    }

    /// Il cliente ha concesso solo di vedere: l'aiuto stesso rifiuta i comandi.
    fn solo_vista() -> bool {
        ters_industry_servizio::fase() != ters_industry_servizio::Fase::ConsensoCompleto
    }

    fn avvia_aiuto() -> Result<ters_industry_sessione_nt::Processo, String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let dir = exe
            .parent()
            .ok_or_else(|| "cartella servizio".to_string())?;
        let aiuto = dir.join("ters-industry-aiuto.exe");
        if !aiuto.is_file() {
            return Err("aiuto assente".into());
        }
        let (pid, processo) = ters_industry_sessione_nt::lancia_aiuto_alto(&aiuto, solo_vista())
            .map_err(|e| e.to_string())?;
        if !ters_industry_sessione_nt::integrita_alta(pid).unwrap_or(false) {
            let _ = ters_industry_sessione_nt::ferma_processo(pid);
            return Err("aiuto non alto".into());
        }
        ters_industry_servizio::set_aiuto_pid(pid);
        Ok(processo)
    }

    fn avvia_winlogon() -> Result<ters_industry_sessione_nt::Processo, String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let dir = exe
            .parent()
            .ok_or_else(|| "cartella servizio".to_string())?;
        let aiuto = dir.join("ters-industry-aiuto-winlogon.exe");
        if !aiuto.is_file() {
            return Err("aiuto winlogon assente".into());
        }
        let (pid, processo) =
            ters_industry_sessione_nt::lancia_aiuto_winlogon(&aiuto, solo_vista())
                .map_err(|e| e.to_string())?;
        ters_industry_servizio::set_winlogon_pid(pid);
        Ok(processo)
    }

    fn biglietto_presente() -> bool {
        ters_industry_servizio::da_riprendere(&ters_industry_sessione_nt::base_programdata())
    }

    fn avvia_rete() -> Result<(), String> {
        let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
            .map_err(|e| e.to_string())?;
        let svc = manager
            .open_service(
                ters_industry_sessione_nt::NOME_SERVIZIO_RETE,
                ServiceAccess::START | ServiceAccess::QUERY_STATUS,
            )
            .map_err(|e| e.to_string())?;
        let s = svc.query_status().map_err(|e| e.to_string())?;
        // Ancora accesa da prima vuol dire che si sta per chiudere.
        if s.current_state != ServiceState::Stopped {
            return Err("la rete non è ancora ferma".into());
        }
        svc.start::<&str>(&[]).map_err(|e| e.to_string())?;
        Ok(())
    }

    fn ferma_rete() -> Result<(), String> {
        let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
            .map_err(|e| e.to_string())?;
        let svc = manager
            .open_service(
                ters_industry_sessione_nt::NOME_SERVIZIO_RETE,
                ServiceAccess::STOP | ServiceAccess::QUERY_STATUS,
            )
            .map_err(|e| e.to_string())?;
        let _ = svc.stop();
        Ok(())
    }

    /// `Some(true)` in esecuzione, `Some(false)` fermo, `None` non installato.
    fn stato_rete() -> Option<bool> {
        let manager =
            ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT).ok()?;
        let svc = manager
            .open_service(
                ters_industry_sessione_nt::NOME_SERVIZIO_RETE,
                ServiceAccess::QUERY_STATUS,
            )
            .ok()?;
        let s = svc.query_status().ok()?;
        Some(s.current_state == ServiceState::Running)
    }

    pub fn stato() -> Result<String, String> {
        let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
            .map_err(|e| e.to_string())?;
        match manager.open_service(NOME_SERVIZIO, ServiceAccess::QUERY_STATUS) {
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
        let dir = exe
            .parent()
            .ok_or_else(|| "cartella servizio".to_string())?;
        for nome in [
            "ters-industry-rete.exe",
            "ters-industry-aiuto.exe",
            "ters-industry-aiuto-winlogon.exe",
        ] {
            if !dir.join(nome).is_file() {
                return Err(format!("manca {nome}"));
            }
        }
        let manager = ServiceManager::local_computer(
            None::<&str>,
            ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE,
        )
        .map_err(|e| e.to_string())?;
        let info = ServiceInfo {
            name: OsString::from(NOME_SERVIZIO),
            display_name: OsString::from(NOME_VISIBILE),
            service_type: TIPO,
            start_type: ServiceStartType::AutoStart,
            error_control: ServiceErrorControl::Normal,
            executable_path: exe,
            launch_arguments: vec![],
            dependencies: vec![],
            account_name: None,
            account_password: None,
        };
        let svc = manager
            .create_service(&info, ServiceAccess::QUERY_STATUS | ServiceAccess::DELETE)
            .map_err(|e| e.to_string())?;
        // I biglietti di ripresa stanno solo in una cartella chiusa alla rete.
        if let Err(e) = ters_industry_sessione_nt::prepara_dati_servizio() {
            let _ = svc.delete();
            return Err(e.to_string());
        }
        let _ = ters_industry_sessione_nt::prepara_sas_installazione();
        Ok(())
    }

    pub fn rimuovi() -> Result<(), String> {
        let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
            .map_err(|e| e.to_string())?;
        let svc = manager
            .open_service(
                NOME_SERVIZIO,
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
                return Err("il servizio non si è fermato entro 30 secondi".into());
            }
            std::thread::sleep(std::time::Duration::from_millis(250));
        }
        svc.delete().map_err(|e| e.to_string())?;
        ters_industry_sessione_nt::ripristina_sas();
        ters_industry_sessione_nt::togli_dati_servizio().map_err(|e| e.to_string())?;
        Ok(())
    }
}
