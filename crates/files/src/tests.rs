use super::*;
use std::sync::mpsc;
use std::time::Duration;

fn write(dir: &Path, name: &str, len: usize) -> PathBuf {
    let p = dir.join(name);
    let data: Vec<u8> = (0..len).map(|i| (i * 31 % 251) as u8).collect();
    std::fs::write(&p, data).unwrap();
    p
}

/// Trasferisce tutto in memoria, fermandosi dopo `stop_after` blocchi.
fn transfer(
    src: &Path,
    rx: &mut Receiver,
    stop_after: Option<u64>,
) -> Option<(PathBuf, FileRecord)> {
    let mut o = OutgoingFile::open(7, src).unwrap();
    let FileMsg::Offer {
        id,
        name,
        size,
        sha256,
    } = o.offer()
    else {
        panic!()
    };
    let FileMsg::Accept { from_chunk, .. } = rx.offer(id, &name, size, &sha256).unwrap() else {
        panic!()
    };
    o.start(from_chunk).unwrap();
    let mut sent = 0;
    while let Some(FileMsg::Chunk { id, index, data }) = o.next_chunk().unwrap() {
        if stop_after == Some(sent) {
            rx.abort();
            return None;
        }
        sent += 1;
        if let Some(done) = rx.chunk(id, index, &data).unwrap() {
            return Some(done);
        }
    }
    None
}

#[test]
fn file_arriva_identico_e_registrato() {
    let src = tempfile::tempdir().unwrap();
    let dst = tempfile::tempdir().unwrap();
    for len in [0usize, 1, CHUNK as usize, CHUNK as usize * 2 + 17] {
        let p = write(src.path(), &format!("f{len}.bin"), len);
        let mut rx = Receiver::new(dst.path()).unwrap();
        let (path, rec) = transfer(&p, &mut rx, None).unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), std::fs::read(&p).unwrap());
        assert_eq!(rec.size, len as u64);
        assert_eq!(rec.sha256, hex(&sha256_file(&p).unwrap()));
        assert_eq!(rec.direction, Direction::In);
    }
}

#[test]
fn ripresa_dopo_interruzione() {
    let src = tempfile::tempdir().unwrap();
    let dst = tempfile::tempdir().unwrap();
    let p = write(src.path(), "grande.bin", CHUNK as usize * 5 + 100);
    let mut rx = Receiver::new(dst.path()).unwrap();
    assert!(transfer(&p, &mut rx, Some(3)).is_none());
    // Nuova sessione: lo stesso file riparte dal blocco 3.
    let mut rx = Receiver::new(dst.path()).unwrap();
    let o = OutgoingFile::open(1, &p).unwrap();
    let FileMsg::Offer {
        name, size, sha256, ..
    } = o.offer()
    else {
        panic!()
    };
    assert_eq!(
        rx.offer(1, &name, size, &sha256).unwrap(),
        FileMsg::Accept {
            id: 1,
            from_chunk: 3
        }
    );
    rx.abort();
    let (path, _) = transfer(&p, &mut rx, None).unwrap();
    assert_eq!(std::fs::read(path).unwrap(), std::fs::read(&p).unwrap());
}

#[test]
fn contenuto_alterato_rifiutato_e_scartato() {
    let src = tempfile::tempdir().unwrap();
    let dst = tempfile::tempdir().unwrap();
    let p = write(src.path(), "a.bin", 1000);
    let mut o = OutgoingFile::open(1, &p).unwrap();
    let FileMsg::Offer {
        name, size, sha256, ..
    } = o.offer()
    else {
        panic!()
    };
    let mut rx = Receiver::new(dst.path()).unwrap();
    rx.offer(1, &name, size, &sha256).unwrap();
    o.start(0).unwrap();
    let Some(FileMsg::Chunk { mut data, .. }) = o.next_chunk().unwrap() else {
        panic!()
    };
    data[10] ^= 1;
    let err = rx.chunk(1, 0, &data).unwrap_err();
    assert!(matches!(err, FileError::HashMismatch));
    // Nessun file visibile, nessun parziale.
    let visible: Vec<_> = std::fs::read_dir(dst.path())
        .unwrap()
        .filter_map(|e| e.ok())
        .filter(|e| e.file_name() != PARTIAL_DIR)
        .collect();
    assert!(visible.is_empty());
    assert_eq!(
        std::fs::read_dir(dst.path().join(PARTIAL_DIR))
            .unwrap()
            .count(),
        0
    );
}

#[test]
fn blocchi_fuori_ordine_o_lunghezza_sbagliata() {
    let dst = tempfile::tempdir().unwrap();
    let mut rx = Receiver::new(dst.path()).unwrap();
    rx.offer(1, "x.bin", CHUNK * 2, &[0u8; 32]).unwrap();
    assert!(rx.chunk(1, 1, &vec![0; CHUNK as usize]).is_err());
    assert!(rx.chunk(1, 0, &[0; 10]).is_err());
    assert!(rx.chunk(2, 0, &vec![0; CHUNK as usize]).is_err());
    // Un solo file alla volta.
    assert!(rx.offer(2, "y.bin", 1, &[0u8; 32]).is_err());
}

#[test]
fn nomi_resi_sicuri() {
    assert_eq!(
        safe_name("..\\..\\Windows\\system32\\a.dll").unwrap(),
        "a.dll"
    );
    assert_eq!(safe_name("/etc/passwd").unwrap(), "passwd");
    assert_eq!(safe_name("CON.txt").unwrap(), "_CON.txt");
    assert_eq!(safe_name("com1").unwrap(), "_com1");
    assert_eq!(safe_name("report. ").unwrap(), "report");
    assert!(safe_name("..").is_err());
    assert!(safe_name("a:b").is_err());
    assert!(safe_name("a\u{0}b").is_err());
    assert!(safe_name("").is_err());
    assert!(safe_name(&"a".repeat(MAX_NAME + 1)).is_err());
    assert!(is_executable("setup.EXE"));
    assert!(!is_executable("manuale.pdf"));
}

#[test]
fn non_si_sovrascrive_un_file_esistente() {
    let src = tempfile::tempdir().unwrap();
    let dst = tempfile::tempdir().unwrap();
    let p = write(src.path(), "doc.txt", 50);
    std::fs::write(dst.path().join("doc.txt"), b"vecchio").unwrap();
    let mut rx = Receiver::new(dst.path()).unwrap();
    let (path, rec) = transfer(&p, &mut rx, None).unwrap();
    assert_eq!(rec.name, "doc (1).txt");
    assert_eq!(
        std::fs::read(dst.path().join("doc.txt")).unwrap(),
        b"vecchio"
    );
    assert!(path.ends_with("doc (1).txt"));
}

/// Due lavoratori collegati tra loro, come nei due capi di una sessione.
fn pair(
    a_allowed: bool,
    b_allowed: bool,
    a_dir: &Path,
    b_dir: &Path,
) -> (
    FileWorker,
    FileWorker,
    mpsc::Receiver<Notice>,
    mpsc::Receiver<Notice>,
) {
    let (a_to_b_tx, a_to_b_rx) = mpsc::channel::<Vec<u8>>();
    let (b_to_a_tx, b_to_a_rx) = mpsc::channel::<Vec<u8>>();
    let (an_tx, an) = mpsc::channel();
    let (bn_tx, bn) = mpsc::channel();
    let (a, _) = FileWorker::spawn(
        WorkerConfig {
            dest: a_dir.to_path_buf(),
            allowed: a_allowed,
            log: Some(a_dir.join("registro-file.log")),
        },
        Box::new(move |b| a_to_b_tx.send(b).is_ok()),
        Box::new(move |n| {
            let _ = an_tx.send(n);
        }),
    );
    let (b, _) = FileWorker::spawn(
        WorkerConfig {
            dest: b_dir.to_path_buf(),
            allowed: b_allowed,
            log: Some(b_dir.join("registro-file.log")),
        },
        Box::new(move |m| b_to_a_tx.send(m).is_ok()),
        Box::new(move |n| {
            let _ = bn_tx.send(n);
        }),
    );
    let a2 = a.clone();
    let b2 = b.clone();
    std::thread::spawn(move || {
        while let Ok(m) = a_to_b_rx.recv() {
            b2.incoming(m);
        }
    });
    std::thread::spawn(move || {
        while let Ok(m) = b_to_a_rx.recv() {
            a2.incoming(m);
        }
    });
    (a, b, an, bn)
}

fn wait_for(rx: &mpsc::Receiver<Notice>, f: impl Fn(&Notice) -> bool) -> Notice {
    loop {
        let n = rx.recv_timeout(Duration::from_secs(10)).unwrap();
        if f(&n) {
            return n;
        }
    }
}

#[test]
fn lavoratori_trasferiscono_e_registrano() {
    let a_dir = tempfile::tempdir().unwrap();
    let b_dir = tempfile::tempdir().unwrap();
    let src = tempfile::tempdir().unwrap();
    let p = write(src.path(), "manuale.pdf", CHUNK as usize * 3 + 5);
    // Il mittente ha una cartella che non esiste ancora: il registro va scritto comunque.
    let a_dest = a_dir.path().join("nuova");
    let (a, _b, an, bn) = pair(true, true, &a_dest, b_dir.path());
    a.send_file(p.clone());
    let Notice::Received { path, record } = wait_for(&bn, |n| matches!(n, Notice::Received { .. }))
    else {
        panic!()
    };
    assert_eq!(std::fs::read(&path).unwrap(), std::fs::read(&p).unwrap());
    assert!(matches!(
        wait_for(&an, |n| matches!(n, Notice::Sent(_))),
        Notice::Sent(r) if r.sha256 == record.sha256
    ));
    let log_b = std::fs::read_to_string(b_dir.path().join("registro-file.log")).unwrap();
    assert!(log_b.contains("ricevuto\tmanuale.pdf"));
    assert!(log_b.contains(&record.sha256));
    let log_a = std::fs::read_to_string(a_dest.join("registro-file.log")).unwrap();
    assert!(!log_a.contains("fallito"));
    assert!(log_a.contains("inviato\tmanuale.pdf"));
}

#[test]
fn senza_permesso_file_rifiutati() {
    let a_dir = tempfile::tempdir().unwrap();
    let b_dir = tempfile::tempdir().unwrap();
    let src = tempfile::tempdir().unwrap();
    let p = write(src.path(), "x.bin", 10);
    // Il destinatario non ha concesso i file.
    let (a, _b, an, _bn) = pair(true, false, a_dir.path(), b_dir.path());
    a.send_file(p.clone());
    assert!(matches!(
        wait_for(&an, |n| matches!(n, Notice::Failed { .. })),
        Notice::Failed { reason, .. } if reason.contains("non è stato concesso")
    ));
    // Il mittente non ha il permesso: non parte nulla.
    let (a, _b, an, _bn) = pair(false, true, a_dir.path(), b_dir.path());
    a.send_file(p);
    assert!(matches!(
        wait_for(&an, |n| matches!(n, Notice::Failed { .. })),
        Notice::Failed { .. }
    ));
    assert!(!b_dir.path().join("x.bin").exists());
}
