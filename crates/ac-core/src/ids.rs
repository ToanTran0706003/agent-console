use chrono::{SecondsFormat, Utc};
use uuid::Uuid;

/// A new time-ordered id: uuid v7, hyphenated, lowercase.
pub fn new_id() -> String {
    Uuid::now_v7().to_string()
}

/// A session credential from 32 bytes of operating-system randomness.
pub fn secret_token() -> String {
    use std::fmt::Write as _;

    let mut bytes = [0u8; 32];
    #[cfg(windows)]
    {
        #[link(name = "bcryptprimitives", kind = "raw-dylib")]
        extern "system" {
            fn ProcessPrng(data: *mut u8, len: usize) -> i32;
        }
        // SAFETY: bytes is writable for exactly the supplied length.
        let ok = unsafe { ProcessPrng(bytes.as_mut_ptr(), bytes.len()) };
        assert_ne!(ok, 0, "ProcessPrng failed");
    }
    #[cfg(not(windows))]
    {
        use std::io::Read as _;
        std::fs::File::open("/dev/urandom")
            .and_then(|mut rng| rng.read_exact(&mut bytes))
            .expect("read OS randomness");
    }
    let mut token = String::with_capacity(64);
    for byte in bytes {
        write!(token, "{byte:02x}").expect("writing to a String cannot fail");
    }
    token
}

/// The current time as RFC 3339 in UTC, seconds precision, `Z` suffix.
pub fn now_rfc3339() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    // S-DB-4
    #[test]
    fn secret_token_is_64_hex_chars_and_unique() {
        let first = secret_token();
        let second = secret_token();
        for token in [&first, &second] {
            assert_eq!(token.len(), 64);
            assert!(token.bytes().all(|byte| byte.is_ascii_hexdigit()));
        }
        assert!(first != second, "generated tokens must differ");
    }

    #[test]
    fn ids_are_unique_and_time_ordered() {
        let a = new_id();
        std::thread::sleep(std::time::Duration::from_millis(2));
        let b = new_id();
        assert_ne!(a, b);
        assert_eq!(a.len(), 36);
        assert!(a < b, "uuid v7 must sort by creation time");
    }
    #[test]
    fn now_is_rfc3339_utc() {
        let t = now_rfc3339();
        assert!(t.ends_with('Z'), "{t}");
        assert!(chrono::DateTime::parse_from_rfc3339(&t).is_ok());
    }
}
