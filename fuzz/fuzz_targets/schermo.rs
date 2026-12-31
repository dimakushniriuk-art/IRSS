//! Fuzzing dei messaggi di schermo.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let mut dec = ters_industry_screen::Decoder::new();
    let _ = dec.apply(data);
});
