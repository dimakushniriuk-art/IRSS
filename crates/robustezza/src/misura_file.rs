//! Misura della velocità dei file: un file nei due sensi (tecnico → macchina
//! e macchina → tecnico) attraverso il relay vero, il canale cifrato vero, il
//! controllo del flusso vero e i lavoratori dei file veri, con la rete scelta
//! tra la macchina e il relay.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use crate::misura::{DAY, cert, now};
use crate::rete::{self, Link};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use ters_industry_core_crypto::{Signer, SoftKey};
use ters_industry_files::{FileWorker, Notice, WorkerConfig};
use ters_industry_proto::{CertKind, Env, RevocationList, TrustAnchor};
use ters_industry_transport::{
    Event, Flow, OpenRelay, Outgoing, PeerIdentity, RelayClient, RelayServer, Role,
    establish_on_relay, run_session,
};
use tokio::sync::mpsc;

/// Risultato: secondi per ciascun senso (`None` se non arrivato entro il limite).
#[derive(Debug, Clone, Copy)]
pub struct Tempi {
    /// Dal tecnico alla macchina.
    pub verso_macchina: Option<Duration>,
    /// Dalla macchina al tecnico.
    pub verso_tecnico: Option<Duration>,
}

struct Capo {
    worker: FileWorker,
    done: std::sync::mpsc::Receiver<Notice>,
    out: mpsc::Sender<Outgoing>,
}

fn capo(
    dest: PathBuf,
    flow: Flow,
    out: mpsc::Sender<Outgoing>,
    mut ev: mpsc::Receiver<Event>,
) -> Capo {
    let (dtx, drx) = std::sync::mpsc::channel();
    let o2 = out.clone();
    let (worker, _) = FileWorker::spawn(
        WorkerConfig {
            dest,
            allowed: true,
            serve: true,
            log: None,
        },
        Box::new(move |b| flow.wait_file_room() && o2.blocking_send(Outgoing::File(b)).is_ok()),
        Box::new(move |n| {
            if matches!(
                n,
                Notice::Received { .. } | Notice::Sent(_) | Notice::Failed { .. }
            ) {
                let _ = dtx.send(n);
            }
        }),
    );
    let w2 = worker.clone();
    tokio::spawn(async move {
        while let Some(e) = ev.recv().await {
            if let Event::File(b) = e {
                w2.incoming(b);
            }
        }
    });
    Capo {
        worker,
        done: drx,
        out,
    }
}

/// Crea un file di prova di `size` byte: metà dati casuali (non comprimibili),
/// metà testo ripetuto (comprimibile), come un archivio di progetto vero.
/// Con `casuale` tutto il file è casuale (caso peggiore: niente da comprimere).
pub fn file_di_prova(path: &Path, size: u64, casuale: bool) {
    use std::io::Write;
    let mut f = std::io::BufWriter::new(std::fs::File::create(path).unwrap());
    let mut x: u64 = 0x2545_f491_4f6c_dd1d;
    let mut written = 0u64;
    let testo = b"PLC1 AXIS_X OFFSET=12.500 SPEED=1200 ; parametro di prova\n";
    let mut buf = vec![0u8; 1 << 20];
    while written < size {
        let n = buf.len().min((size - written) as usize);
        if casuale || (written >> 20).is_multiple_of(2) {
            for c in buf[..n].chunks_mut(8) {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                let b = x.to_le_bytes();
                c.copy_from_slice(&b[..c.len()]);
            }
        } else {
            for (i, b) in buf[..n].iter_mut().enumerate() {
                *b = testo[i % testo.len()];
            }
        }
        f.write_all(&buf[..n]).unwrap();
        written += n as u64;
    }
    f.flush().unwrap();
}

fn attendi(c: &Capo, limite: Duration) -> Option<Notice> {
    c.done.recv_timeout(limite).ok()
}

/// Invia `file` dal tecnico alla macchina e poi dalla macchina al tecnico.
pub async fn prova(link: Link, file: &Path, limite: Duration) -> Tempi {
    let ca = SoftKey::generate().unwrap();
    let anchor = TrustAnchor::new(Env::Dev, &ca.public_key());
    let crl = RevocationList::issue(Env::Dev, vec![], now() - 60, now() + DAY, &ca).unwrap();
    let mk = SoftKey::generate().unwrap();
    let tk = SoftKey::generate().unwrap();
    let mc = cert(&ca, CertKind::Machine, &mk, "MAC-0001", 1);
    let tc = cert(&ca, CertKind::Technician, &tk, "Mario Rossi", 2);

    let relay = RelayServer::bind("127.0.0.1:0".parse().unwrap()).unwrap();
    let raddr = relay.local_addr().unwrap();
    let rcert = relay.certificate_der();
    tokio::spawn(relay.serve(Arc::new(OpenRelay)));
    let maddr = if link == Link::PERFECT {
        raddr
    } else {
        rete::start(raddr, link, link).await.unwrap().0
    };
    let m_rc = RelayClient::new(maddr, &rcert).unwrap();
    let t_rc = RelayClient::new(raddr, &rcert).unwrap();
    let sid = [9u8; 16];
    let (m_io, t_io) = tokio::join!(m_rc.open(sid, 1, [0; 16]), t_rc.open(sid, 2, [0; 16]));
    let m_id = PeerIdentity {
        anchor: &anchor,
        next_anchor: None,
        crl: &crl,
        my_cert: &mc,
        signer: &mk,
        expect_subject: "Mario Rossi",
        expect_org: None,
    };
    let t_id = PeerIdentity {
        anchor: &anchor,
        next_anchor: None,
        crl: &crl,
        my_cert: &tc,
        signer: &tk,
        expect_subject: "MAC-0001",
        expect_org: None,
    };
    let (m, t) = tokio::join!(
        establish_on_relay(m_io.unwrap(), Role::Machine, sid, &m_id, now()),
        establish_on_relay(t_io.unwrap(), Role::Technician, sid, &t_id, now())
    );
    let (m, t) = (m.unwrap(), t.unwrap());
    let (m_out, m_out_rx) = mpsc::channel(64);
    let (m_ev_tx, m_ev) = mpsc::channel(64);
    let (t_out, t_out_rx) = mpsc::channel(64);
    let (t_ev_tx, t_ev) = mpsc::channel(64);
    let (m_flow, t_flow) = (Flow::new(), Flow::new());
    let m_flow_run = m_flow.clone();
    let t_flow_run = t_flow.clone();
    tokio::spawn(async move {
        let mut rx = m_out_rx;
        run_session(m, None, &mut rx, m_ev_tx, m_flow_run).await
    });
    tokio::spawn(async move {
        let mut rx = t_out_rx;
        run_session(t, None, &mut rx, t_ev_tx, t_flow_run).await
    });

    let dir = tempfile::tempdir().unwrap();
    let macchina = capo(dir.path().join("macchina"), m_flow, m_out, m_ev);
    let tecnico = capo(dir.path().join("tecnico"), t_flow, t_out, t_ev);
    let file = file.to_path_buf();
    let r = tokio::task::spawn_blocking(move || {
        let uno = |da: &Capo, a: &Capo| {
            let t0 = Instant::now();
            da.worker.send_file(file.clone());
            let ok = matches!(attendi(a, limite), Some(Notice::Received { .. }))
                && matches!(attendi(da, limite), Some(Notice::Sent(_)));
            ok.then(|| t0.elapsed())
        };
        let verso_macchina = uno(&tecnico, &macchina);
        let verso_tecnico = uno(&macchina, &tecnico);
        let _ = tecnico.out.blocking_send(Outgoing::End);
        Tempi {
            verso_macchina,
            verso_tecnico,
        }
    })
    .await
    .unwrap();
    drop(dir);
    r
}

/// Stampa una riga di risultato.
pub fn stampa(nome: &str, size: u64, t: &Tempi) {
    let f = |d: Option<Duration>| match d {
        Some(d) => format!(
            "{:6.1} s  {:7.1} MB/s  {:7.0} Mbit/s",
            d.as_secs_f64(),
            size as f64 / 1e6 / d.as_secs_f64(),
            size as f64 * 8.0 / 1e6 / d.as_secs_f64()
        ),
        None => "non arrivato".into(),
    };
    println!("{nome}");
    println!("  tecnico → macchina: {}", f(t.verso_macchina));
    println!("  macchina → tecnico: {}", f(t.verso_tecnico));
}
