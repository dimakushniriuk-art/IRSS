//! Cifratura per un destinatario (chiave pubblica P-256): ECDH con una chiave
//! usa-e-getta, HKDF-SHA256 e AES-256-GCM. Serve ai registri di sessione: chi
//! li trasporta e li conserva (il centralino) non può leggerli; solo chi ha la
//! chiave privata dei registri.
//!
//! Formato: `1 | chiave pubblica usa-e-getta compressa (33 byte) | testo cifrato + tag`.
//! Ogni messaggio ha una chiave AES nuova, quindi il nonce può essere fisso.

use crate::{CryptoError, PublicKey, Signer, SoftKey};
use aes_gcm::aead::{Aead, Payload};
use aes_gcm::{Aes256Gcm, KeyInit, Nonce};
use zeroize::Zeroizing;

const VERSION: u8 = 2;
const PUB_LEN: usize = 33;
const INFO: &[u8] = b"TERS-INDUSTRY/v2/seal";

fn derive(shared: &[u8], eph_pub: &[u8], recipient: &[u8]) -> Result<Aes256Gcm, CryptoError> {
    let mut salt = eph_pub.to_vec();
    salt.extend_from_slice(recipient);
    let hk = hkdf::Hkdf::<sha2::Sha256>::new(Some(&salt), shared);
    let mut key = Zeroizing::new([0u8; 32]);
    hk.expand(INFO, key.as_mut())
        .map_err(|_| CryptoError::Signing("hkdf".into()))?;
    Aes256Gcm::new_from_slice(key.as_ref()).map_err(|_| CryptoError::Signing("aes".into()))
}

/// Cifra `plaintext` per `recipient`. `aad` è legato al testo cifrato (deve
/// essere uguale per aprirlo) ma non è segreto.
pub fn seal_to(
    recipient: &PublicKey,
    aad: &[u8],
    plaintext: &[u8],
) -> Result<Vec<u8>, CryptoError> {
    let eph = SoftKey::generate()?;
    let shared = p256::ecdh::diffie_hellman(eph.0.as_nonzero_scalar(), recipient.0.as_affine());
    let eph_pub = eph.public_key().to_sec1();
    if eph_pub.len() != PUB_LEN {
        return Err(CryptoError::InvalidPublicKey);
    }
    let cipher = derive(shared.raw_secret_bytes(), &eph_pub, &recipient.to_sec1())?;
    let ct = cipher
        .encrypt(
            &Nonce::default(),
            Payload {
                msg: plaintext,
                aad,
            },
        )
        .map_err(|_| CryptoError::Signing("cifratura".into()))?;
    let mut out = Vec::with_capacity(1 + PUB_LEN + ct.len());
    out.push(VERSION);
    out.extend_from_slice(&eph_pub);
    out.extend_from_slice(&ct);
    Ok(out)
}

/// Apre un messaggio cifrato con [`seal_to`].
pub fn open_sealed(key: &SoftKey, aad: &[u8], blob: &[u8]) -> Result<Vec<u8>, CryptoError> {
    if blob.len() < 1 + PUB_LEN + 16 || blob[0] != VERSION {
        return Err(CryptoError::InvalidSignature);
    }
    let eph_pub = &blob[1..=PUB_LEN];
    let eph = PublicKey::from_sec1(eph_pub)?;
    let shared = p256::ecdh::diffie_hellman(key.0.as_nonzero_scalar(), eph.0.as_affine());
    let cipher = derive(
        shared.raw_secret_bytes(),
        eph_pub,
        &key.public_key().to_sec1(),
    )?;
    cipher
        .decrypt(
            &Nonce::default(),
            Payload {
                msg: &blob[1 + PUB_LEN..],
                aad,
            },
        )
        .map_err(|_| CryptoError::InvalidSignature)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn cifra_e_apre_solo_con_la_chiave_giusta() {
        let k = SoftKey::generate().unwrap();
        let other = SoftKey::generate().unwrap();
        let blob = seal_to(&k.public_key(), b"sessione-1", b"registro segreto").unwrap();
        assert_eq!(
            open_sealed(&k, b"sessione-1", &blob).unwrap(),
            b"registro segreto"
        );
        assert!(open_sealed(&other, b"sessione-1", &blob).is_err());
        assert!(open_sealed(&k, b"sessione-2", &blob).is_err());
        let mut bad = blob.clone();
        let n = bad.len() - 3;
        bad[n] ^= 1;
        assert!(open_sealed(&k, b"sessione-1", &bad).is_err());
        // Due cifrature dello stesso testo sono diverse.
        assert_ne!(
            blob,
            seal_to(&k.public_key(), b"sessione-1", b"registro segreto").unwrap()
        );
    }
}
