//! Ed25519 signature verification for repository indexes.
pub fn verify(pubkey: &[u8; 32], msg: &[u8], sig: &[u8]) -> bool {
    let Ok(k) = ed25519_dalek::VerifyingKey::from_bytes(pubkey) else { return false };
    let Ok(s) = ed25519_dalek::Signature::from_slice(sig) else { return false };
    k.verify_strict(msg, &s).is_ok()
}

pub fn hex_decode(s: &str) -> Option<alloc::vec::Vec<u8>> {
    let s = s.trim();
    if s.len() % 2 != 0 { return None; }
    (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).ok()).collect()
}
