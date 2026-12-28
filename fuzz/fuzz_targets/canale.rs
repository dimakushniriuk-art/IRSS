//! Fuzzing di chat, file e input sul canale.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = ters_industry_chat::ChatWire::from_bytes(data);
    let _ = ters_industry_files::FileMsg::from_bytes(data);
    let _ = ters_industry_input::InputEvent::from_bytes(data);
});
