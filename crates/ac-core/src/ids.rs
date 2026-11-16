use chrono::{SecondsFormat, Utc};
use uuid::Uuid;

/// A new time-ordered id: uuid v7, hyphenated, lowercase.
pub fn new_id() -> String {
    Uuid::now_v7().to_string()
}

/// The current time as RFC 3339 in UTC, seconds precision, `Z` suffix.
pub fn now_rfc3339() -> String {
    Utc::now().to_rfc3339_opts(SecondsFormat::Secs, true)
}

#[cfg(test)]
mod tests {
    use super::*;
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
