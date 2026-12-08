//! S-IMG-3: a picture shown in a chat is read through the core only when it is a real image file the session may show:
//! inside the session's folder, inside the app's pasted-images folder, or a file the session's own transcript names.

use std::fs;
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use serde::Serialize;
use ts_rs::TS;

use crate::agents::b64::b64_encode;
use crate::agents::event::AgentEvent;
use crate::error::ErrorCode;
use crate::{CoreError, Result};

/// The largest picture a chat shows.
pub const MAX_CHAT_IMAGE: u64 = 20 * 1024 * 1024;
/// The app's folder for pasted pictures, inside the data folder.
pub const PASTED_DIR: &str = "pasted";

const SHOWN: [&str; 4] = ["image/png", "image/jpeg", "image/gif", "image/webp"];

#[derive(Debug, Clone, PartialEq, Eq, Serialize, TS)]
#[ts(export)]
pub struct ChatImage {
    pub mime: String,
    /// The file's bytes in base64.
    pub data: String,
    #[ts(type = "number")]
    pub size: u64,
}

fn refused(path: &Path, why: &str) -> CoreError {
    CoreError::coded(
        ErrorCode::ImageRefused,
        format!("the picture cannot be shown ({why}): {}", path.display()),
    )
}

/// The picture kinds a chat shows, read from the first bytes (never the name): png, jpeg, gif and webp. Svg can carry
/// script, so it is never one of them.
pub(crate) fn chat_mime(head: &[u8]) -> Option<&'static str> {
    crate::files::image_mime(head, "").filter(|mime| SHOWN.contains(mime))
}

fn is_link(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_type().is_symlink() || metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

/// Opens the canonical path without following a link that was swapped in since it was checked (as
/// `background::open_regular` does). ponytail: a parent folder swapped for a junction between `canonicalize` and this
/// open is not caught; check the handle's final path if that ever matters.
fn open_regular(path: &Path) -> Result<fs::File> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x0020_0000); // FILE_FLAG_OPEN_REPARSE_POINT
    }
    let file = options.open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() || is_link(&metadata) {
        return Err(refused(path, "not a regular file"));
    }
    Ok(file)
}

/// A path off the local disks (`\\server\share\…`, `\\?\UNC\…`, `\\.\…`) that does not lie, as written, under a session
/// folder that is itself off the local disks (WSL, `\\wsl.localhost\…`). Touching such a path can send the user's Windows
/// sign-in to the host it names, so `read` refuses it before any file-system call.
fn network_refused(path: &Path, roots: &[PathBuf]) -> bool {
    use crate::open::local_disk_path;
    !local_disk_path(path)
        && !roots
            .iter()
            .any(|root| !local_disk_path(root) && path.starts_with(root))
}

/// Reads `path` when it passes every S-IMG-3 rule. `roots` are folders whose files may be shown, `named` the files the
/// session's transcript names; both are compared after `canonicalize`, so `..` or a link in a parent cannot lead outside.
pub(crate) fn read(path: &Path, roots: &[PathBuf], named: &[PathBuf]) -> Result<ChatImage> {
    if !path.is_absolute() || path.components().any(|c| c == Component::ParentDir) {
        return Err(refused(path, "not a plain absolute path"));
    }
    if network_refused(path, roots) {
        return Err(refused(path, "a network path outside the session"));
    }
    let metadata = match fs::symlink_metadata(path) {
        Ok(metadata) => metadata,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // "Gone" only for a path the session could show; anything else stays a plain refusal.
            let could =
                roots.iter().any(|root| path.starts_with(root)) || named.iter().any(|n| n == path);
            return Err(if could {
                CoreError::coded(
                    ErrorCode::ImageMissing,
                    format!("the picture is gone: {}", path.display()),
                )
            } else {
                refused(path, "outside the session")
            });
        }
        Err(e) => return Err(e.into()),
    };
    if !metadata.is_file() || is_link(&metadata) {
        return Err(refused(path, "not a regular file"));
    }
    let at = fs::canonicalize(path)?;
    let inside = roots
        .iter()
        .filter_map(|root| fs::canonicalize(root).ok())
        .any(|root| at.starts_with(root));
    // A relative name would resolve against the app's folder, not the session's, so only absolute ones count; a network
    // name is never touched either.
    let listed = named
        .iter()
        .filter(|n| n.is_absolute() && !network_refused(n, roots))
        .filter_map(|n| fs::canonicalize(n).ok())
        .any(|n| n == at);
    if !inside && !listed {
        return Err(refused(path, "outside the session"));
    }
    let file = open_regular(&at)?;
    let mut bytes = Vec::new();
    file.take(MAX_CHAT_IMAGE + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > MAX_CHAT_IMAGE {
        return Err(refused(path, "larger than 20 MB"));
    }
    let mime =
        chat_mime(&bytes).ok_or_else(|| refused(path, "not a png, jpeg, gif or webp picture"))?;
    Ok(ChatImage {
        mime: mime.into(),
        data: b64_encode(&bytes),
        size: bytes.len() as u64,
    })
}

/// Files the session's transcript names: its messages' attachments and the `file_path` of its `Read` tool calls. Only
/// rows that mention `file_name` are parsed (the database narrows the search).
fn transcript_names(db: &crate::db::Db, session_id: &str, file_name: &str) -> Result<Vec<PathBuf>> {
    let conn = db.conn();
    let mut stmt = conn.prepare(
        "SELECT CAST(event_json AS BLOB) FROM transcript WHERE session_id = ?1 AND instr(event_json, ?2) > 0",
    )?;
    let rows = stmt.query_map(rusqlite::params![session_id, file_name], |r| {
        r.get::<_, Vec<u8>>(0)
    })?;
    let mut named = Vec::new();
    for row in rows {
        match AgentEvent::decode_stored(&row?) {
            AgentEvent::UserMessage { attachments, .. } => {
                named.extend(attachments.into_iter().map(PathBuf::from))
            }
            AgentEvent::ToolStarted { name, input, .. } if name == "Read" => {
                if let Some(path) = input["file_path"].as_str() {
                    named.push(PathBuf::from(path));
                }
            }
            _ => {}
        }
    }
    Ok(named)
}

impl crate::Core {
    /// S-IMG-3: a picture the session `session_id` may show.
    pub fn chat_image(&self, session_id: &str, path: &str) -> Result<ChatImage> {
        let session = self.sessions.get(session_id)?;
        let path = Path::new(path);
        let mut roots = vec![self.data_dir.join(PASTED_DIR), PathBuf::from(&session.cwd)];
        roots.extend(session.worktree.map(|w| PathBuf::from(w.path)));
        let named = match path.file_name().and_then(|n| n.to_str()) {
            Some(name) => transcript_names(&self.db, session_id, name)?,
            None => Vec::new(),
        };
        read(path, &roots, &named)
    }

    /// S-IMG-4: opens the picture in its default app, only when the session may show it (S-IMG-3).
    pub fn chat_image_open(&self, session_id: &str, path: &str) -> Result<()> {
        self.chat_image(session_id, path)?;
        crate::open::open_file(Path::new(path))
    }

    /// S-IMG-4: shows the picture selected in its folder, only when the session may show it (S-IMG-3).
    pub fn chat_image_reveal(&self, session_id: &str, path: &str) -> Result<()> {
        self.chat_image(session_id, path)?;
        crate::open::reveal_file(Path::new(path))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{AddMode, AddProjectInput, CreateSessionInput};

    const PNG: &[u8] =
        b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\x06\0\0\0\x1f\x15\xc4\x89";

    fn write(path: &Path, bytes: &[u8]) -> PathBuf {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, bytes).unwrap();
        path.to_path_buf()
    }

    fn code(error: CoreError) -> ErrorCode {
        match error {
            CoreError::Coded { code, .. } => code,
            other => panic!("not coded: {other:?}"),
        }
    }

    struct Rig {
        core: crate::Core,
        session: crate::model::Session,
        outside: PathBuf,
        _repo: crate::testing::TestRepo,
        _data: crate::testing::TestDir,
        _other: crate::testing::TestDir,
    }

    fn rig() -> Rig {
        let data = crate::testing::temp_dir();
        let other = crate::testing::temp_dir();
        let core = crate::Core::open(data.path(), crate::events::RecordingSink::new()).unwrap();
        let repo = crate::testing::TestRepo::new();
        let project = core
            .projects
            .add(AddProjectInput {
                path: repo.path.to_string_lossy().into(),
                mode: AddMode::Repo,
            })
            .unwrap()
            .remove(0);
        let session = core
            .sessions
            .create(CreateSessionInput {
                project_id: project.id,
                ..Default::default()
            })
            .unwrap();
        Rig {
            core,
            session,
            outside: other.path().to_path_buf(),
            _repo: repo,
            _data: data,
            _other: other,
        }
    }

    fn shown(r: &Rig, path: &Path) -> Result<ChatImage> {
        r.core.chat_image(&r.session.id, &path.to_string_lossy())
    }

    // S-IMG-3
    #[test]
    fn worktree_image_allowed() {
        let r = rig();
        let file = write(&Path::new(&r.session.cwd).join("shots").join("a.png"), PNG);
        let image = shown(&r, &file).unwrap();
        assert_eq!(image.mime, "image/png");
        assert_eq!(image.size, PNG.len() as u64);
        assert_eq!(image.data, b64_encode(PNG));
    }

    // S-IMG-3
    #[test]
    fn pasted_image_allowed() {
        let r = rig();
        let file = write(&r.core.data_dir.join(PASTED_DIR).join("p.png"), PNG);
        assert!(shown(&r, &file).is_ok());
    }

    // S-IMG-3
    #[test]
    fn transcript_attachment_allowed() {
        let r = rig();
        let file = write(&r.outside.join("att.png"), PNG);
        assert_eq!(code(shown(&r, &file).unwrap_err()), ErrorCode::ImageRefused);
        r.core
            .sessions
            .append_event(
                &r.session.id,
                AgentEvent::UserMessage {
                    text: "look".into(),
                    attachments: vec![file.to_string_lossy().into()],
                    steered: false,
                },
            )
            .unwrap();
        assert!(shown(&r, &file).is_ok());
    }

    // S-IMG-3
    #[test]
    fn read_tool_path_allowed() {
        let r = rig();
        let file = write(&r.outside.join("read.png"), PNG);
        let other = write(&r.outside.join("write.png"), PNG);
        for (name, path) in [("Read", &file), ("Write", &other)] {
            r.core
                .sessions
                .append_event(
                    &r.session.id,
                    AgentEvent::ToolStarted {
                        id: name.into(),
                        name: name.into(),
                        input: serde_json::json!({"file_path": path.to_string_lossy()}),
                    },
                )
                .unwrap();
        }
        assert!(shown(&r, &file).is_ok());
        assert_eq!(
            code(shown(&r, &other).unwrap_err()),
            ErrorCode::ImageRefused
        );
    }

    // S-IMG-3
    #[test]
    fn other_path_refused() {
        let r = rig();
        let file = write(&r.outside.join("secret.png"), PNG);
        assert_eq!(code(shown(&r, &file).unwrap_err()), ErrorCode::ImageRefused);
        let sneaky = Path::new(&r.session.cwd).join("..").join("secret.png");
        assert_eq!(
            code(shown(&r, &sneaky).unwrap_err()),
            ErrorCode::ImageRefused
        );
        assert_eq!(
            code(shown(&r, Path::new("a.png")).unwrap_err()),
            ErrorCode::ImageRefused
        );
        let gone = r.outside.join("gone.png");
        assert_eq!(code(shown(&r, &gone).unwrap_err()), ErrorCode::ImageRefused);
        let missing = Path::new(&r.session.cwd).join("gone.png");
        assert_eq!(
            code(shown(&r, &missing).unwrap_err()),
            ErrorCode::ImageMissing
        );
    }

    // S-IMG-3: touching `\\host\share` can send the user's Windows sign-in to that host, so a network path is refused
    // before any file-system call, even one the transcript names.
    #[cfg(windows)]
    #[test]
    fn network_path_refused() {
        let roots = [PathBuf::from(r"C:\w")];
        for (path, is_named) in [
            (r"\\termplex-test.invalid\share\a.png", true),
            (r"\\?\UNC\termplex-test.invalid\share\a.png", true),
            (r"\\.\termplex-test\a.png", false),
        ] {
            let path = Path::new(path);
            let named = if is_named {
                vec![path.to_path_buf()]
            } else {
                Vec::new()
            };
            let result = read(path, &roots, &named);
            assert!(
                matches!(
                    result,
                    Err(CoreError::Coded {
                        code: ErrorCode::ImageRefused,
                        ..
                    })
                ),
                "{}: {result:?}",
                path.display()
            );
        }
    }

    // S-IMG-3: a WSL session folder is a network path; pictures under it stay readable, nothing else on that host does.
    #[cfg(windows)]
    #[test]
    fn network_session_folder_allowed() {
        let wsl = [
            PathBuf::from(r"C:\w"),
            PathBuf::from(r"\\wsl.localhost\Ubuntu\home\u\r"),
        ];
        let refused = |path: &str| network_refused(Path::new(path), &wsl);
        assert!(!refused(r"\\wsl.localhost\Ubuntu\home\u\r\a.png"));
        assert!(refused(r"\\wsl.localhost\Ubuntu\home\u\rx\a.png"));
        assert!(refused(r"\\wsl.localhost\Ubuntu\home\u\other\a.png"));
        assert!(refused(r"\\host\share\a.png"));
        assert!(!refused(r"C:\elsewhere\a.png"));
        assert!(!refused(r"\\?\C:\w\a.png"));
    }

    // S-IMG-3
    #[test]
    fn svg_refused() {
        let r = rig();
        let svg = b"<svg xmlns='http://www.w3.org/2000/svg'><script>1</script></svg>";
        let file = write(&Path::new(&r.session.cwd).join("x.svg"), svg);
        assert_eq!(code(shown(&r, &file).unwrap_err()), ErrorCode::ImageRefused);
    }

    // S-IMG-3
    #[test]
    fn renamed_text_refused() {
        let r = rig();
        let file = write(
            &Path::new(&r.session.cwd).join("notes.png"),
            b"just text pretending",
        );
        assert_eq!(code(shown(&r, &file).unwrap_err()), ErrorCode::ImageRefused);
    }

    // S-IMG-3 (a junction: making a file symlink needs rights a standard account lacks)
    #[cfg(windows)]
    #[test]
    fn symlink_refused() {
        let r = rig();
        write(&r.outside.join("c.png"), PNG);
        let link = Path::new(&r.session.cwd).join("link");
        let status = crate::proc::cmd("cmd.exe")
            .args(["/c", "mklink", "/J"])
            .arg(&link)
            .arg(&r.outside)
            .status()
            .unwrap();
        assert!(status.success());
        assert_eq!(
            code(shown(&r, &link.join("c.png")).unwrap_err()),
            ErrorCode::ImageRefused
        );
        assert_eq!(code(shown(&r, &link).unwrap_err()), ErrorCode::ImageRefused);
        fs::remove_dir(&link).unwrap();
    }

    // S-IMG-3
    #[test]
    fn too_large_refused() {
        let r = rig();
        let file = write(&Path::new(&r.session.cwd).join("big.png"), PNG);
        let handle = fs::OpenOptions::new().write(true).open(&file).unwrap();
        crate::testing::extend_sparse(&handle, MAX_CHAT_IMAGE + 1).unwrap();
        drop(handle);
        assert_eq!(code(shown(&r, &file).unwrap_err()), ErrorCode::ImageRefused);
    }

    // S-IMG-4: open and reveal pass the same allow-list before anything is started.
    #[test]
    fn open_file_refuses_outside_allow_list() {
        let r = rig();
        let file = write(&r.outside.join("elsewhere.png"), PNG);
        let path = file.to_string_lossy();
        assert_eq!(
            code(r.core.chat_image_open(&r.session.id, &path).unwrap_err()),
            ErrorCode::ImageRefused
        );
        assert_eq!(
            code(r.core.chat_image_reveal(&r.session.id, &path).unwrap_err()),
            ErrorCode::ImageRefused
        );
        let text = write(&Path::new(&r.session.cwd).join("notes.png"), b"text");
        assert_eq!(
            code(
                r.core
                    .chat_image_open(&r.session.id, &text.to_string_lossy())
                    .unwrap_err()
            ),
            ErrorCode::ImageRefused
        );
    }

    // S-IMG-3
    #[test]
    fn other_sessions_attachment_refused() {
        let r = rig();
        let file = write(&r.outside.join("theirs.png"), PNG);
        let other = r
            .core
            .sessions
            .create(CreateSessionInput {
                project_id: r.session.project_id.clone(),
                ..Default::default()
            })
            .unwrap();
        r.core
            .sessions
            .append_event(
                &other.id,
                AgentEvent::UserMessage {
                    text: "mine".into(),
                    attachments: vec![file.to_string_lossy().into()],
                    steered: false,
                },
            )
            .unwrap();
        assert!(r
            .core
            .chat_image(&other.id, &file.to_string_lossy())
            .is_ok());
        assert_eq!(code(shown(&r, &file).unwrap_err()), ErrorCode::ImageRefused);
    }

    // S-IMG-1
    #[test]
    fn chat_mime_reads_content_not_name() {
        assert_eq!(chat_mime(PNG), Some("image/png"));
        assert_eq!(chat_mime(b"\xff\xd8\xff\xe0rest"), Some("image/jpeg"));
        assert_eq!(chat_mime(b"GIF89a......"), Some("image/gif"));
        assert_eq!(chat_mime(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(chat_mime(b"<svg></svg>"), None);
        assert_eq!(chat_mime(b"hello"), None);
    }
}
