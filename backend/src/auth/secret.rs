//! Random credentials, of which only the hash is stored.

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use sha2::{Digest, Sha256};

/// 256 random bits that are safe in a URL, a cookie and a header.
#[must_use]
pub fn random() -> String {
    URL_SAFE_NO_PAD.encode(rand::random::<[u8; 32]>())
}

/// The hash a credential is looked up by. It needs no salt: the input is already random.
#[must_use]
pub fn hash(raw: &str) -> String {
    use std::fmt::Write;
    Sha256::digest(raw).iter().fold(String::with_capacity(64), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    })
}

/// Compares two secrets without the time taken saying how much of one was right.
#[must_use]
pub fn same(a: &str, b: &str) -> bool {
    Sha256::digest(a) == Sha256::digest(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_match_the_ones_already_stored() {
        // Python: hashlib.sha256(b"drk_example").hexdigest()
        let stored = "4e0facffb42eff1a9088888198d5507b818507c04cdca8ce382930595ff198e5";
        assert_eq!(hash("drk_example"), stored);
    }

    #[test]
    fn only_the_same_secret_is_the_same() {
        assert!(same("abc", "abc"));
        assert!(!same("abc", "abd") && !same("abc", "") && !same("", "abc"));
    }

    #[test]
    fn random_values_are_long_and_different() {
        let (a, b) = (random(), random());
        assert_eq!((a.len(), b.len()), (43, 43));
        assert_ne!(a, b);
    }
}
