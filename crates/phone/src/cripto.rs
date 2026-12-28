//! Crittografia di WebRTC (DTLS e SRTP) solo in Rust, senza codice C.
//!
//! `str0m` chiede un «fornitore» di crittografia. Quello pronto in Rust puro
//! (`str0m-rust-crypto`) si porta dietro `aws-lc` (codice C) solo per creare il
//! certificato DTLS: qui lo stesso lavoro è fatto con `dimpl` (RustCrypto) e il
//! certificato con `rcgen` + `ring`, già usati dal resto di TERS Industry.
//! Adattato da `str0m-rust-crypto` 0.7.0 (MIT OR Apache-2.0), vedi
//! `docs/attribuzioni.md`.

use std::sync::Arc;
use std::time::Instant;

use aes::cipher::{Array, BlockCipherEncrypt};
use aes_gcm::aead::{Aead, KeyInit, Payload};
use aes_gcm::{Aes128Gcm, Aes256Gcm, Nonce};
use ctr::cipher::{KeyIvInit, StreamCipher};
use hmac::{Hmac, Mac};
use sha1::Sha1;
use sha2::{Digest, Sha256};
use str0m::crypto::dtls::{
    DtlsCert, DtlsImplError, DtlsInstance, DtlsOutput, DtlsProvider, DtlsVersion, ProtocolVersion,
};
use str0m::crypto::{
    AeadAes128Gcm, AeadAes128GcmCipher, AeadAes256Gcm, AeadAes256GcmCipher, Aes128CmSha1_80Cipher,
    CryptoProvider, Sha1HmacProvider, Sha1Provider, Sha256Provider, SrtpProvider,
    SupportedAeadAes128Gcm, SupportedAeadAes256Gcm, SupportedAes128CmSha1_80,
};

use crate::PhoneError;

/// Certificato DTLS temporaneo del tecnico, nuovo per ogni collegamento.
#[derive(Clone)]
pub struct Certificato {
    pub(crate) cert: DtlsCert,
    /// SHA-256 del certificato (impronta messa nel QR).
    pub impronta: [u8; 32],
}

impl std::fmt::Debug for Certificato {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Certificato").finish_non_exhaustive()
    }
}

impl Certificato {
    /// Crea un certificato P-256 autofirmato con un numero di serie casuale.
    pub fn nuovo() -> Result<Self, PhoneError> {
        let key = rcgen::KeyPair::generate_for(&rcgen::PKCS_ECDSA_P256_SHA256)
            .map_err(|_| PhoneError::Crypto("DTLS key"))?;
        let mut params = rcgen::CertificateParams::new(Vec::<String>::new())
            .map_err(|_| PhoneError::Crypto("DTLS certificate"))?;
        let mut dn = rcgen::DistinguishedName::new();
        dn.push(rcgen::DnType::CommonName, "TERS Industry tecnico");
        params.distinguished_name = dn;
        // Numero di serie diverso per ogni certificato (Firefox lo richiede).
        let mut serial = [0u8; 16];
        getrandom::fill(&mut serial).map_err(|_| PhoneError::Crypto("random"))?;
        serial[0] &= 0x7f;
        params.serial_number = Some(serial.to_vec().into());
        let cert = params
            .self_signed(&key)
            .map_err(|_| PhoneError::Crypto("DTLS certificate"))?;
        let der = cert.der().to_vec();
        let impronta: [u8; 32] = Sha256::digest(&der).into();
        Ok(Certificato {
            cert: DtlsCert {
                certificate: der,
                private_key: key.serialize_der(),
            },
            impronta,
        })
    }
}

/// Fornitore di crittografia per `str0m`.
pub fn fornitore() -> Arc<CryptoProvider> {
    static SRTP: Srtp = Srtp;
    static SHA1_HMAC: Sha1HmacR = Sha1HmacR;
    static SHA1: Sha1R = Sha1R;
    static SHA256: Sha256R = Sha256R;
    static DTLS: Dtls = Dtls;
    Arc::new(CryptoProvider {
        srtp_provider: &SRTP,
        sha1_hmac_provider: &SHA1_HMAC,
        sha1_provider: &SHA1,
        sha256_provider: &SHA256,
        dtls_provider: &DTLS,
    })
}

#[derive(Debug)]
struct Sha1R;
impl Sha1Provider for Sha1R {
    fn sha1(&self, data: &[u8]) -> [u8; 20] {
        Sha1::digest(data).into()
    }
}

#[derive(Debug)]
struct Sha256R;
impl Sha256Provider for Sha256R {
    fn sha256(&self, data: &[u8]) -> [u8; 32] {
        Sha256::digest(data).into()
    }
}

#[derive(Debug)]
struct Sha1HmacR;
impl Sha1HmacProvider for Sha1HmacR {
    fn sha1_hmac(&self, key: &[u8], payloads: &[&[u8]]) -> [u8; 20] {
        // HMAC accetta chiavi di qualunque lunghezza: l'errore non può capitare.
        let Ok(mut mac) = <Hmac<Sha1> as KeyInit>::new_from_slice(key) else {
            return [0; 20];
        };
        for p in payloads {
            mac.update(p);
        }
        mac.finalize().into_bytes().into()
    }
}

#[derive(Debug)]
struct Dtls;
impl DtlsProvider for Dtls {
    fn generate_certificate(&self) -> Option<DtlsCert> {
        Certificato::nuovo().ok().map(|c| c.cert)
    }

    fn new_dtls(
        &self,
        cert: &DtlsCert,
        now: Instant,
        dtls_version: DtlsVersion,
        mtu: Option<usize>,
    ) -> Result<Box<dyn DtlsInstance>, str0m::crypto::CryptoError> {
        // ICE verifica già la raggiungibilità: il cookie del server non serve.
        let mut b = dimpl::Config::builder().use_server_cookie(false);
        if let Some(mtu) = mtu {
            b = b.mtu(mtu);
        }
        let config = Arc::new(
            b.build()
                .map_err(|e| str0m::crypto::CryptoError::Other(format!("dimpl: {e}")))?,
        );
        let c = cert.clone();
        let dtls = match dtls_version {
            DtlsVersion::Dtls12 => dimpl::Dtls::new_12(config, c, now),
            DtlsVersion::Dtls13 => dimpl::Dtls::new_13(config, c, now),
            DtlsVersion::Auto => dimpl::Dtls::new_auto(config, c, now),
            _ => {
                return Err(str0m::crypto::CryptoError::Other(
                    "DTLS version not supported".into(),
                ));
            }
        };
        Ok(Box::new(Istanza(dtls)))
    }
}

struct Istanza(dimpl::Dtls);
impl std::fmt::Debug for Istanza {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Istanza DTLS")
    }
}
impl DtlsInstance for Istanza {
    fn set_active(&mut self, active: bool) {
        self.0.set_active(active);
    }
    fn handle_packet(&mut self, packet: &[u8]) -> Result<(), DtlsImplError> {
        self.0.handle_packet(packet)
    }
    fn poll_output<'a>(&mut self, buf: &'a mut [u8]) -> DtlsOutput<'a> {
        self.0.poll_output(buf)
    }
    fn handle_timeout(&mut self, now: Instant) -> Result<(), DtlsImplError> {
        self.0.handle_timeout(now)
    }
    fn send_application_data(&mut self, data: &[u8]) -> Result<usize, DtlsImplError> {
        self.0.send_application_data(data)
    }
    fn is_active(&self) -> bool {
        self.0.is_active()
    }
    fn protocol_version(&self) -> Option<ProtocolVersion> {
        self.0.protocol_version()
    }
    fn is_closing(&self) -> bool {
        self.0.is_closing()
    }
    fn is_closed(&self) -> bool {
        self.0.is_closed()
    }
    fn close(&mut self) -> Result<(), DtlsImplError> {
        self.0.close()
    }
}

type Aes128Ctr = ctr::Ctr128BE<aes::Aes128>;

fn errore(msg: &str) -> str0m::crypto::CryptoError {
    str0m::crypto::CryptoError::Other(msg.into())
}

struct Ctr {
    key: [u8; 16],
}
impl std::fmt::Debug for Ctr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Aes128Ctr")
    }
}
impl Aes128CmSha1_80Cipher for Ctr {
    fn encrypt(
        &mut self,
        iv: &[u8; 16],
        input: &[u8],
        output: &mut [u8],
    ) -> Result<(), str0m::crypto::CryptoError> {
        let out = output
            .get_mut(..input.len())
            .ok_or_else(|| errore("uscita corta"))?;
        out.copy_from_slice(input);
        Aes128Ctr::new(&self.key.into(), iv.into()).apply_keystream(out);
        Ok(())
    }
    fn decrypt(
        &mut self,
        iv: &[u8; 16],
        input: &[u8],
        output: &mut [u8],
    ) -> Result<(), str0m::crypto::CryptoError> {
        self.encrypt(iv, input, output)
    }
}

/// AES-GCM a 128 o 256 bit con le stesse regole.
macro_rules! gcm {
    ($enc:ident, $dec:ident, $t:ty) => {
        fn $enc(
            c: &$t,
            iv: &[u8; 12],
            aad: &[u8],
            input: &[u8],
            output: &mut [u8],
        ) -> Result<(), str0m::crypto::CryptoError> {
            let nonce = Nonce::from(*iv);
            let ct = c
                .encrypt(&nonce, Payload { msg: input, aad })
                .map_err(|_| errore("AES-GCM"))?;
            output
                .get_mut(..ct.len())
                .ok_or_else(|| errore("uscita corta"))?
                .copy_from_slice(&ct);
            Ok(())
        }

        fn $dec(
            c: &$t,
            iv: &[u8; 12],
            aads: &[&[u8]],
            input: &[u8],
            output: &mut [u8],
        ) -> Result<usize, str0m::crypto::CryptoError> {
            let nonce = Nonce::from(*iv);
            let aad = aads.concat();
            let pt = c
                .decrypt(
                    &nonce,
                    Payload {
                        msg: input,
                        aad: &aad,
                    },
                )
                .map_err(|_| errore("AES-GCM"))?;
            output
                .get_mut(..pt.len())
                .ok_or_else(|| errore("uscita corta"))?
                .copy_from_slice(&pt);
            Ok(pt.len())
        }
    };
}
gcm!(gcm128_encrypt, gcm128_decrypt, Aes128Gcm);
gcm!(gcm256_encrypt, gcm256_decrypt, Aes256Gcm);

struct Gcm128(Aes128Gcm);
impl std::fmt::Debug for Gcm128 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Aes128Gcm")
    }
}
impl AeadAes128GcmCipher for Gcm128 {
    fn encrypt(
        &mut self,
        iv: &[u8; AeadAes128Gcm::IV_LEN],
        aad: &[u8],
        input: &[u8],
        output: &mut [u8],
    ) -> Result<(), str0m::crypto::CryptoError> {
        gcm128_encrypt(&self.0, iv, aad, input, output)
    }
    fn decrypt(
        &mut self,
        iv: &[u8; AeadAes128Gcm::IV_LEN],
        aads: &[&[u8]],
        input: &[u8],
        output: &mut [u8],
    ) -> Result<usize, str0m::crypto::CryptoError> {
        gcm128_decrypt(&self.0, iv, aads, input, output)
    }
}

struct Gcm256(Aes256Gcm);
impl std::fmt::Debug for Gcm256 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Aes256Gcm")
    }
}
impl AeadAes256GcmCipher for Gcm256 {
    fn encrypt(
        &mut self,
        iv: &[u8; AeadAes256Gcm::IV_LEN],
        aad: &[u8],
        input: &[u8],
        output: &mut [u8],
    ) -> Result<(), str0m::crypto::CryptoError> {
        gcm256_encrypt(&self.0, iv, aad, input, output)
    }
    fn decrypt(
        &mut self,
        iv: &[u8; AeadAes256Gcm::IV_LEN],
        aads: &[&[u8]],
        input: &[u8],
        output: &mut [u8],
    ) -> Result<usize, str0m::crypto::CryptoError> {
        gcm256_decrypt(&self.0, iv, aads, input, output)
    }
}

#[derive(Debug)]
struct SupCtr;
impl SupportedAes128CmSha1_80 for SupCtr {
    fn create_cipher(&self, key: [u8; 16], _encrypt: bool) -> Box<dyn Aes128CmSha1_80Cipher> {
        Box::new(Ctr { key })
    }
}
#[derive(Debug)]
struct SupGcm128;
impl SupportedAeadAes128Gcm for SupGcm128 {
    fn create_cipher(&self, key: [u8; 16], _encrypt: bool) -> Box<dyn AeadAes128GcmCipher> {
        Box::new(Gcm128(Aes128Gcm::new(&key.into())))
    }
}
#[derive(Debug)]
struct SupGcm256;
impl SupportedAeadAes256Gcm for SupGcm256 {
    fn create_cipher(&self, key: [u8; 32], _encrypt: bool) -> Box<dyn AeadAes256GcmCipher> {
        Box::new(Gcm256(Aes256Gcm::new(&key.into())))
    }
}

#[derive(Debug)]
struct Srtp;

/// Un giro AES in modo ECB su un blocco più un blocco di riempimento PKCS#7,
/// come richiesto da `str0m` per derivare le chiavi SRTP.
macro_rules! ecb {
    ($nome:ident, $t:ty) => {
        fn $nome(key: &[u8], input: &[u8], output: &mut [u8]) {
            let Ok(c) = <$t as KeyInit>::new_from_slice(key) else {
                return;
            };
            let (Ok(mut b1), Some(out)) = (Array::try_from(input), output.get_mut(..32)) else {
                return;
            };
            c.encrypt_block(&mut b1);
            let mut b2 = Array::from([0x10u8; 16]);
            c.encrypt_block(&mut b2);
            out[..16].copy_from_slice(&b1);
            out[16..].copy_from_slice(&b2);
        }
    };
}
ecb!(ecb128, aes::Aes128);
ecb!(ecb256, aes::Aes256);

impl SrtpProvider for Srtp {
    fn aes_128_cm_sha1_80(&self) -> &'static dyn SupportedAes128CmSha1_80 {
        &SupCtr
    }
    fn aead_aes_128_gcm(&self) -> &'static dyn SupportedAeadAes128Gcm {
        &SupGcm128
    }
    fn aead_aes_256_gcm(&self) -> &'static dyn SupportedAeadAes256Gcm {
        &SupGcm256
    }
    fn srtp_aes_128_ecb_round(&self, key: &[u8], input: &[u8], output: &mut [u8]) {
        ecb128(key, input, output);
    }
    fn srtp_aes_256_ecb_round(&self, key: &[u8], input: &[u8], output: &mut [u8]) {
        ecb256(key, input, output);
    }
}
