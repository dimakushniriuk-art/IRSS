//! Configurazioni TLS: relay (certificato fissato) e canale interno (chiavi temporanee).

use crate::TransportError;
use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, PrivateKeyDer, PrivatePkcs8KeyDer, ServerName, UnixTime};
use rustls::{DigitallySignedStruct, SignatureScheme};
use std::sync::Arc;

/// Fase 0: provider `ring` (licenze Apache-2.0/ISC, compila su Windows senza
/// strumenti esterni). Non offre lo scambio di chiavi post-quantistico: da
/// rivalutare prima di chiudere il passo 8 (vedi docs/decisioni.md).
#[allow(deprecated)]
pub(crate) fn provider() -> Arc<CryptoProvider> {
    Arc::new(rustls::crypto::ring::default_provider())
}

fn tls_err(e: impl std::fmt::Display) -> TransportError {
    TransportError::Tls(e.to_string())
}

/// Certificato autofirmato temporaneo, rigenerato a ogni avvio o sessione.
pub(crate) fn ephemeral_cert(
    name: &str,
) -> Result<(CertificateDer<'static>, PrivateKeyDer<'static>), TransportError> {
    ephemeral_cert_names(&[name.to_owned()])
}

/// Come [`ephemeral_cert`], con più nomi nel certificato (relay + dominio).
pub(crate) fn ephemeral_cert_names(
    names: &[String],
) -> Result<(CertificateDer<'static>, PrivateKeyDer<'static>), TransportError> {
    let params = rcgen::CertificateParams::new(names.to_vec()).map_err(tls_err)?;
    let key_pair = rcgen::KeyPair::generate().map_err(tls_err)?;
    let cert = params.self_signed(&key_pair).map_err(tls_err)?;
    let key = PrivatePkcs8KeyDer::from(key_pair.serialize_der());
    Ok((cert.der().clone(), key.into()))
}

/// Certificato e chiave del relay, da file o appena creati.
pub struct RelayIdentity {
    /// Certificato DER da fissare nei client.
    pub cert_der: Vec<u8>,
    /// Chiave PKCS#8 DER.
    pub key_der: Vec<u8>,
}

impl RelayIdentity {
    /// Carica certificato e chiave se entrambi esistono; altrimenti li crea e
    /// li scrive. I nomi (relay e, se c'è, il dominio) finiscono nel certificato
    /// solo alla creazione: per cambiarli si cancellano i due file.
    pub fn load_or_create(
        cert_path: &std::path::Path,
        key_path: &std::path::Path,
        names: &[String],
    ) -> Result<Self, TransportError> {
        if cert_path.is_file() && key_path.is_file() {
            ters_industry_core_crypto::restrict_secret_file(key_path)?;
            let cert_der = std::fs::read(cert_path)?;
            let key_der = std::fs::read(key_path)?;
            // Controlla che la coppia sia usabile prima di ascoltare.
            let _ = server_config(
                CertificateDer::from(cert_der.clone()),
                PrivatePkcs8KeyDer::from(key_der.clone()).into(),
                b"ters-industry-relay/2",
            )?;
            return Ok(RelayIdentity { cert_der, key_der });
        }
        let (cert, key) = ephemeral_cert_names(names)?;
        let cert_der = cert.to_vec();
        let key_der = match key {
            PrivateKeyDer::Pkcs8(k) => k.secret_pkcs8_der().to_vec(),
            _ => {
                return Err(TransportError::Tls(
                    "broker key in unexpected format".into(),
                ));
            }
        };
        if let Some(dir) = cert_path.parent()
            && !dir.as_os_str().is_empty()
        {
            std::fs::create_dir_all(dir)?;
        }
        if let Some(dir) = key_path.parent()
            && !dir.as_os_str().is_empty()
        {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(cert_path, &cert_der)?;
        ters_industry_core_crypto::write_secret_file(key_path, &key_der)?;
        Ok(RelayIdentity { cert_der, key_der })
    }

    /// Certificato DER.
    pub(crate) fn cert(&self) -> CertificateDer<'static> {
        CertificateDer::from(self.cert_der.clone())
    }

    /// Chiave privata.
    pub(crate) fn key(&self) -> PrivateKeyDer<'static> {
        PrivatePkcs8KeyDer::from(self.key_der.clone()).into()
    }
}

pub(crate) fn server_config(
    cert: CertificateDer<'static>,
    key: PrivateKeyDer<'static>,
    alpn: &[u8],
) -> Result<rustls::ServerConfig, TransportError> {
    let mut cfg = rustls::ServerConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(tls_err)?
        .with_no_client_auth()
        .with_single_cert(vec![cert], key)
        .map_err(tls_err)?;
    cfg.alpn_protocols = vec![alpn.to_vec()];
    Ok(cfg)
}

/// Client verso il relay: si accetta solo il certificato del relay fissato in anticipo.
pub(crate) fn pinned_client_config(
    relay_cert: CertificateDer<'static>,
    alpn: &[u8],
) -> Result<rustls::ClientConfig, TransportError> {
    let mut roots = rustls::RootCertStore::empty();
    roots.add(relay_cert).map_err(tls_err)?;
    let mut cfg = rustls::ClientConfig::builder_with_provider(provider())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(tls_err)?
        .with_root_certificates(roots)
        .with_no_client_auth();
    cfg.alpn_protocols = vec![alpn.to_vec()];
    Ok(cfg)
}

/// Verificatore del canale interno.
///
/// Accetta il certificato temporaneo dell'altro capo **senza** giudicarne
/// l'identità, ma verifica comunque la firma TLS 1.3 dell'handshake. L'identità
/// è provata subito dopo, nel canale, dalla firma hardware sull'exporter TLS:
/// se la firma manca o non torna, la sessione viene chiusa prima di qualunque dato.
#[derive(Debug)]
struct BoundLater(Arc<CryptoProvider>);

impl ServerCertVerifier for BoundLater {
    fn verify_server_cert(
        &self,
        _end_entity: &CertificateDer<'_>,
        _intermediates: &[CertificateDer<'_>],
        _server_name: &ServerName<'_>,
        _ocsp_response: &[u8],
        _now: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        _message: &[u8],
        _cert: &CertificateDer<'_>,
        _dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        Err(rustls::Error::General("TLS 1.2 not allowed".into()))
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        cert: &CertificateDer<'_>,
        dss: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        verify_tls13_signature(
            message,
            cert,
            dss,
            &self.0.signature_verification_algorithms,
        )
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

pub(crate) fn inner_client_config(alpn: &[u8]) -> Result<rustls::ClientConfig, TransportError> {
    let p = provider();
    let mut cfg = rustls::ClientConfig::builder_with_provider(p.clone())
        .with_protocol_versions(&[&rustls::version::TLS13])
        .map_err(tls_err)?
        .dangerous()
        .with_custom_certificate_verifier(Arc::new(BoundLater(p)))
        .with_no_client_auth();
    cfg.alpn_protocols = vec![alpn.to_vec()];
    Ok(cfg)
}
