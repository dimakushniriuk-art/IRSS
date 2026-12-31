//! Simulatore di rete scarsa: un inoltro UDP tra un programma e il relay che
//! aggiunge ritardo, limite di banda, coda limitata e perdita di pacchetti.
//!
//! Serve a misurare TERS Industry in condizioni realistiche (4G debole, ADSL lontana,
//! satellite) senza strumenti di sistema: funziona su Linux, Windows e in CI.

use std::collections::HashMap;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;
use tokio::net::UdpSocket;
use tokio::sync::Mutex;
use tokio::time::Instant;

/// Caratteristiche di una direzione del collegamento.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Link {
    /// Banda in bit al secondo (0 = illimitata).
    pub bits_per_sec: u64,
    /// Ritardo di andata in millisecondi.
    pub delay_ms: u64,
    /// Perdita casuale, da 0.0 a 1.0.
    pub loss: f64,
    /// Coda massima del collegamento in byte (oltre: pacchetto perso).
    pub queue_bytes: u64,
}

impl Link {
    /// Collegamento senza limiti.
    pub const PERFECT: Link = Link {
        bits_per_sec: 0,
        delay_ms: 0,
        loss: 0.0,
        queue_bytes: u64::MAX,
    };

    /// Collegamento con banda, ritardo e perdita; coda di circa 300 ms.
    pub fn new(bits_per_sec: u64, delay_ms: u64, loss: f64) -> Link {
        Link {
            bits_per_sec,
            delay_ms,
            loss,
            queue_bytes: (bits_per_sec / 8 * 3 / 10).max(16 * 1024),
        }
    }
}

/// Contatori di un inoltro.
#[derive(Debug, Default)]
pub struct Counters {
    /// Byte consegnati verso il relay.
    pub up_bytes: AtomicU64,
    /// Byte consegnati verso il programma.
    pub down_bytes: AtomicU64,
    /// Pacchetti persi (casuali o coda piena).
    pub dropped: AtomicU64,
}

struct Shaper {
    link: Link,
    free_at: Instant,
    rng: u64,
}

impl Shaper {
    fn new(link: Link, seed: u64) -> Self {
        Shaper {
            link,
            free_at: Instant::now(),
            rng: seed | 1,
        }
    }

    fn random(&mut self) -> f64 {
        self.rng ^= self.rng << 13;
        self.rng ^= self.rng >> 7;
        self.rng ^= self.rng << 17;
        (self.rng >> 11) as f64 / (1u64 << 53) as f64
    }

    /// Quando consegnare un pacchetto, o `None` se va perso.
    fn admit(&mut self, len: usize) -> Option<Instant> {
        if self.link.loss > 0.0 && self.random() < self.link.loss {
            return None;
        }
        let now = Instant::now();
        let start = self.free_at.max(now);
        if self.link.bits_per_sec > 0 {
            let queued = start.saturating_duration_since(now).as_secs_f64()
                * self.link.bits_per_sec as f64
                / 8.0;
            if queued + len as f64 > self.link.queue_bytes as f64 {
                return None;
            }
            let tx = Duration::from_secs_f64(len as f64 * 8.0 / self.link.bits_per_sec as f64);
            self.free_at = start + tx;
        } else {
            self.free_at = start;
        }
        Some(self.free_at + Duration::from_millis(self.link.delay_ms))
    }
}

/// Avvia un inoltro: i programmi si collegano all'indirizzo restituito invece
/// che al relay. `up`: dal programma al relay; `down`: dal relay al programma.
pub async fn start(
    relay: SocketAddr,
    up: Link,
    down: Link,
) -> std::io::Result<(SocketAddr, Arc<Counters>)> {
    let front = Arc::new(UdpSocket::bind("127.0.0.1:0").await?);
    let addr = front.local_addr()?;
    let counters = Arc::new(Counters::default());
    let up_shaper = Arc::new(Mutex::new(Shaper::new(up, 0x9e37_79b9_7f4a_7c15)));
    let down_shaper = Arc::new(Mutex::new(Shaper::new(down, 0xd1b5_4a32_d192_ed03)));
    let peers: Arc<Mutex<HashMap<SocketAddr, Arc<UdpSocket>>>> = Arc::default();
    let c = counters.clone();
    tokio::spawn(async move {
        let mut buf = vec![0u8; 65_536];
        while let Ok((n, from)) = front.recv_from(&mut buf).await {
            let back = {
                let mut p = peers.lock().await;
                match p.get(&from) {
                    Some(s) => s.clone(),
                    None => {
                        let Ok(s) = UdpSocket::bind("127.0.0.1:0").await else {
                            continue;
                        };
                        let s = Arc::new(s);
                        if s.connect(relay).await.is_err() {
                            continue;
                        }
                        p.insert(from, s.clone());
                        // Ritorno: dal relay al programma.
                        let (s2, front2, sh, c2) =
                            (s.clone(), front.clone(), down_shaper.clone(), c.clone());
                        tokio::spawn(async move {
                            let mut b = vec![0u8; 65_536];
                            while let Ok(n) = s2.recv(&mut b).await {
                                let f = front2.clone();
                                deliver(&sh, &c2, b[..n].to_vec(), false, move |d| async move {
                                    let _ = f.send_to(&d, from).await;
                                })
                                .await;
                            }
                        });
                        s
                    }
                }
            };
            deliver(&up_shaper, &c, buf[..n].to_vec(), true, move |d| {
                let b = back.clone();
                async move {
                    let _ = b.send(&d).await;
                }
            })
            .await;
        }
    });
    Ok((addr, counters))
}

async fn deliver<F, Fut>(
    shaper: &Mutex<Shaper>,
    c: &Arc<Counters>,
    data: Vec<u8>,
    up: bool,
    send: F,
) where
    F: FnOnce(Vec<u8>) -> Fut + Send + 'static,
    Fut: std::future::Future<Output = ()> + Send,
{
    let at = shaper.lock().await.admit(data.len());
    let Some(at) = at else {
        c.dropped.fetch_add(1, Ordering::Relaxed);
        return;
    };
    let c = c.clone();
    tokio::spawn(async move {
        tokio::time::sleep_until(at).await;
        let n = data.len() as u64;
        send(data).await;
        if up {
            c.up_bytes.fetch_add(n, Ordering::Relaxed);
        } else {
            c.down_bytes.fetch_add(n, Ordering::Relaxed);
        }
    });
}
