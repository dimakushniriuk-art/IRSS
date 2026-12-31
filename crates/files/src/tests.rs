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
        key,
    } = o.offer()
    else {
        panic!()
    };
    let FileMsg::Accept { from_chunk, .. } = rx.offer(id, &name, size, &key).unwrap() else {
        panic!()
    };
    o.start(from_chunk).unwrap();
    let mut sent = 0;
    while let Some(m) = o.next_chunk().unwrap() {
        match m {
            FileMsg::Chunk {
                id,
                index,
                lz4,
                data,
            } => {
                if stop_after == Some(sent) {
                    rx.abort();
                    return None;
                }
                sent += 1;
                rx.chunk(id, index, lz4, &data).unwrap();
            }
            FileMsg::End { id, sha256 } => return Some(rx.end(id, &sha256).unwrap()),
            _ => panic!(),
        }
    }
    None
}

/// Dati misti: metà testo ripetuto (comprimibile), metà pseudo-casuali.
fn mixed(len: usize) -> Vec<u8> {
    let mut x: u32 = 12345;
    (0..len)
        .map(|i| {
            if (i / 300_000) % 2 == 0 {
                b"AXIS_X=12.5;\n"[i % 13]
            } else {
                x = x.wrapping_mul(1_103_515_245).wrapping_add(12345);
                (x >> 16) as u8
            }
        })
        .collect()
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
fn compressione_solo_quando_conviene() {
    let src = tempfile::tempdir().unwrap();
    let dst = tempfile::tempdir().unwrap();
    let data = mixed(CHUNK as usize * 4 + 999);
    let p = src.path().join("progetto.plc");
    std::fs::write(&p, &data).unwrap();
    let mut o = OutgoingFile::open(1, &p).unwrap();
    o.start(0).unwrap();
    let mut compressed = 0;
    while let Some(m) = o.next_chunk().unwrap() {
        if let FileMsg::Chunk { lz4: true, .. } = m {
            compressed += 1;
        }
    }
    assert!(compressed >= 1);
    assert!(o.sent_bytes() < data.len() as u64);
    // Arriva identico.
    let mut rx = Receiver::new(dst.path()).unwrap();
    let (path, _) = transfer(&p, &mut rx, None).unwrap();
    assert_eq!(std::fs::read(path).unwrap(), data);
    // Un file già compresso non si prova nemmeno a comprimere.
    let z = src.path().join("archivio.zip");
    std::fs::write(&z, vec![b'a'; CHUNK as usize]).unwrap();
    let mut o = OutgoingFile::open(2, &z).unwrap();
    o.start(0).unwrap();
    assert!(matches!(
        o.next_chunk().unwrap(),
        Some(FileMsg::Chunk { lz4: false, .. })
    ));
}

#[test]
fn ripresa_dopo_interruzione() {
    let src = tempfile::tempdir().unwrap();
    let dst = tempfile::tempdir().unwrap();
    let p = src.path().join("grande.bin");
    std::fs::write(&p, mixed(CHUNK as usize * 5 + 100)).unwrap();
    let mut rx = Receiver::new(dst.path()).unwrap();
    assert!(transfer(&p, &mut rx, Some(3)).is_none());
    // Nuova sessione: lo stesso file riparte dal blocco 3.
    let mut rx = Receiver::new(dst.path()).unwrap();
    let o = OutgoingFile::open(1, &p).unwrap();
    let FileMsg::Offer {
        name, size, key, ..
    } = o.offer()
    else {
        panic!()
    };
    assert_eq!(
        rx.offer(1, &name, size, &key).unwrap(),
        FileMsg::Accept {
            id: 1,
            from_chunk: 3
        }
    );
    rx.abort();
    let (path, rec) = transfer(&p, &mut rx, None).unwrap();
    assert_eq!(std::fs::read(path).unwrap(), std::fs::read(&p).unwrap());
    // L'impronta copre anche i blocchi arrivati nella sessione precedente.
    assert_eq!(rec.sha256, hex(&sha256_file(&p).unwrap()));
}

#[test]
fn file_cambiato_riparte_da_capo() {
    let src = tempfile::tempdir().unwrap();
    let dst = tempfile::tempdir().unwrap();
    let p = write(src.path(), "a.bin", CHUNK as usize * 3);
    let mut rx = Receiver::new(dst.path()).unwrap();
    assert!(transfer(&p, &mut rx, Some(2)).is_none());
    // Il file cambia (ultimo blocco): nuova chiave, si riparte da zero.
    let mut d = std::fs::read(&p).unwrap();
    let n = d.len();
    d[n - 1] ^= 1;
    std::fs::write(&p, &d).unwrap();
    let o = OutgoingFile::open(1, &p).unwrap();
    let FileMsg::Offer {
        name, size, key, ..
    } = o.offer()
    else {
        panic!()
    };
    assert!(matches!(
        rx.offer(1, &name, size, &key).unwrap(),
        FileMsg::Accept { from_chunk: 0, .. }
    ));
    rx.abort();
    let (path, _) = transfer(&p, &mut rx, None).unwrap();
    assert_eq!(std::fs::read(path).unwrap(), d);
}

#[test]
fn contenuto_alterato_rifiutato_e_scartato() {
    let src = tempfile::tempdir().unwrap();
    let dst = tempfile::tempdir().unwrap();
    // Nome di file già compresso: il blocco viaggia così com'è.
    let p = write(src.path(), "a.zip", 1000);
    let mut o = OutgoingFile::open(1, &p).unwrap();
    let FileMsg::Offer {
        name, size, key, ..
    } = o.offer()
    else {
        panic!()
    };
    let mut rx = Receiver::new(dst.path()).unwrap();
    rx.offer(1, &name, size, &key).unwrap();
    o.start(0).unwrap();
    let Some(FileMsg::Chunk {
        mut data,
        lz4: false,
        ..
    }) = o.next_chunk().unwrap()
    else {
        panic!()
    };
    data[10] ^= 1;
    rx.chunk(1, 0, false, &data).unwrap();
    let Some(FileMsg::End { sha256, .. }) = o.next_chunk().unwrap() else {
        panic!()
    };
    let err = rx.end(1, &sha256).unwrap_err();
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
    assert!(rx.chunk(1, 1, false, &vec![0; CHUNK as usize]).is_err());
    assert!(rx.chunk(1, 0, false, &[0; 10]).is_err());
    assert!(rx.chunk(2, 0, false, &vec![0; CHUNK as usize]).is_err());
    // Dati compressi falsi o che si espandono oltre il blocco.
    assert!(rx.chunk(1, 0, true, &[0xff; 64]).is_err());
    let big = lz4_flex::block::compress(&vec![0u8; CHUNK as usize * 2]);
    assert!(rx.chunk(1, 0, true, &big).is_err());
    // Fine prima dell'ultimo blocco.
    assert!(rx.end(1, &[0u8; 32]).is_err());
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
            serve: true,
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
            serve: true,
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
        Notice::Failed { reason, .. } if reason.contains("not granted")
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

#[test]
fn percorso_relativo_sicuro() {
    assert_eq!(safe_rel_path("plc/main.st").unwrap(), "plc/main.st");
    assert_eq!(safe_rel_path("plc\\sub\\a.txt").unwrap(), "plc/sub/a.txt");
    assert!(safe_rel_path("../x").is_err());
    assert!(safe_rel_path("/etc/passwd").is_err());
    assert!(safe_rel_path("C:\\Windows\\a.dll").is_err());
    assert_eq!(safe_rel_path("").unwrap(), "");
}

#[test]
fn cartella_arriva_con_lo_stesso_percorso() {
    let a_dir = tempfile::tempdir().unwrap();
    let b_dir = tempfile::tempdir().unwrap();
    let src = tempfile::tempdir().unwrap();
    let folder = src.path().join("commessa");
    std::fs::create_dir_all(folder.join("sub")).unwrap();
    std::fs::write(folder.join("a.txt"), b"uno").unwrap();
    std::fs::write(folder.join("sub").join("b.txt"), b"due").unwrap();
    let (a, _b, an, bn) = pair(true, true, a_dir.path(), b_dir.path());
    a.send_file(folder);
    wait_for(
        &bn,
        |n| matches!(n, Notice::Received { path, .. } if path.ends_with("a.txt")),
    );
    wait_for(
        &bn,
        |n| matches!(n, Notice::Received { path, .. } if path.ends_with("b.txt")),
    );
    assert_eq!(
        std::fs::read(b_dir.path().join("commessa").join("a.txt")).unwrap(),
        b"uno"
    );
    assert_eq!(
        std::fs::read(b_dir.path().join("commessa").join("sub").join("b.txt")).unwrap(),
        b"due"
    );
    wait_for(&an, |n| matches!(n, Notice::Sent(_)));
    wait_for(&an, |n| matches!(n, Notice::Sent(_)));
}

#[test]
fn elenco_remoto_resta_nella_cartella() {
    let a_dir = tempfile::tempdir().unwrap();
    let b_dir = tempfile::tempdir().unwrap();
    std::fs::write(b_dir.path().join("nota.txt"), b"x").unwrap();
    let (a, _b, an, _bn) = pair(true, true, a_dir.path(), b_dir.path());
    a.list_remote(String::new());
    let Notice::Listed { entries, .. } = wait_for(&an, |n| matches!(n, Notice::Listed { .. }))
    else {
        panic!()
    };
    assert!(entries.iter().any(|e| e.name == "nota.txt" && !e.dir));
    a.list_remote("..".into());
    assert!(matches!(
        wait_for(&an, |n| matches!(n, Notice::ListFailed { .. })),
        Notice::ListFailed { .. }
    ));
}

#[test]
fn prelievo_resta_nella_cartella() {
    let a_dir = tempfile::tempdir().unwrap();
    let b_dir = tempfile::tempdir().unwrap();
    std::fs::write(b_dir.path().join("nota.txt"), b"ciao").unwrap();
    let (a, _b, an, _bn) = pair(true, true, a_dir.path(), b_dir.path());
    a.pull("nota.txt".into());
    let Notice::Received { path, .. } = wait_for(&an, |n| matches!(n, Notice::Received { .. }))
    else {
        panic!()
    };
    assert_eq!(std::fs::read(&path).unwrap(), b"ciao");
    a.pull("../nota.txt".into());
    assert!(matches!(
        wait_for(&an, |n| matches!(n, Notice::Failed { .. })),
        Notice::Failed { .. }
    ));
}

#[test]
fn annulla_svuota_la_coda() {
    let a_dir = tempfile::tempdir().unwrap();
    let b_dir = tempfile::tempdir().unwrap();
    let src = tempfile::tempdir().unwrap();
    let p1 = write(src.path(), "uno.bin", CHUNK as usize * 4);
    let p2 = write(src.path(), "due.bin", 20);
    let (a, _b, an, bn) = pair(true, true, a_dir.path(), b_dir.path());
    a.send_file(p1);
    a.send_file(p2);
    wait_for(&bn, |n| matches!(n, Notice::Incoming { .. }));
    a.cancel_all();
    wait_for(
        &an,
        |n| matches!(n, Notice::Failed { reason, .. } if reason.contains("cancelled")),
    );
    std::thread::sleep(Duration::from_millis(400));
    assert!(!b_dir.path().join("due.bin").exists());
}

#[test]
fn cambio_cartella_di_arrivo() {
    let a_dir = tempfile::tempdir().unwrap();
    let b_dir = tempfile::tempdir().unwrap();
    let nuova = b_dir.path().join("altra");
    let src = tempfile::tempdir().unwrap();
    let p = write(src.path(), "x.bin", 12);
    let (a, b, _an, bn) = pair(true, true, a_dir.path(), b_dir.path());
    b.set_dest(nuova.clone());
    wait_for(&bn, |n| matches!(n, Notice::Dest(_)));
    a.send_file(p);
    let Notice::Received { path, .. } = wait_for(&bn, |n| matches!(n, Notice::Received { .. }))
    else {
        panic!()
    };
    assert!(path.starts_with(&nuova));
}

#[test]
fn registri_e_parziali_non_si_vedono_e_non_si_prelevano() {
    let a_dir = tempfile::tempdir().unwrap();
    let b_dir = tempfile::tempdir().unwrap();
    let logs = b_dir.path().join("registri-sessione");
    std::fs::create_dir_all(&logs).unwrap();
    std::fs::write(logs.join("sessione.terslog"), b"altra ditta").unwrap();
    std::fs::write(b_dir.path().join("registro-file.log"), b"x").unwrap();
    std::fs::write(b_dir.path().join("nota.txt"), b"x").unwrap();
    let (a, b, an, bn) = pair(true, true, a_dir.path(), b_dir.path());
    a.list_remote(String::new());
    let Notice::Listed { entries, .. } = wait_for(&an, |n| matches!(n, Notice::Listed { .. }))
    else {
        panic!()
    };
    let names: Vec<_> = entries.iter().map(|e| e.name.as_str()).collect();
    assert_eq!(names, ["nota.txt"]);
    a.list_remote("Registri-Sessione".into());
    wait_for(&an, |n| matches!(n, Notice::ListFailed { .. }));
    for p in [
        "registri-sessione/sessione.terslog",
        "REGISTRI-SESSIONE",
        "registro-file.log",
        ".ters-industry-parziali",
        "",
    ] {
        b.incoming(FileMsg::Pull { path: p.into() }.to_bytes());
        wait_for(&bn, |n| matches!(n, Notice::Failed { .. }));
    }
    assert!(!a_dir.path().join("sessione.terslog").exists());
}

#[cfg(unix)]
#[test]
fn un_collegamento_non_porta_fuori_dalla_cartella() {
    let fuori = tempfile::tempdir().unwrap();
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(fuori.path().join("segreto.txt"), b"x").unwrap();
    std::fs::create_dir(dir.path().join("registri-sessione")).unwrap();
    std::os::unix::fs::symlink(fuori.path(), dir.path().join("esce")).unwrap();
    std::os::unix::fs::symlink(
        dir.path().join("registri-sessione"),
        dir.path().join("REGIST~1"),
    )
    .unwrap();
    assert!(shared_path(dir.path(), "esce/segreto.txt").is_err());
    assert!(shared_path(dir.path(), "REGIST~1").is_err());
}

#[test]
fn il_tecnico_non_mostra_la_sua_cartella() {
    let dest = tempfile::tempdir().unwrap();
    std::fs::write(dest.path().join("altro-cliente.pdf"), b"x").unwrap();
    let (out_tx, out) = mpsc::channel();
    let (n_tx, notices) = mpsc::channel();
    let (w, _) = FileWorker::spawn(
        WorkerConfig {
            dest: dest.path().to_path_buf(),
            allowed: true,
            serve: false,
            log: None,
        },
        Box::new(move |b| out_tx.send(b).is_ok()),
        Box::new(move |n| {
            let _ = n_tx.send(n);
        }),
    );
    w.incoming(
        FileMsg::List {
            id: 1,
            path: String::new(),
        }
        .to_bytes(),
    );
    let answer = out.recv_timeout(Duration::from_secs(5)).unwrap();
    assert!(matches!(
        FileMsg::from_bytes(&answer),
        Ok(FileMsg::ListFailed { .. })
    ));
    w.incoming(
        FileMsg::Pull {
            path: "altro-cliente.pdf".into(),
        }
        .to_bytes(),
    );
    wait_for(&notices, |n| matches!(n, Notice::Failed { .. }));
    assert!(out.recv_timeout(Duration::from_millis(200)).is_err());
}

/// La rete cade a metà file: dopo la riconnessione il file riprende dal punto
/// raggiunto e arriva intero.
#[test]
fn il_file_riprende_dopo_una_caduta() {
    let a_dir = tempfile::tempdir().unwrap();
    let b_dir = tempfile::tempdir().unwrap();
    let src = tempfile::tempdir().unwrap();
    let p = write(src.path(), "grande.bin", CHUNK as usize * 6 + 9);
    let (a_out_tx, a_out) = mpsc::sync_channel::<Vec<u8>>(1);
    let (b_out_tx, b_out) = mpsc::channel::<Vec<u8>>();
    let (an_tx, an) = mpsc::channel();
    let (bn_tx, bn) = mpsc::channel();
    let cfg = |d: &Path, serve| WorkerConfig {
        dest: d.to_path_buf(),
        allowed: true,
        serve,
        log: None,
    };
    let (a, _) = FileWorker::spawn(
        cfg(a_dir.path(), false),
        Box::new(move |b| a_out_tx.send(b).is_ok()),
        Box::new(move |n| {
            let _ = an_tx.send(n);
        }),
    );
    let (b, _) = FileWorker::spawn(
        cfg(b_dir.path(), true),
        Box::new(move |b| b_out_tx.send(b).is_ok()),
        Box::new(move |n| {
            let _ = bn_tx.send(n);
        }),
    );
    let next = |rx: &mpsc::Receiver<Vec<u8>>| rx.recv_timeout(Duration::from_secs(10)).unwrap();
    a.send_file(p.clone());
    b.incoming(next(&a_out));
    a.incoming(next(&b_out));
    // Tre pezzi arrivano, il resto si perde con la rete.
    for _ in 0..3 {
        b.incoming(next(&a_out));
    }
    let stale = next(&a_out);
    a.lost();
    b.lost();
    while a_out.recv_timeout(Duration::from_millis(300)).is_ok() {}
    a.back();
    b.back();
    let offer = next(&a_out);
    assert!(matches!(
        FileMsg::from_bytes(&offer),
        Ok(FileMsg::Offer { .. })
    ));
    b.incoming(offer);
    // Un pezzo del trasferimento vecchio non rovina quello nuovo.
    b.incoming(stale);
    let accept = next(&b_out);
    assert!(matches!(
        FileMsg::from_bytes(&accept),
        Ok(FileMsg::Accept { from_chunk: 3, .. })
    ));
    a.incoming(accept);
    loop {
        let m = next(&a_out);
        let end = matches!(FileMsg::from_bytes(&m), Ok(FileMsg::End { .. }));
        b.incoming(m);
        if end {
            break;
        }
    }
    let Notice::Received { path, .. } = wait_for(&bn, |n| matches!(n, Notice::Received { .. }))
    else {
        panic!()
    };
    assert_eq!(std::fs::read(path).unwrap(), std::fs::read(&p).unwrap());
    a.incoming(next(&b_out));
    wait_for(&an, |n| matches!(n, Notice::Sent(_)));
}

#[test]
fn impronta_diversa_si_vede_e_si_registra() {
    let dir = tempfile::tempdir().unwrap();
    let log = dir.path().join("registro-file.log");
    let (n_tx, notices) = mpsc::channel();
    let (w, _) = FileWorker::spawn(
        WorkerConfig {
            dest: dir.path().to_path_buf(),
            allowed: true,
            serve: true,
            log: Some(log.clone()),
        },
        Box::new(|_| true),
        Box::new(move |n| {
            let _ = n_tx.send(n);
        }),
    );
    for m in [
        FileMsg::Offer {
            id: 1,
            name: "ricetta.bin".into(),
            size: 4,
            key: vec![1; 32],
        },
        FileMsg::Chunk {
            id: 1,
            index: 0,
            lz4: false,
            data: vec![1, 2, 3, 4],
        },
        FileMsg::End {
            id: 1,
            sha256: vec![0; 32],
        },
    ] {
        w.incoming(m.to_bytes());
    }
    assert!(matches!(
        wait_for(&notices, |n| matches!(n, Notice::Failed { .. })),
        Notice::Failed { name, .. } if name == "ricetta.bin"
    ));
    assert!(
        std::fs::read_to_string(&log)
            .unwrap()
            .contains("ricetta.bin")
    );
}

#[test]
fn invio_legge_un_blocco_alla_volta() {
    let src = tempfile::tempdir().unwrap();
    let p = write(src.path(), "grande.bin", CHUNK as usize * 2 + 17);
    let mut o = OutgoingFile::open(1, &p).unwrap();
    o.start(0).unwrap();
    let FileMsg::Chunk { data, .. } = o.next_chunk().unwrap().unwrap() else {
        panic!()
    };
    assert!(data.len() <= CHUNK as usize);
    assert!(data.len() < (CHUNK as usize * 2 + 17));
}

#[test]
fn un_file_salvato_durante_l_invio_non_passa_per_buono() {
    let src = tempfile::tempdir().unwrap();
    let p = write(src.path(), "progetto.zap", CHUNK as usize + 1);
    let mut o = OutgoingFile::open(1, &p).unwrap();
    o.start(0).unwrap();
    o.next_chunk().unwrap();
    std::fs::write(&p, vec![7u8; CHUNK as usize + 1]).unwrap();
    std::fs::File::options()
        .write(true)
        .open(&p)
        .unwrap()
        .set_modified(std::time::SystemTime::now() + Duration::from_secs(5))
        .unwrap();
    o.next_chunk().unwrap();
    assert!(o.next_chunk().is_err());
}

/// Annullato a metà: l'avviso porta il file da rimandare, la parte arrivata
/// resta e «Riprova» continua da lì, senza una seconda copia.
#[test]
fn riprova_continua_da_dove_era() {
    let a_dir = tempfile::tempdir().unwrap();
    let b_dir = tempfile::tempdir().unwrap();
    let src = tempfile::tempdir().unwrap();
    let p = write(src.path(), "ricetta.bin", CHUNK as usize * 40 + 9);
    let (a, _b, an, bn) = pair(true, true, a_dir.path(), b_dir.path());
    a.send_file(p.clone());
    wait_for(
        &bn,
        |n| matches!(n, Notice::Progress { percent, .. } if *percent > 0),
    );
    a.cancel_current();
    let Notice::Failed {
        source, partial, ..
    } = wait_for(&an, |n| matches!(n, Notice::Failed { .. }))
    else {
        panic!()
    };
    assert_eq!(source.as_ref(), Some(&p));
    assert!(partial);
    let Notice::Failed {
        source: di_b,
        partial,
        ..
    } = wait_for(&bn, |n| matches!(n, Notice::Failed { .. }))
    else {
        panic!()
    };
    assert!(di_b.is_none(), "chi riceve non ha niente da rimandare");
    assert!(partial);
    a.send_file(source.unwrap());
    assert!(matches!(
        wait_for(&bn, |n| matches!(n, Notice::Incoming { .. })),
        Notice::Incoming { resumed: true, .. }
    ));
    let Notice::Received { path, .. } = wait_for(&bn, |n| matches!(n, Notice::Received { .. }))
    else {
        panic!()
    };
    assert_eq!(path.file_name().unwrap(), "ricetta.bin");
    assert_eq!(std::fs::read(path).unwrap(), std::fs::read(&p).unwrap());
}
