use std::path::{Component, Path, PathBuf};

use regex::Regex;

use crate::{CoreError, Result};

pub fn detect_ticket(
    pattern: &str,
    title: &str,
    branch: &str,
    first_message: Option<&str>,
) -> Option<String> {
    let regex = Regex::new(pattern).ok()?;
    [Some(title), Some(branch), first_message]
        .into_iter()
        .flatten()
        .find_map(|text| regex.find(text).map(|m| m.as_str().to_owned()))
}

pub fn validate_ticket_pattern(pattern: &str) -> Result<()> {
    Regex::new(pattern)
        .map(|_| ())
        .map_err(|e| CoreError::Invalid(format!("Invalid ticket pattern: {e}")))
}

pub fn validate_ledger_path(root: &Path, rel: &str) -> Result<PathBuf> {
    let invalid = || CoreError::Invalid("Ledger path must stay inside the project folder".into());
    let path = Path::new(rel);
    // Recognise Windows roots even when the core is tested on another OS.
    if path.is_absolute() || rel.starts_with(['/', '\\']) || rel.as_bytes().get(1) == Some(&b':') {
        return Err(invalid());
    }
    let mut depth = 0usize;
    for component in path.components() {
        match component {
            Component::Prefix(_) | Component::RootDir => return Err(invalid()),
            Component::ParentDir => depth = depth.checked_sub(1).ok_or_else(invalid)?,
            Component::Normal(_) => depth += 1,
            Component::CurDir => {}
        }
    }
    Ok(std::path::absolute(root)?.join(path))
}

#[cfg(test)]
mod tests {
    use super::*;

    // S-LG-2
    #[test]
    fn detects_in_title_first() {
        assert_eq!(
            detect_ticket(r"TICKET-\d+", "TICKET-12 rounding", "me/TICKET-99-x", None),
            Some("TICKET-12".into())
        );
    }

    // S-LG-2
    #[test]
    fn falls_back_to_branch_then_first_message() {
        assert_eq!(
            detect_ticket(r"TICKET-\d+", "triton", "me/ticket-7-x", None),
            None
        );
        assert_eq!(
            detect_ticket(r"(?i)TICKET-\d+", "triton", "me/ticket-7-x", None),
            Some("ticket-7".into())
        );
        assert_eq!(
            detect_ticket(
                r"TICKET-\d+",
                "triton",
                "me/triton",
                Some("please fix TICKET-3 today")
            ),
            Some("TICKET-3".into())
        );
    }

    #[test]
    fn invalid_pattern_detects_nothing() {
        assert_eq!(detect_ticket(r"TICKET-(\d+", "TICKET-1", "b", None), None);
    }
}
