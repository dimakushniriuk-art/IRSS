//! Icona e dati del programma visibili in Windows.

fn main() {
    let icona = "../ui-common/assets/tecnico.ico";
    println!("cargo:rerun-if-changed={icona}");
    println!("cargo:rerun-if-changed=build.rs");
    // Solo con gli strumenti di Microsoft: sono quelli dei pacchetti.
    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() != Ok("msvc") {
        return;
    }
    let mut r = winresource::WindowsResource::new();
    r.set_icon(icona)
        .set("ProductName", "TERS Industry")
        .set("FileDescription", "TERS Industry Technician")
        .set("CompanyName", "TERS Industry");
    if let Err(e) = r.compile() {
        // Senza icona un pacchetto sarebbe sbagliato: meglio fermarsi.
        println!("cargo::error=icona del programma: {e}");
    }
}
