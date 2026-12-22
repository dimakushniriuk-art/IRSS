//! Fuzzing dei formati firmati e dei messaggi del centralino.
#![no_main]

use libfuzzer_sys::fuzz_target;

fuzz_target!(|data: &[u8]| {
    let _ = irss_proto::Certificate::from_bytes(data);
    let _ = irss_proto::TrustAnchor::from_bytes(data);
    let _ = irss_proto::RevocationList::from_bytes(data);
    let _ = irss_proto::SignedDecision::from_bytes(data);
    let _ = irss_proto::SealedLog::from_bytes(data);
    let _ = irss_proto::ApiRequest::from_bytes(data);
    let _ = irss_proto::ApiResponse::from_bytes(data);
    if let Ok(text) = std::str::from_utf8(data) {
        let _ = irss_proto::SignedQr::parse(text);
    }
});
