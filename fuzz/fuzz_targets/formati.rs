//! Fuzzing dei formati firmati e dei messaggi del centralino.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = ters_proto::Certificate::from_bytes(data);
    let _ = ters_proto::TrustAnchor::from_bytes(data);
    let _ = ters_proto::RevocationList::from_bytes(data);
    let _ = ters_proto::SignedDecision::from_bytes(data);
    let _ = ters_proto::SealedLog::from_bytes(data);
    let _ = ters_proto::ApiRequest::from_bytes(data);
    let _ = ters_proto::ApiResponse::from_bytes(data);
    if let Ok(text) = std::str::from_utf8(data) {
        let _ = ters_proto::SignedQr::parse(text);
    }
});
