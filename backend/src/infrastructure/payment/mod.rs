//! Payment gateway adapters (T-09) and constant-time HMAC helpers (FR-052).

pub mod fake;
pub mod stripe;
pub mod vnpay;

use hmac::{Hmac, Mac};
use sha2::{Sha256, Sha512};

pub fn hmac_sha256_hex(secret: &[u8], data: &[u8]) -> String {
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(secret).expect("HMAC accepts keys of any length");
    mac.update(data);
    hex::encode(mac.finalize().into_bytes())
}

/// Constant-time comparison via `Mac::verify_slice`.
pub fn verify_hmac_sha256_hex(secret: &[u8], data: &[u8], signature_hex: &str) -> bool {
    let Ok(signature) = hex::decode(signature_hex.trim()) else {
        return false;
    };
    let mut mac = <Hmac<Sha256> as Mac>::new_from_slice(secret).expect("HMAC accepts keys of any length");
    mac.update(data);
    mac.verify_slice(&signature).is_ok()
}

pub fn hmac_sha512_hex(secret: &[u8], data: &[u8]) -> String {
    let mut mac = <Hmac<Sha512> as Mac>::new_from_slice(secret).expect("HMAC accepts keys of any length");
    mac.update(data);
    hex::encode(mac.finalize().into_bytes())
}

pub fn verify_hmac_sha512_hex(secret: &[u8], data: &[u8], signature_hex: &str) -> bool {
    let Ok(signature) = hex::decode(signature_hex.trim()) else {
        return false;
    };
    let mut mac = <Hmac<Sha512> as Mac>::new_from_slice(secret).expect("HMAC accepts keys of any length");
    mac.update(data);
    mac.verify_slice(&signature).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hmac_sha256_known_vector() {
        // RFC 4231 test case 2.
        let sig = hmac_sha256_hex(b"Jefe", b"what do ya want for nothing?");
        assert_eq!(sig, "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843");
        assert!(verify_hmac_sha256_hex(b"Jefe", b"what do ya want for nothing?", &sig));
        assert!(verify_hmac_sha256_hex(b"Jefe", b"what do ya want for nothing?", &sig.to_uppercase()));
        assert!(!verify_hmac_sha256_hex(b"Jefe", b"tampered", &sig));
        assert!(!verify_hmac_sha256_hex(b"Jefe", b"x", "not-hex"));
    }

    #[test]
    fn hmac_sha512_round_trip() {
        let sig = hmac_sha512_hex(b"secret", b"data");
        assert_eq!(sig.len(), 128);
        assert!(verify_hmac_sha512_hex(b"secret", b"data", &sig));
        assert!(!verify_hmac_sha512_hex(b"other", b"data", &sig));
    }
}
