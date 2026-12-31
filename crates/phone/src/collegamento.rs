//! Collegamento WebRTC dal lato del tecnico, senza rete propria («sans-IO»):
//! chi lo usa consegna i pacchetti ricevuti e spedisce quelli in uscita.
//!
//! - Video solo dal telefono al tecnico (VP8, decodificato in Rust).
//! - Audio nei due sensi: Opus se il telefono lo offre, altrimenti G.711 µ-law.
//! - ICE «lite»: il tecnico non cerca indirizzi, ne dichiara uno solo (quello
//!   del relay del centralino); il telefono lo contatta.

use std::collections::VecDeque;
use std::net::SocketAddr;
use std::time::{Duration, Instant};

use str0m::change::SdpOffer;
use str0m::format::Codec;
use str0m::media::{Direction, Frequency, KeyframeRequestKind, MediaKind, MediaTime, Mid};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, IceConnectionState, Input, Output, Rtc, RtcConfig};
use ters_industry_screen::Frame;

use crate::cripto::{Certificato, fornitore};
use crate::invito::{Invito, impronta_sdp};
use crate::opus::{self, Decoder as OpusDecoder, Encoder as OpusEncoder};
use crate::{PhoneError, g711};

/// Lato massimo dell'immagine accettata dal telefono (pixel).
pub const LATO_MASSIMO: u32 = 2048;
/// Lunghezza massima di un'offerta SDP (byte).
pub const SDP_MASSIMO: usize = 32 * 1024;
/// Silenzio dopo il quale il telefono è considerato perso.
pub const SILENZIO_MASSIMO: Duration = Duration::from_secs(5);
/// Intervallo minimo tra due richieste di immagine chiave.
const PAUSA_PLI: Duration = Duration::from_millis(500);

/// Ciò che il collegamento chiede di fare a chi lo guida.
#[derive(Debug)]
pub enum Evento {
    /// Spedire un pacchetto UDP.
    Invia {
        /// Indirizzo del telefono.
        a: SocketAddr,
        /// Indirizzo locale da cui spedire.
        da: SocketAddr,
        /// Contenuto (già cifrato).
        dati: Vec<u8>,
    },
    /// Il telefono è collegato (ICE e DTLS conclusi).
    Collegato,
    /// Nuova immagine dalla fotocamera.
    Immagine(Frame),
    /// 20 ms di audio dal telefono, 8 kHz mono.
    Audio(Vec<i16>),
    /// Collegamento chiuso o perso.
    Chiuso,
}

/// Collegamento con un telefono.
pub struct Collegamento {
    rtc: Rtc,
    locale: SocketAddr,
    video: Option<Mid>,
    audio: Option<Mid>,
    opus_enc: Option<OpusEncoder>,
    opus_dec: Option<OpusDecoder>,
    decoder: Option<vp8_decoder::Decoder>,
    attesa_chiave: bool,
    ultimo_pli: Option<Instant>,
    tempo_audio: u64,
    scadenza: Instant,
    ultimo_rx: Instant,
    eventi: VecDeque<Evento>,
    chiuso: bool,
    /// Immagini ricevute e decodificate (per prove e statistiche).
    pub immagini: u64,
    /// Pacchetti audio ricevuti.
    pub pacchetti_audio: u64,
}

impl std::fmt::Debug for Collegamento {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Collegamento")
            .field("locale", &self.locale)
            .field("chiuso", &self.chiuso)
            .finish_non_exhaustive()
    }
}

impl Collegamento {
    /// Accetta l'offerta del telefono e prepara la risposta SDP.
    ///
    /// `mac` è la firma del telefono sulla propria impronta DTLS, fatta con il
    /// segreto dell'invito. `locale` è l'indirizzo dichiarato al telefono.
    pub fn accetta(
        certificato: &Certificato,
        invito: &Invito,
        offerta: &str,
        mac: &[u8],
        locale: SocketAddr,
        now: Instant,
    ) -> Result<(Self, String), PhoneError> {
        if certificato.impronta != invito.impronta {
            return Err(PhoneError::Invito("certificate does not match the invite"));
        }
        if offerta.len() > SDP_MASSIMO {
            return Err(PhoneError::Sdp("offer too long"));
        }
        let fp = impronta_sdp(offerta)?;
        if !invito.verifica_mac(&fp, mac) {
            return Err(PhoneError::Rifiutato("phone signature not valid"));
        }
        let offer = SdpOffer::from_sdp_string(offerta).map_err(|_| PhoneError::Sdp("offer"))?;
        let mut rtc = RtcConfig::new()
            .set_crypto_provider(fornitore())
            .set_dtls_cert(certificato.cert.clone())
            .set_ice_lite(true)
            .clear_codecs()
            .enable_vp8(true)
            .enable_opus(true, false)
            .enable_pcmu(true, false)
            .build(now);
        let cand = Candidate::host(locale, "udp").map_err(|_| PhoneError::Sdp("local address"))?;
        rtc.add_local_candidate(cand);
        let answer = rtc
            .sdp_api()
            .accept_offer(offer)
            .map_err(|_| PhoneError::Sdp("offer not acceptable"))?;
        let mut c = Collegamento {
            rtc,
            locale,
            video: None,
            audio: None,
            opus_enc: OpusEncoder::new().ok(),
            opus_dec: OpusDecoder::new().ok(),
            decoder: None,
            attesa_chiave: true,
            ultimo_pli: None,
            tempo_audio: 0,
            scadenza: now,
            ultimo_rx: now,
            eventi: VecDeque::new(),
            chiuso: false,
            immagini: 0,
            pacchetti_audio: 0,
        };
        c.svuota(now);
        Ok((c, answer.to_sdp_string()))
    }

    /// Pacchetto UDP arrivato dal telefono.
    pub fn ricevi(&mut self, da: SocketAddr, dati: &[u8], now: Instant) {
        if self.chiuso {
            return;
        }
        let Ok(r) = Receive::new(Protocol::Udp, da, self.locale, dati) else {
            return;
        };
        self.ultimo_rx = now;
        if self.rtc.handle_input(Input::Receive(now, r)).is_err() {
            self.chiudi();
            return;
        }
        self.svuota(now);
    }

    /// Da chiamare quando arriva [`Collegamento::scadenza`].
    pub fn tempo(&mut self, now: Instant) {
        if self.chiuso {
            return;
        }
        // Telefono chiuso, senza rete o pagina abbandonata: nessun pacchetto.
        if now.saturating_duration_since(self.ultimo_rx) > SILENZIO_MASSIMO {
            self.chiudi();
            return;
        }
        if self.rtc.handle_input(Input::Timeout(now)).is_err() {
            self.chiudi();
            return;
        }
        self.svuota(now);
    }

    /// Prossimo istante in cui chiamare [`Collegamento::tempo`].
    pub fn scadenza(&self) -> Instant {
        self.scadenza
            .min(self.ultimo_rx + SILENZIO_MASSIMO + Duration::from_millis(10))
    }

    /// Prossimo evento da gestire.
    pub fn prossimo(&mut self) -> Option<Evento> {
        self.eventi.pop_front()
    }

    /// Vero dopo la chiusura.
    pub fn chiuso(&self) -> bool {
        self.chiuso
    }

    /// Invia 20 ms di audio del tecnico (160 campioni a 8 kHz).
    pub fn invia_audio(&mut self, pcm: &[i16], now: Instant) {
        let Some(mid) = self.audio else { return };
        if self.chiuso || !self.rtc.is_connected() {
            return;
        }
        let Some(w) = self.rtc.writer(mid) else {
            return;
        };
        let opus_pt = w
            .payload_params()
            .find(|p| p.spec().codec == Codec::Opus)
            .map(|p| p.pt());
        if let (Some(pt), Some(enc)) = (opus_pt, self.opus_enc.as_mut()) {
            let up = opus::upsample_8k_to_48k(pcm);
            if up.len() == opus::CAMPIONI_20MS
                && let Ok(packet) = enc.encode(&up)
            {
                let t = MediaTime::new(self.tempo_audio, Frequency::FORTY_EIGHT_KHZ);
                self.tempo_audio += opus::CAMPIONI_20MS as u64;
                if w.write(pt, now, t, packet).is_err() {
                    return;
                }
                self.svuota(now);
                return;
            }
        }
        let Some(pt) = w
            .payload_params()
            .find(|p| p.spec().codec == Codec::PCMU)
            .map(|p| p.pt())
        else {
            return;
        };
        let t = MediaTime::new(self.tempo_audio, Frequency::EIGHT_KHZ);
        self.tempo_audio += pcm.len() as u64;
        if w.write(pt, now, t, g711::codifica_blocco(pcm)).is_err() {
            return;
        }
        self.svuota(now);
    }

    /// Chiude il collegamento.
    pub fn chiudi(&mut self) {
        if !self.chiuso {
            self.chiuso = true;
            self.rtc.disconnect();
            self.eventi.push_back(Evento::Chiuso);
        }
    }

    fn svuota(&mut self, now: Instant) {
        loop {
            match self.rtc.poll_output() {
                Ok(Output::Timeout(t)) => {
                    self.scadenza = t;
                    break;
                }
                Ok(Output::Transmit(t)) => self.eventi.push_back(Evento::Invia {
                    a: t.destination,
                    da: t.source,
                    dati: t.contents.to_vec(),
                }),
                Ok(Output::Event(e)) => self.evento(e, now),
                Err(_) => {
                    self.chiudi();
                    break;
                }
            }
        }
    }

    fn evento(&mut self, e: Event, now: Instant) {
        match e {
            Event::Connected => self.eventi.push_back(Evento::Collegato),
            Event::IceConnectionStateChange(IceConnectionState::Disconnected) => self.chiudi(),
            Event::MediaAdded(m) => match m.kind {
                MediaKind::Video if self.video.is_none() => self.video = Some(m.mid),
                MediaKind::Audio if self.audio.is_none() => self.audio = Some(m.mid),
                _ => {}
            },
            Event::MediaData(d) => {
                if Some(d.mid) == self.video && d.params.spec().codec == Codec::Vp8 {
                    if !d.contiguous {
                        self.attesa_chiave = true;
                    }
                    self.video_frame(&d.data, now);
                } else if Some(d.mid) == self.audio && d.params.spec().codec == Codec::Opus {
                    self.pacchetti_audio += 1;
                    if d.data.len() <= 4000
                        && let Some(dec) = self.opus_dec.as_mut()
                        && let Ok(pcm48) = dec.decode(&d.data)
                    {
                        self.eventi
                            .push_back(Evento::Audio(opus::downsample_48k_to_8k(&pcm48)));
                    }
                } else if Some(d.mid) == self.audio && d.params.spec().codec == Codec::PCMU {
                    self.pacchetti_audio += 1;
                    if d.data.len() <= 4000 {
                        self.eventi
                            .push_back(Evento::Audio(g711::decodifica_blocco(&d.data)));
                    }
                }
            }
            _ => {}
        }
    }

    fn video_frame(&mut self, data: &[u8], now: Instant) {
        let Ok(info) = vp8_decoder::frame_info(data) else {
            self.chiedi_chiave(now);
            return;
        };
        if info.keyframe {
            if info
                .dimensions
                .is_none_or(|d| d.width as u32 > LATO_MASSIMO || d.height as u32 > LATO_MASSIMO)
            {
                self.decoder = None;
                return;
            }
            // Ogni chiave può cambiare dimensioni (telefono ruotato): decoder nuovo.
            self.decoder = Some(vp8_decoder::Decoder::new());
            self.attesa_chiave = false;
        } else if self.attesa_chiave {
            self.chiedi_chiave(now);
            return;
        }
        let Some(dec) = self.decoder.as_mut() else {
            self.chiedi_chiave(now);
            return;
        };
        match dec.decode(data) {
            Ok(Some(p)) => {
                let mut f = Frame::black(p.width, p.height);
                ters_industry_screen::video::picture_to_rgba(&p, &mut f);
                self.immagini += 1;
                self.eventi.push_back(Evento::Immagine(f));
            }
            Ok(None) => {}
            Err(_) => {
                self.decoder = None;
                self.attesa_chiave = true;
                self.chiedi_chiave(now);
            }
        }
    }

    fn chiedi_chiave(&mut self, now: Instant) {
        if self
            .ultimo_pli
            .is_some_and(|t| now.duration_since(t) < PAUSA_PLI)
        {
            return;
        }
        let Some(mid) = self.video else { return };
        let Some(mut w) = self.rtc.writer(mid) else {
            return;
        };
        if w.is_request_keyframe_possible(KeyframeRequestKind::Pli)
            && w.request_keyframe(None, KeyframeRequestKind::Pli).is_ok()
        {
            self.ultimo_pli = Some(now);
        }
    }
}

/// Direzioni accettate: il telefono non riceve mai video.
pub fn direzione_video_ammessa(d: Direction) -> bool {
    matches!(d, Direction::SendOnly | Direction::Inactive)
}
