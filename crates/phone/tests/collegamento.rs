//! Prova del collegamento tecnico ↔ telefono senza rete e senza browser: il
//! «telefono» è un secondo `str0m` che invia video VP8 e audio Opus.
#![allow(clippy::unwrap_used, clippy::panic, missing_docs)]

use std::net::SocketAddr;
use std::time::{Duration, Instant};

use str0m::change::{SdpAnswer, SdpPendingOffer};
use str0m::format::Codec;
use str0m::media::{Direction, Frequency, MediaKind, MediaTime, Mid};
use str0m::net::{Protocol, Receive};
use str0m::{Candidate, Event, Input, Output, Rtc, RtcConfig};
use ters_industry_phone::invito::impronta_sdp;
use ters_industry_phone::opus::{self, Encoder as OpusEncoder};
use ters_industry_phone::{Certificato, Collegamento, Evento, Invito, PhoneError, cripto};

const TELEFONO: &str = "10.0.0.2:5000";
const TECNICO: &str = "192.0.2.1:3478";

struct Telefono {
    rtc: Rtc,
    video: Mid,
    audio: Mid,
    audio_ricevuto: usize,
    collegato: bool,
}

fn telefono(now: Instant) -> (Telefono, String, SdpPendingOffer) {
    let mut rtc = RtcConfig::new()
        .set_crypto_provider(cripto::fornitore())
        .enable_opus(true, false)
        .enable_pcmu(true, false)
        .build(now);
    rtc.add_local_candidate(Candidate::host(TELEFONO.parse().unwrap(), "udp").unwrap());
    let mut api = rtc.sdp_api();
    let video = api.add_media(MediaKind::Video, Direction::SendOnly, None, None, None);
    let audio = api.add_media(MediaKind::Audio, Direction::SendRecv, None, None, None);
    let (offer, pending) = api.apply().unwrap();
    let t = Telefono {
        rtc,
        video,
        audio,
        audio_ricevuto: 0,
        collegato: false,
    };
    (t, offer.to_sdp_string(), pending)
}

/// Fa girare i due lati finché `fino` è vero o passa il tempo.
fn gira(
    tel: &mut Telefono,
    tec: &mut Collegamento,
    now: &mut Instant,
    passi: usize,
    mut ogni_passo: impl FnMut(&mut Telefono, &mut Collegamento, Instant),
) -> (u64, Option<(u32, u32)>, usize) {
    let (mut immagini, mut dim, mut audio) = (0, None, 0);
    let tel_addr: SocketAddr = TELEFONO.parse().unwrap();
    for _ in 0..passi {
        *now += Duration::from_millis(10);
        ogni_passo(tel, tec, *now);
        // Telefono → tecnico.
        tel.rtc.handle_input(Input::Timeout(*now)).unwrap();
        loop {
            match tel.rtc.poll_output().unwrap() {
                Output::Timeout(_) => break,
                Output::Transmit(t) => tec.ricevi(tel_addr, &t.contents, *now),
                Output::Event(Event::Connected) => tel.collegato = true,
                Output::Event(Event::MediaData(d)) if d.mid == tel.audio => {
                    audio += d.data.len();
                    tel.audio_ricevuto += 1;
                }
                Output::Event(_) => {}
            }
        }
        tec.tempo(*now);
        // Tecnico → telefono.
        while let Some(e) = tec.prossimo() {
            match e {
                Evento::Invia { a, da, dati } => {
                    assert_eq!(a, tel_addr);
                    let r = Receive::new(Protocol::Udp, da, a, &dati).unwrap();
                    tel.rtc.handle_input(Input::Receive(*now, r)).unwrap();
                }
                Evento::Immagine(f) => {
                    immagini += 1;
                    dim = Some((f.width, f.height));
                }
                Evento::Audio(_) | Evento::Collegato | Evento::Chiuso => {}
            }
        }
    }
    (immagini, dim, audio)
}

fn quadro(w: u32, h: u32, n: u32) -> Vec<u8> {
    let mut i420 = vec![128u8; (w * h * 3 / 2) as usize];
    for y in 0..h {
        for x in 0..w {
            i420[(y * w + x) as usize] = ((x + y + n * 4) % 256) as u8;
        }
    }
    i420
}

#[test]
fn video_e_audio_dal_telefono_e_voce_dal_tecnico() {
    let mut now = Instant::now();
    let cert = Certificato::nuovo().unwrap();
    let invito = Invito::nuovo(cert.impronta).unwrap();
    let (mut tel, offerta, pending) = telefono(now);
    let mac = invito.mac(&impronta_sdp(&offerta).unwrap());
    let (mut tec, risposta) = Collegamento::accetta(
        &cert,
        &invito,
        &offerta,
        &mac,
        TECNICO.parse().unwrap(),
        now,
    )
    .unwrap();
    // Il telefono controlla l'impronta del tecnico come fa la pagina web.
    assert_eq!(impronta_sdp(&risposta).unwrap(), invito.impronta);
    let answer = SdpAnswer::from_sdp_string(&risposta).unwrap();
    tel.rtc.sdp_api().accept_answer(pending, answer).unwrap();

    let (w, h) = (320u32, 240u32);
    let mut enc =
        vp8_encoder::Encoder::new(vp8_encoder::EncoderConfig::new(w, h, 25, 400_000)).unwrap();
    let mut n = 0u32;
    let mut audio_t = 0u64;
    let mut opus_enc = OpusEncoder::new().unwrap();
    let (immagini, dim, audio) = gira(&mut tel, &mut tec, &mut now, 400, |tel, tec, now| {
        if !tel.collegato {
            return;
        }
        n += 1;
        // Ogni 40 ms un'immagine, ogni 20 ms audio in entrambi i sensi.
        if n.is_multiple_of(4) {
            let i420 = quadro(w, h, n);
            let p = vp8_encoder::Picture::from_i420(&i420, w, h).unwrap();
            if let Some(f) = enc.encode(&p, n == 4).unwrap() {
                let wr = tel.rtc.writer(tel.video).unwrap();
                let pt = wr
                    .payload_params()
                    .find(|p| p.spec().codec == Codec::Vp8)
                    .unwrap()
                    .pt();
                let t = MediaTime::new(n as u64 * 900, Frequency::NINETY_KHZ);
                wr.write(pt, now, t, f.data).unwrap();
            }
        }
        if n.is_multiple_of(2) {
            let pcm8 = vec![1000i16; 160];
            let pcm48 = opus::upsample_8k_to_48k(&pcm8);
            let packet = opus_enc.encode(&pcm48).unwrap();
            let wr = tel.rtc.writer(tel.audio).unwrap();
            let pt = wr
                .payload_params()
                .find(|p| p.spec().codec == Codec::Opus)
                .unwrap()
                .pt();
            let t = MediaTime::new(audio_t, Frequency::FORTY_EIGHT_KHZ);
            audio_t += opus::CAMPIONI_20MS as u64;
            wr.write(pt, now, t, packet).unwrap();
            tec.invia_audio(&pcm8, now);
        }
    });
    assert!(tel.collegato, "il telefono non si è collegato");
    assert!(immagini >= 50, "immagini ricevute: {immagini}");
    assert_eq!(dim, Some((w, h)));
    assert!(
        tec.pacchetti_audio >= 100,
        "audio dal telefono: {}",
        tec.pacchetti_audio
    );
    assert!(tel.audio_ricevuto >= 100, "audio dal tecnico: {audio} byte");
    assert!(!tec.chiuso());

    // Il telefono smette di trasmettere: il tecnico chiude dopo il silenzio.
    let fine = now + Duration::from_secs(6);
    let mut chiuso = false;
    while now < fine {
        now += Duration::from_millis(100);
        tec.tempo(now);
        while let Some(e) = tec.prossimo() {
            chiuso |= matches!(e, Evento::Chiuso);
        }
    }
    assert!(chiuso && tec.chiuso());
}

#[test]
fn rifiuta_telefono_senza_segreto_e_certificato_sbagliato() {
    let now = Instant::now();
    let cert = Certificato::nuovo().unwrap();
    let invito = Invito::nuovo(cert.impronta).unwrap();
    let (_tel, offerta, _p) = telefono(now);
    let fp = impronta_sdp(&offerta).unwrap();
    let locale: SocketAddr = TECNICO.parse().unwrap();

    // Firma fatta con un altro segreto (centralino che si finge telefono).
    let falso = Invito::nuovo(cert.impronta).unwrap();
    let r = Collegamento::accetta(&cert, &invito, &offerta, &falso.mac(&fp), locale, now);
    assert!(matches!(r, Err(PhoneError::Rifiutato(_))));

    // Firma giusta ma offerta con l'impronta cambiata.
    let mac = invito.mac(&fp);
    let altra = {
        let (_t, o, _p) = telefono(now);
        o
    };
    let r = Collegamento::accetta(&cert, &invito, &altra, &mac, locale, now);
    assert!(matches!(r, Err(PhoneError::Rifiutato(_))));

    // Certificato del tecnico diverso da quello scritto nell'invito.
    let altro_cert = Certificato::nuovo().unwrap();
    let r = Collegamento::accetta(&altro_cert, &invito, &offerta, &mac, locale, now);
    assert!(matches!(r, Err(PhoneError::Invito(_))));

    // Offerta enorme.
    let grande = format!("{offerta}{}", "a=x\r\n".repeat(10_000));
    let r = Collegamento::accetta(&cert, &invito, &grande, &mac, locale, now);
    assert!(matches!(r, Err(PhoneError::Sdp(_))));

    // Tutto giusto: accettato.
    assert!(Collegamento::accetta(&cert, &invito, &offerta, &mac, locale, now).is_ok());
}
