//! Installatore del pilota: copia i programmi TERS Industry in una cartella.
//! Non firma i file: la firma Authenticode resta una scelta successiva.
#![forbid(unsafe_code)]

use std::path::{Path, PathBuf};
use std::process::ExitCode;

const HELP: &str =
    "ters-industry-installer: installatore del pilota TERS Industry (anche senza firma)

Uso:
  ters-industry-installer --origine DIR --destinazione DIR
      copia ters-industry-*.exe (o i programmi senza estensione), gli script e
      modelli-traduzione se presenti. Non chiede privilegi di amministratore
      se la destinazione è scrivibile.";

fn opt(args: &[String], k: &str) -> Option<String> {
    args.iter()
        .position(|a| a == k)
        .and_then(|i| args.get(i + 1))
        .cloned()
}

fn copy_file(src: &Path, dst: &Path) -> Result<(), String> {
    if let Some(p) = dst.parent() {
        std::fs::create_dir_all(p).map_err(|e| e.to_string())?;
    }
    std::fs::copy(src, dst).map_err(|e| format!("{}: {e}", src.display()))?;
    Ok(())
}

fn copy_dir(src: &Path, dst: &Path) -> Result<usize, String> {
    let mut n = 0;
    std::fs::create_dir_all(dst).map_err(|e| e.to_string())?;
    for ent in std::fs::read_dir(src).map_err(|e| e.to_string())? {
        let ent = ent.map_err(|e| e.to_string())?;
        let to = dst.join(ent.file_name());
        if ent.path().is_dir() {
            n += copy_dir(&ent.path(), &to)?;
        } else {
            copy_file(&ent.path(), &to)?;
            n += 1;
        }
    }
    Ok(n)
}

fn run(args: &[String]) -> Result<(), String> {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("{HELP}");
        return Ok(());
    }
    let src = PathBuf::from(opt(args, "--origine").ok_or_else(|| HELP.to_string())?);
    let dst = PathBuf::from(opt(args, "--destinazione").ok_or_else(|| HELP.to_string())?);
    if !src.is_dir() {
        return Err(format!("{} non è una cartella", src.display()));
    }
    std::fs::create_dir_all(&dst).map_err(|e| e.to_string())?;
    let mut copied = 0usize;
    for ent in std::fs::read_dir(&src).map_err(|e| e.to_string())? {
        let ent = ent.map_err(|e| e.to_string())?;
        let name = ent.file_name();
        let name_s = name.to_string_lossy();
        let path = ent.path();
        if path.is_dir() && name_s == "modelli-traduzione" {
            copied += copy_dir(&path, &dst.join("modelli-traduzione"))?;
            continue;
        }
        let keep = name_s.starts_with("ters-industry-")
            || name_s.ends_with(".cfg")
            // I `.bat` chiamano gli script accanto a loro.
            || name_s.ends_with(".bat")
            || name_s.ends_with(".ps1")
            || name_s.ends_with(".py")
            || name_s.ends_with(".md")
            || name_s == "aggiornamenti.pub"
            || name_s == "modelli.manifesto"
            || name_s == "PACCHETTO.sig";
        // La configurazione già presente è quella del posto: non si sostituisce.
        if name_s.ends_with(".cfg") && dst.join(&name).exists() {
            println!("{name_s}: già presente, non sostituito");
            continue;
        }
        if path.is_file() && keep {
            copy_file(&path, &dst.join(&name))?;
            copied += 1;
        }
    }
    if copied == 0 {
        return Err("nessun file TERS Industry da copiare".into());
    }
    let stamp = dst.join("installato.txt");
    std::fs::write(
        &stamp,
        format!(
            "TERS Industry pilota\norigine {}\nfile {copied}\n",
            src.display()
        ),
    )
    .map_err(|e| e.to_string())?;
    println!("Installati {copied} file in {}.", dst.display());
    Ok(())
}

fn main() -> ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn copia_i_programmi_del_pilota() {
        let src = tempfile_dir("src");
        let dst = tempfile_dir("dst");
        std::fs::write(src.join("ters-industry-technician.exe"), b"tech").unwrap();
        std::fs::write(src.join("note.txt"), b"no").unwrap();
        std::fs::write(src.join("prova-windows.ps1"), b"ps").unwrap();
        std::fs::write(src.join("prepara-modelli-traduzione.py"), b"py").unwrap();
        std::fs::write(src.join("ters-industry-tecnico.cfg"), b"pacchetto").unwrap();
        std::fs::write(dst.join("ters-industry-tecnico.cfg"), b"del posto").unwrap();
        std::fs::create_dir_all(src.join("modelli-traduzione")).unwrap();
        std::fs::write(
            src.join("modelli-traduzione").join("PACCHETTO.sha256"),
            b"x",
        )
        .unwrap();
        run(&[
            "--origine".into(),
            src.display().to_string(),
            "--destinazione".into(),
            dst.display().to_string(),
        ])
        .unwrap();
        assert!(dst.join("ters-industry-technician.exe").is_file());
        assert!(!dst.join("note.txt").is_file());
        assert!(dst.join("prova-windows.ps1").is_file());
        assert!(dst.join("prepara-modelli-traduzione.py").is_file());
        assert_eq!(
            std::fs::read(dst.join("ters-industry-tecnico.cfg")).unwrap(),
            b"del posto"
        );
        assert!(
            dst.join("modelli-traduzione")
                .join("PACCHETTO.sha256")
                .is_file()
        );
        let _ = std::fs::remove_dir_all(src);
        let _ = std::fs::remove_dir_all(dst);
    }

    fn tempfile_dir(tag: &str) -> PathBuf {
        let p = std::env::temp_dir().join(format!(
            "ters-industry-installer-{tag}-{}",
            std::process::id()
        ));
        let _ = std::fs::remove_dir_all(&p);
        std::fs::create_dir_all(&p).unwrap();
        p
    }
}
