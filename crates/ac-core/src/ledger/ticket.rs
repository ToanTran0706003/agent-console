use crate::error::ErrorCode;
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
    Regex::new(pattern).map(|_| ()).map_err(|e| {
        CoreError::coded(
            ErrorCode::InvalidTicketPattern,
            format!("Invalid ticket pattern: {e}"),
        )
    })
}

pub fn validate_ledger_path(root: &Path, rel: &str) -> Result<PathBuf> {
    let invalid = || {
        CoreError::coded(
            ErrorCode::LedgerPathOutsideProject,
            "Ledger path must stay inside the project folder",
        )
    };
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
    let root = std::fs::canonicalize(root)?;
    let mut resolved = root.clone();
    let parent = path.parent().ok_or_else(invalid)?;
    let name = path.file_name().ok_or_else(invalid)?;
    // Resolve existing ancestors before allowing missing directories. Checking
    // each prefix also catches a junction followed by `..` or a missing child.
    for component in parent.components() {
        match component {
            Component::Normal(name) => {
                resolved.push(name);
                match std::fs::canonicalize(&resolved) {
                    Ok(real) => resolved = real,
                    Err(error) if error.kind() == std::io::ErrorKind::NotFound => {
                        // A dangling link cannot safely be treated as a new directory.
                        if std::fs::symlink_metadata(&resolved).is_ok() {
                            return Err(invalid());
                        }
                    }
                    Err(error) => return Err(error.into()),
                }
            }
            Component::ParentDir => {
                resolved.pop();
            }
            Component::CurDir => {}
            Component::Prefix(_) | Component::RootDir => return Err(invalid()),
        }
        if !resolved.starts_with(&root) {
            return Err(invalid());
        }
    }
    resolved.push(name);
    Ok(resolved)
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
