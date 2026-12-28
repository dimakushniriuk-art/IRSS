//! Consenti completo: un clic o un tocco, chiavetta inserita, clic iniettato rifiutato.

/// Cosa il servizio ha visto al momento del clic.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Consenti {
    /// Chiavetta della macchina inserita in quel momento.
    pub usb: bool,
    /// Finestra a integrità alta, avviata dal servizio.
    pub integrita_alta: bool,
    /// Clic o tasto marcato `INJECTED` da Windows.
    pub iniettato: bool,
    /// Tocco dito/penna (alcuni PC lo marcano iniettato: collaudo C1E.3).
    pub tocco: bool,
    /// Nome dal certificato già verificato da `ters-industry-rete`.
    pub nome_certificato: String,
}

/// Accetta il sì solo se USB, finestra alta e clic non iniettato (salvo tocco).
pub fn accetta_consenti(c: &Consenti) -> bool {
    if !c.usb || !c.integrita_alta || c.nome_certificato.is_empty() {
        return false;
    }
    if c.iniettato && !c.tocco {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ok() -> Consenti {
        Consenti {
            usb: true,
            integrita_alta: true,
            iniettato: false,
            tocco: false,
            nome_certificato: "Anna Rossi".into(),
        }
    }

    #[test]
    fn un_clic_valido() {
        assert!(accetta_consenti(&ok()));
    }

    #[test]
    fn senza_usb_si_nega() {
        let mut c = ok();
        c.usb = false;
        assert!(!accetta_consenti(&c));
    }

    #[test]
    fn clic_iniettato_si_nega() {
        let mut c = ok();
        c.iniettato = true;
        assert!(!accetta_consenti(&c));
    }

    #[test]
    fn tocco_anche_se_marcato_iniettato() {
        let mut c = ok();
        c.iniettato = true;
        c.tocco = true;
        assert!(accetta_consenti(&c));
    }

    #[test]
    fn finestra_media_si_nega() {
        let mut c = ok();
        c.integrita_alta = false;
        assert!(!accetta_consenti(&c));
    }

    #[test]
    fn senza_nome_del_certificato_si_nega() {
        let mut c = ok();
        c.nome_certificato.clear();
        assert!(!accetta_consenti(&c));
    }
}
