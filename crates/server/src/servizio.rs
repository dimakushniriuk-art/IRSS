//! Servizio Windows del server. La finestra resta per le dimostrazioni.

/// Nome del servizio Windows.
pub const NOME: &str = "ters-industry-server";
/// Nome visibile in `services.msc`.
#[cfg(windows)]
pub const NOME_VISIBILE: &str = "TERS Industry Server";

/// Stato del servizio, o messaggio se non è Windows.
pub fn query() -> Result<String, String> {
    #[cfg(windows)]
    {
        windows_run::stato()
    }
    #[cfg(not(windows))]
    {
        Ok(format!("{NOME}: non installato (non Windows)"))
    }
}

/// Installa il servizio ad avvio automatico. Solo Windows.
pub fn installa() -> Result<(), String> {
    #[cfg(windows)]
    {
        windows_run::installa()
    }
    #[cfg(not(windows))]
    {
        Err(
            "TERS Industry: il servizio del server si installa solo su Windows. / TERS Industry: the server service installs only on Windows."
                .into(),
        )
    }
}

/// Ferma e toglie il servizio. I dati restano.
pub fn rimuovi() -> Result<(), String> {
    #[cfg(windows)]
    {
        windows_run::rimuovi()
    }
    #[cfg(not(windows))]
    {
        Err(
            "TERS Industry: il servizio del server si toglie solo su Windows. / TERS Industry: the server service is removed only on Windows."
                .into(),
        )
    }
}

/// Parte sotto il gestore servizi. Solo Windows.
pub fn avvia() -> Result<(), String> {
    #[cfg(windows)]
    {
        windows_run::avvia()
    }
    #[cfg(not(windows))]
    {
        Err(
            "TERS Industry: il servizio del server gira solo su Windows. / TERS Industry: the server service runs only on Windows."
                .into(),
        )
    }
}

#[cfg(windows)]
mod windows_run {
    use super::{NOME, NOME_VISIBILE};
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

    pub fn avvia() -> Result<(), String> {
        service_dispatcher::start(NOME, ffi_service_main).map_err(|e| e.to_string())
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
        let stato = service_control_handler::register(NOME, event_handler)?;
        stato.set_service_status(ServiceStatus {
            service_type: TIPO,
            current_state: ServiceState::Running,
            controls_accepted: ServiceControlAccept::STOP,
            exit_code: ServiceExitCode::Win32(0),
            checkpoint: 0,
            wait_hint: Duration::default(),
            process_id: None,
        })?;
        let live = crate::window::Live::new();
        std::thread::spawn(move || {
            let path = crate::config::Config::default_path();
            match crate::config::Config::load_or_lab(&path) {
                Ok(cfg) => {
                    if let Err(e) = crate::start_with_config(&cfg, &live) {
                        live.failed(e);
                    }
                }
                Err(e) => live.failed(e),
            }
        });
        let _ = rx.recv();
        stato.set_service_status(ServiceStatus {
            service_type: TIPO,
            current_state: ServiceState::Stopped,
            controls_accepted: ServiceControlAccept::empty(),
            exit_code: ServiceExitCode::Win32(0),
            checkpoint: 0,
            wait_hint: Duration::default(),
            process_id: None,
        })?;
        std::process::exit(0);
    }

    pub fn stato() -> Result<String, String> {
        let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
            .map_err(|e| e.to_string())?;
        match manager.open_service(NOME, ServiceAccess::QUERY_STATUS) {
            Ok(svc) => {
                let s = svc.query_status().map_err(|e| e.to_string())?;
                Ok(format!("{:?}", s.current_state))
            }
            Err(_) => Ok("non installato".into()),
        }
    }

    pub fn installa() -> Result<(), String> {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let manager = ServiceManager::local_computer(
            None::<&str>,
            ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE,
        )
        .map_err(|e| e.to_string())?;
        let info = ServiceInfo {
            name: OsString::from(NOME),
            display_name: OsString::from(NOME_VISIBILE),
            service_type: TIPO,
            start_type: ServiceStartType::AutoStart,
            error_control: ServiceErrorControl::Normal,
            executable_path: exe,
            launch_arguments: vec![OsString::from("servizio")],
            dependencies: vec![],
            account_name: None,
            account_password: None,
        };
        let _svc = manager
            .create_service(&info, ServiceAccess::QUERY_STATUS)
            .map_err(|e| e.to_string())?;
        Ok(())
    }

    pub fn rimuovi() -> Result<(), String> {
        let manager = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
            .map_err(|e| e.to_string())?;
        let svc = manager
            .open_service(
                NOME,
                ServiceAccess::QUERY_STATUS | ServiceAccess::STOP | ServiceAccess::DELETE,
            )
            .map_err(|_| "non installato".to_string())?;
        let _ = svc.stop();
        svc.delete().map_err(|e| e.to_string())?;
        Ok(())
    }
}
