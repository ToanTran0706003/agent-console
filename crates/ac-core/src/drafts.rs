use std::path::{Component, Path, PathBuf};

use rusqlite::{params, OptionalExtension};

use crate::model::{ComposerDraft, DraftKind};
use crate::{Core, CoreError, Result};

const MAX_SESSION_DRAFT_LENGTH: usize = 200_000;

impl DraftKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::Session => "session",
            Self::Db => "db",
        }
    }
}

impl Core {
    pub fn draft_get(&self, kind: DraftKind, session_id: &str) -> Result<Option<ComposerDraft>> {
        let row = self.db.conn().query_row(
            "SELECT text, attachments, revision FROM composer_drafts WHERE kind = ?1 AND session_id = ?2",
            params![kind.as_str(), session_id],
            |r| Ok((r.get(0)?, r.get::<_, String>(1)?, r.get(2)?)),
        ).optional()?;
        row.map(|(text, files, revision)| {
            let attachments = serde_json::from_str(&files).map_err(|error| {
                CoreError::Db(rusqlite::Error::FromSqlConversionFailure(
                    1,
                    rusqlite::types::Type::Text,
                    Box::new(error),
                ))
            })?;
            Ok(ComposerDraft {
                kind,
                session_id: session_id.to_owned(),
                text,
                attachments,
                revision,
            })
        })
        .transpose()
    }

    pub fn draft_put(&self, mut draft: ComposerDraft) -> Result<ComposerDraft> {
        if draft.kind == DraftKind::Session && draft.text.len() > MAX_SESSION_DRAFT_LENGTH {
            let mut units = 0;
            if let Some((end, _)) = draft.text.char_indices().find(|&(_, ch)| {
                units += ch.len_utf16();
                units > MAX_SESSION_DRAFT_LENGTH
            }) {
                draft.text.truncate(end);
            }
        }
        let attachments = serde_json::to_string(&draft.attachments)
            .map_err(|error| CoreError::Invalid(error.to_string()))?;
        let updated = self.db.conn().execute(
            "INSERT INTO composer_drafts (kind, session_id, text, attachments, revision)
             VALUES (?1, ?2, ?3, ?4, ?5)
             ON CONFLICT(kind, session_id) DO UPDATE SET
                 text = excluded.text, attachments = excluded.attachments, revision = excluded.revision
             WHERE composer_drafts.revision < excluded.revision
                OR (composer_drafts.revision = excluded.revision
                    AND composer_drafts.text = excluded.text
                    AND composer_drafts.attachments = excluded.attachments)",
            params![draft.kind.as_str(), draft.session_id, draft.text, attachments, draft.revision],
        )?;
        if updated == 0 {
            return Err(CoreError::Conflict(
                "The draft has a newer or different revision".into(),
            ));
        }
        Ok(draft)
    }

    pub fn draft_remove(&self, kind: DraftKind, session_id: &str, revision: u32) -> Result<()> {
        let mut conn = self.db.conn();
        let tx = conn.transaction()?;
        let removed = tx.execute(
            "DELETE FROM composer_drafts WHERE kind = ?1 AND session_id = ?2 AND revision = ?3",
            params![kind.as_str(), session_id, revision],
        )?;
        if removed == 0
            && tx.query_row(
                "SELECT EXISTS(SELECT 1 FROM composer_drafts WHERE kind = ?1 AND session_id = ?2)",
                params![kind.as_str(), session_id],
                |row| row.get::<_, bool>(0),
            )?
        {
            return Err(CoreError::Conflict(
                "The draft has a newer or different revision".into(),
            ));
        }
        tx.commit()?;
        Ok(())
    }

    pub fn draft_attachments_missing(
        &self,
        kind: DraftKind,
        session_id: &str,
    ) -> Result<Vec<String>> {
        let Some(draft) = self.draft_get(kind, session_id)? else {
            return Ok(vec![]);
        };
        let cwd = match kind {
            DraftKind::Session => Some(PathBuf::from(self.sessions.get(session_id)?.cwd)),
            DraftKind::Db => None,
        };
        Ok(missing_attachments(
            draft.attachments,
            cwd.as_deref(),
            |path| path.symlink_metadata().is_ok(),
        ))
    }
}

fn missing_attachments(
    attachments: Vec<String>,
    cwd: Option<&Path>,
    readable: impl Fn(&Path) -> bool,
) -> Vec<String> {
    attachments
        .into_iter()
        .filter(|attachment| {
            if is_windows_namespace(attachment) {
                return true;
            }
            let path = Path::new(attachment);
            let resolved = if path.is_absolute() {
                path.to_path_buf()
            } else if matches!(
                path.components().next(),
                Some(Component::Normal(_) | Component::CurDir | Component::ParentDir)
            ) {
                let Some(cwd) = cwd else { return true };
                cwd.join(path)
            } else {
                return true;
            };
            // Reject UNC and Windows namespaces before reaching the filesystem.
            !resolved.is_absolute()
                || is_windows_namespace(&resolved.to_string_lossy())
                || !readable(&resolved)
        })
        .collect()
}

fn is_windows_namespace(path: &str) -> bool {
    matches!(path.as_bytes(), [b'/' | b'\\', b'/' | b'\\', ..])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn m33_draft_attachment_probe_skips_unc_and_device_paths() {
        let cwd = std::env::temp_dir();
        let expected = cwd.join("local.txt");
        let blocked = [
            r"\\server\share\remote.txt",
            r"\\?\C:\file.txt",
            r"\\.\C:\file.txt",
        ];
        let attachments = blocked
            .into_iter()
            .chain(["local.txt"])
            .map(String::from)
            .collect();
        let missing = missing_attachments(attachments, Some(&cwd), |path| {
            assert_eq!(
                path, expected,
                "only a selected local path reaches the filesystem"
            );
            true
        });
        assert_eq!(missing, blocked);
    }
}
