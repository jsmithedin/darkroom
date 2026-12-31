//! Values a browser carries for us, signed so that it cannot change them.

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
use chrono::{DateTime, TimeDelta, Utc};
use hmac::{Hmac, KeyInit, Mac};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::Sha256;

use crate::error::{AppError, Result};

#[derive(Serialize, Deserialize)]
struct Sealed<T> {
    expires: i64,
    value: T,
}

/// Signs `value` until `lifetime` is over. `purpose` keeps a value made for one place from being
/// accepted in another.
pub fn seal<T: Serialize>(
    key: &[u8],
    purpose: &str,
    value: &T,
    lifetime: TimeDelta,
) -> Result<String> {
    let expires = (Utc::now() + lifetime).timestamp();
    let json = serde_json::to_vec(&Sealed { expires, value }).map_err(AppError::internal)?;
    let payload = URL_SAFE_NO_PAD.encode(json);
    let signature = mac(key, purpose, &payload).map_err(AppError::internal)?.finalize();
    Ok(format!("{payload}.{}", URL_SAFE_NO_PAD.encode(signature.into_bytes())))
}

/// The value, if we signed it for `purpose` and it has not expired.
#[must_use]
pub fn open<T: DeserializeOwned>(key: &[u8], purpose: &str, sealed: &str) -> Option<T> {
    open_at(key, purpose, sealed, Utc::now())
}

fn open_at<T: DeserializeOwned>(
    key: &[u8],
    purpose: &str,
    sealed: &str,
    now: DateTime<Utc>,
) -> Option<T> {
    let (payload, signature) = sealed.split_once('.')?;
    let signature = URL_SAFE_NO_PAD.decode(signature).ok()?;
    mac(key, purpose, payload).ok()?.verify_slice(&signature).ok()?;
    let sealed: Sealed<T> = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(payload).ok()?).ok()?;
    (sealed.expires > now.timestamp()).then_some(sealed.value)
}

fn mac(
    key: &[u8],
    purpose: &str,
    payload: &str,
) -> std::result::Result<Hmac<Sha256>, hmac::digest::InvalidLength> {
    let mut mac = Hmac::<Sha256>::new_from_slice(key)?;
    mac.update(purpose.as_bytes());
    mac.update(b"\0");
    mac.update(payload.as_bytes());
    Ok(mac)
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUR: TimeDelta = TimeDelta::hours(1);

    fn sealed() -> String {
        seal(b"key", "login", &"hello", HOUR).unwrap()
    }

    #[test]
    fn opens_what_it_sealed_until_it_expires() {
        let open_in = |minutes| {
            let then = Utc::now() + TimeDelta::minutes(minutes);
            open_at::<String>(b"key", "login", &sealed(), then)
        };
        assert_eq!(open_in(0).as_deref(), Some("hello"));
        assert_eq!(open_in(59).as_deref(), Some("hello"));
        assert_eq!(open_in(61), None);
    }

    #[test]
    fn refuses_anything_else() {
        let good = sealed();
        let (payload, signature) = good.split_once('.').unwrap();
        let other = seal(b"key", "login", &"other", HOUR).unwrap();
        let forged = format!("{}.{signature}", other.split_once('.').unwrap().0);
        for bad in ["", ".", payload, &format!("{payload}."), &forged, "é.é"] {
            assert_eq!(open::<String>(b"key", "login", bad), None, "{bad}");
        }
        assert_eq!(open::<String>(b"other key", "login", &good), None);
        assert_eq!(open::<String>(b"key", "consent", &good), None);
        assert_eq!(open::<u32>(b"key", "login", &good), None);
    }
}
