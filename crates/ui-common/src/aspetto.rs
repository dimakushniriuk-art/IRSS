//! Scelte di aspetto di questo PC: tema, effetti 3D, bordi della finestra.
//! Si salvano in un piccolo file nella cartella dell'utente. Niente che
//! riguardi clienti, chiavi o sessioni.

use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

static EFFETTI: AtomicBool = AtomicBool::new(true);
static BORDI: AtomicBool = AtomicBool::new(false);
static FILE: Mutex<Option<PathBuf>> = Mutex::new(None);

/// Effetti 3D e animazioni accesi.
pub fn effetti() -> bool {
    EFFETTI.load(Ordering::Relaxed)
}

/// Accende o spegne gli effetti e lo ricorda.
pub fn metti_effetti(on: bool) {
    EFFETTI.store(on, Ordering::Relaxed);
    salva();
}

/// Bordi di Windows al posto della barra disegnata dal programma.
pub fn bordi() -> bool {
    BORDI.load(Ordering::Relaxed)
}

/// Sceglie i bordi e lo ricorda.
pub fn metti_bordi(on: bool) {
    BORDI.store(on, Ordering::Relaxed);
    salva();
}

/// Cambia il tema e lo ricorda.
pub fn metti_scuro(ctx: &egui::Context, scuro: bool) {
    crate::theme::set_dark(ctx, scuro);
    salva();
}

/// Legge le scelte di `programma` («tecnico» o «cliente») e le applica. Senza
/// file il tecnico parte scuro e il cliente chiaro.
pub fn carica(ctx: &egui::Context, programma: &str) {
    let home = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .map_or_else(std::env::temp_dir, PathBuf::from);
    let file = home.join(format!("TERS-Industry-aspetto-{programma}"));
    let testo = std::fs::read_to_string(&file).unwrap_or_default();
    let (scuro, effetti, bordi) = leggi(&testo, programma == "tecnico");
    EFFETTI.store(effetti, Ordering::Relaxed);
    BORDI.store(bordi, Ordering::Relaxed);
    if let Ok(mut f) = FILE.lock() {
        *f = Some(file);
    }
    crate::theme::set_dark(ctx, scuro);
}

fn leggi(testo: &str, scuro: bool) -> (bool, bool, bool) {
    let val = |nome: &str, base: bool| {
        testo
            .lines()
            .filter_map(|l| l.split_once('='))
            .find(|(k, _)| k.trim() == nome)
            .map_or(base, |(_, v)| v.trim() == "si")
    };
    (
        val("scuro", scuro),
        val("effetti", true),
        val("bordi", false),
    )
}

fn salva() {
    let Some(file) = FILE.lock().ok().and_then(|f| f.clone()) else {
        return;
    };
    let si = |b: bool| if b { "si" } else { "no" };
    let _ = std::fs::write(
        file,
        format!(
            "scuro={}\neffetti={}\nbordi={}\n",
            si(crate::theme::is_dark()),
            si(effetti()),
            si(bordi())
        ),
    );
}

#[cfg(test)]
mod tests {
    #[test]
    fn file_mancante_o_rovinato_lascia_le_scelte_di_partenza() {
        assert_eq!(super::leggi("", true), (true, true, false));
        assert_eq!(super::leggi("???", false), (false, true, false));
        assert_eq!(
            super::leggi("scuro=no\neffetti=no\nbordi=si", true),
            (false, false, true)
        );
    }
}
