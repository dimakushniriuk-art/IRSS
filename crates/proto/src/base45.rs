//! Base45 (RFC 9285): usa solo i caratteri del modo alfanumerico dei QR,
//! che è il modo più compatto per codificare dati binari in un QR.

const ALPHABET: &[u8; 45] = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:";

/// Codifica in base45.
pub fn encode(data: &[u8]) -> String {
    let mut out = String::with_capacity(data.len() * 3 / 2 + 2);
    for chunk in data.chunks(2) {
        if let [a, b] = chunk {
            let mut n = u32::from(*a) * 256 + u32::from(*b);
            for _ in 0..3 {
                out.push(char::from(ALPHABET[(n % 45) as usize]));
                n /= 45;
            }
        } else if let [a] = chunk {
            let mut n = u32::from(*a);
            for _ in 0..2 {
                out.push(char::from(ALPHABET[(n % 45) as usize]));
                n /= 45;
            }
        }
    }
    out
}

/// Decodifica base45. Restituisce `None` se il testo non è valido.
pub fn decode(text: &str) -> Option<Vec<u8>> {
    let vals: Option<Vec<u32>> = text
        .bytes()
        .map(|c| ALPHABET.iter().position(|&a| a == c).map(|p| p as u32))
        .collect();
    let vals = vals?;
    let mut out = Vec::with_capacity(vals.len() * 2 / 3);
    for chunk in vals.chunks(3) {
        match chunk {
            [c, d, e] => {
                let n = c + d * 45 + e * 45 * 45;
                if n > 0xFFFF {
                    return None;
                }
                out.push((n >> 8) as u8);
                out.push((n & 0xFF) as u8);
            }
            [c, d] => {
                let n = c + d * 45;
                if n > 0xFF {
                    return None;
                }
                out.push(n as u8);
            }
            _ => return None,
        }
    }
    Some(out)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    // Vettori di prova della RFC 9285, sezione 4.
    #[test]
    fn vettori_rfc() {
        assert_eq!(encode(b"AB"), "BB8");
        assert_eq!(encode(b"Hello!!"), "%69 VD92EX0");
        assert_eq!(encode(b"base-45"), "UJCLQE7W581");
        assert_eq!(decode("QED8WEX0").unwrap(), b"ietf!");
    }

    #[test]
    fn andata_e_ritorno() {
        let data: Vec<u8> = (0..=255).collect();
        assert_eq!(decode(&encode(&data)).unwrap(), data);
    }

    #[test]
    fn testo_non_valido() {
        assert!(decode("GGW").is_none()); // 65535 + 1 oltre il limite
        assert!(decode("a").is_none());
        assert!(decode("A").is_none());
    }
}
