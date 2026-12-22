//! Fuzzing di chat, file e input sul canale.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = irss_chat::ChatWire::from_bytes(data);
    let _ = irss_files::FileMsg::from_bytes(data);
    let _ = irss_input::InputEvent::from_bytes(data);
});
