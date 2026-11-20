use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{Error, ErrorKind, Read, Write};
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

use super::model::{AttachmentKind, MeetingAttachment};
use crate::agents::Attachment;
use crate::git::diff::ensure_inside;
use crate::ids::new_id;
use crate::model::FileRead;
use crate::{files, CoreError, Result};

pub const MAX_PER_MESSAGE: usize = 16;
pub const MAX_FILE_BYTES: u64 = 10 * 1024 * 1024;
pub const MAX_TOTAL_BYTES: u64 = 32 * 1024 * 1024;
pub const MAX_IMAGE_BYTES: u64 = 5 * 1024 * 1024;
pub const INLINE_TEXT_BYTES: usize = 16 * 1024;

static EVIDENCE_IO: Mutex<()> = Mutex::new(());

pub fn meeting_dir(data_dir: &Path, meeting_id: &str) -> PathBuf {
    data_dir.join("meetings").join(meeting_id)
}

pub fn evidence_dir(data_dir: &Path, meeting_id: &str) -> PathBuf {
    meeting_dir(data_dir, meeting_id).join("evidence")
}

pub fn staged_dir(data_dir: &Path, meeting_id: &str) -> PathBuf {
    meeting_dir(data_dir, meeting_id).join("staged")
}

fn invalid(message: &str) -> CoreError {
    CoreError::Invalid(message.into())
}

fn reserved(name: &str) -> bool {
    let stem = name
        .split('.')
        .next()
        .unwrap_or("")
        .trim_end()
        .to_ascii_uppercase();
    matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || stem
        .strip_prefix("COM")
        .or_else(|| stem.strip_prefix("LPT"))
        .is_some_and(|n| {
            matches!(
                n,
                "1" | "2" | "3" | "4" | "5" | "6" | "7" | "8" | "9" | "¹" | "²" | "³"
            )
        })
}

pub fn safe_name(original: &str) -> String {
    let cleaned: String = original
        .chars()
        .map(|ch| {
            if ch.is_control() || r#"<>:"/\|?*"#.contains(ch) {
                '_'
            } else {
                ch
            }
        })
        .collect();
    let cleaned = cleaned.trim_end_matches(['.', ' ']);
    if cleaned.is_empty() {
        return "file".into();
    }
    let (stem, extension) = cleaned
        .rfind('.')
        .filter(|&dot| dot > 0 && cleaned[dot + 1..].chars().count() <= 16)
        .map_or((cleaned, ""), |dot| cleaned.split_at(dot));
    let mut name: String = stem.chars().take(100 - extension.chars().count()).collect();
    name.truncate(name.trim_end_matches(['.', ' ']).len());
    name.push_str(extension);
    if reserved(&name) {
        if name.chars().count() == 100 {
            name = name.chars().take(99).collect();
        }
        name.insert(0, '_');
    }
    name
}

fn valid_meeting_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 64
        && !reserved(id)
        && id
            .bytes()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, b'-' | b'_'))
}

#[cfg(windows)]
fn fixed_drive(path: &Path, allow_verbatim: bool) -> Result<PathBuf> {
    use std::path::Prefix;
    use windows_sys::Win32::Storage::FileSystem::GetDriveTypeW;

    let mut parts = path.components();
    let drive = match parts.next() {
        Some(Component::Prefix(prefix)) => match prefix.kind() {
            Prefix::Disk(letter) => letter,
            Prefix::VerbatimDisk(letter) if allow_verbatim => letter,
            _ => return Err(invalid("path must be on a local fixed drive")),
        },
        _ => return Err(invalid("path must be on a local fixed drive")),
    };
    if parts.next() != Some(Component::RootDir) || parts.clone().any(|part| {
        !matches!(part, Component::Normal(name) if !name.to_string_lossy().contains(':'))
    }) {
        return Err(invalid("invalid absolute path"));
    }
    let root = format!("{}:\\", char::from(drive));
    let wide: Vec<_> = root.encode_utf16().chain([0]).collect();
    // DRIVE_FIXED = 3.
    if unsafe { GetDriveTypeW(wide.as_ptr()) } != 3 {
        return Err(invalid("path must be on a local fixed drive"));
    }
    let mut plain = PathBuf::from(root);
    plain.extend(parts);
    Ok(plain)
}

#[cfg(not(windows))]
fn fixed_drive(path: &Path, _allow_verbatim: bool) -> Result<PathBuf> {
    if !path.is_absolute() || path.components().any(|p| p == Component::ParentDir) {
        return Err(invalid("path must be absolute"));
    }
    Ok(path.to_owned())
}

pub fn local_repo_path(path: &Path, data_dir: &Path) -> Result<PathBuf> {
    let repo = fixed_drive(&fixed_drive(path, false)?.canonicalize()?, true)?;
    let mut nearest = data_dir;
    let data = loop {
        match nearest.canonicalize() {
            Ok(resolved) => {
                let remaining = data_dir
                    .strip_prefix(nearest)
                    .map_err(|_| invalid("invalid application data path"))?;
                if remaining
                    .components()
                    .any(|part| !matches!(part, Component::Normal(_)))
                {
                    return Err(invalid("invalid application data path"));
                }
                break fixed_drive(&resolved, true)?.join(remaining);
            }
            Err(e) if e.kind() == ErrorKind::NotFound => {
                nearest = nearest
                    .parent()
                    .filter(|p| !p.as_os_str().is_empty())
                    .ok_or(e)?;
            }
            Err(e) => return Err(e.into()),
        }
    };
    if !repo.is_dir() || data.starts_with(&repo) {
        return Err(invalid(
            "repository must be a folder outside the application data boundary",
        ));
    }
    Ok(repo)
}

fn reparse(metadata: &Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        use windows_sys::Win32::Storage::FileSystem::FILE_ATTRIBUTE_REPARSE_POINT;
        metadata.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT != 0
    }
    #[cfg(not(windows))]
    metadata.file_type().is_symlink()
}

fn pin_dir(path: &Path) -> Result<File> {
    #[cfg(windows)]
    let handle = {
        use std::os::windows::fs::OpenOptionsExt;
        use windows_sys::Win32::Storage::FileSystem::{
            FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT, FILE_READ_ATTRIBUTES,
            FILE_SHARE_READ, FILE_SHARE_WRITE,
        };
        // Keep the directory in place until the caller finishes working in it.
        OpenOptions::new()
            .access_mode(FILE_READ_ATTRIBUTES)
            .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
            .custom_flags(FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT)
            .open(path)?
    };
    #[cfg(not(windows))]
    let handle = {
        if reparse(&path.symlink_metadata()?) {
            return Err(invalid("expected an ordinary directory"));
        }
        File::open(path)?
    };
    let metadata = handle.metadata()?;
    if reparse(&metadata) || !metadata.is_dir() {
        return Err(invalid("expected an ordinary directory"));
    }
    Ok(handle)
}

fn mkdir_and_pin(path: &Path) -> Result<File> {
    match fs::create_dir(path) {
        Ok(()) => {}
        Err(err) if err.kind() == ErrorKind::AlreadyExists => {}
        Err(err) => return Err(err.into()),
    }
    pin_dir(path)
}

fn optional_file(path: &Path) -> Result<Option<Metadata>> {
    match path.symlink_metadata() {
        Ok(meta) if meta.is_file() && !reparse(&meta) => Ok(Some(meta)),
        Ok(_) => Err(invalid("expected an ordinary evidence file")),
        Err(err) if err.kind() == ErrorKind::NotFound => Ok(None),
        Err(err) => Err(err.into()),
    }
}

fn remove_if_exists(path: &Path) -> std::io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(()),
        result => result,
    }
}

fn try_every_operation(
    operations: impl Iterator<Item = std::io::Result<()>>,
) -> std::io::Result<()> {
    let mut first_error = None;
    for result in operations {
        if let Err(error) = result {
            first_error.get_or_insert(error);
        }
    }
    first_error.map_or(Ok(()), Err)
}

pub(super) fn cleanup_error(
    original: CoreError,
    cleanup: std::result::Result<(), impl std::fmt::Display>,
) -> CoreError {
    match cleanup {
        Ok(()) => original,
        Err(error) => CoreError::Io(Error::other(format!(
            "{original}. Evidence cleanup failed: {error}"
        ))),
    }
}

pub fn stage(
    data_dir: &Path,
    meeting_id: &str,
    sources: &[String],
) -> Result<Vec<MeetingAttachment>> {
    if !valid_meeting_id(meeting_id) || sources.len() > MAX_PER_MESSAGE {
        return Err(invalid("invalid meeting id or too many attachments"));
    }
    if sources.is_empty() {
        return Ok(Vec::new());
    }
    let mut total_left = MAX_TOTAL_BYTES;
    let mut copies = Vec::with_capacity(sources.len());
    for source in sources {
        let path = Path::new(source);
        let actual = fixed_drive(&fixed_drive(path, false)?.canonicalize()?, true)?;
        let file = File::open(&actual)?;
        let meta = file.metadata()?;
        fixed_drive(&opened_path(&file, actual)?, true)?;
        let kind = if Attachment::image_media_type(path).is_some() {
            AttachmentKind::Image
        } else {
            AttachmentKind::Text
        };
        let file_limit = if kind == AttachmentKind::Image {
            MAX_IMAGE_BYTES
        } else {
            MAX_FILE_BYTES
        };
        let limit = file_limit.min(total_left);
        if !meta.is_file() || meta.len() > limit {
            return Err(invalid("meeting attachment size limit exceeded"));
        }
        let mut bytes = Vec::new();
        file.take(limit + 1).read_to_end(&mut bytes)?;
        if bytes.len() as u64 > limit {
            return Err(invalid("meeting attachment size limit exceeded"));
        }
        if kind == AttachmentKind::Text && std::str::from_utf8(&bytes).is_err() {
            return Err(invalid("meeting attachment must be an image or UTF-8 text"));
        }
        total_left -= bytes.len() as u64;
        let name = safe_name(&path.file_name().unwrap_or_default().to_string_lossy());
        copies.push((name, kind, bytes));
    }

    let _serial = EVIDENCE_IO.lock().unwrap_or_else(|e| e.into_inner());
    let _data = pin_dir(data_dir)?;
    let _meetings = mkdir_and_pin(&data_dir.join("meetings"))?;
    let _meeting = mkdir_and_pin(&meeting_dir(data_dir, meeting_id))?;
    let staged = staged_dir(data_dir, meeting_id);
    let evidence = evidence_dir(data_dir, meeting_id);
    let _staged = mkdir_and_pin(&staged)?;
    let _evidence = mkdir_and_pin(&evidence)?;
    let mut written = Vec::with_capacity(copies.len());
    let result = (|| {
        let mut files = Vec::with_capacity(copies.len());
        for (original, kind, bytes) in copies {
            let id = new_id();
            let mut name = original.clone();
            loop {
                if optional_file(&evidence.join(&name))?.is_some() {
                    if name != original {
                        return Err(invalid("evidence name collision"));
                    }
                    name = safe_name(&format!("{id}-{original}"));
                    continue;
                }
                let path = staged.join(&name);
                match OpenOptions::new().write(true).create_new(true).open(&path) {
                    Ok(mut output) => {
                        written.push(path);
                        output.write_all(&bytes)?;
                        output.sync_all()?;
                        break;
                    }
                    Err(e) if e.kind() == ErrorKind::AlreadyExists && name == original => {
                        name = safe_name(&format!("{id}-{original}"));
                    }
                    Err(e) => return Err(e.into()),
                }
            }
            files.push(MeetingAttachment {
                id,
                name,
                kind,
                bytes: bytes.len() as u64,
                delivered: false,
            });
        }
        Ok(files)
    })();
    result.map_err(|error| {
        cleanup_error(
            error,
            try_every_operation(written.iter().map(|path| remove_if_exists(path))),
        )
    })
}

#[cfg(windows)]
fn move_without_replacing(from: &Path, to: &Path) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::MoveFileExW;
    let wide = |path: &Path| {
        path.as_os_str()
            .encode_wide()
            .chain([0])
            .collect::<Vec<_>>()
    };
    if unsafe { MoveFileExW(wide(from).as_ptr(), wide(to).as_ptr(), 0) } == 0 {
        Err(Error::last_os_error())
    } else {
        Ok(())
    }
}

#[cfg(not(windows))]
fn move_without_replacing(from: &Path, to: &Path) -> std::io::Result<()> {
    fs::hard_link(from, to)?;
    fs::remove_file(from).inspect_err(|_| {
        let _ = fs::remove_file(to);
    })
}

pub fn deliver(data_dir: &Path, meeting_id: &str, files: &[MeetingAttachment]) -> Result<()> {
    deliver_then(data_dir, meeting_id, files, || Ok(()))
}

pub(crate) fn deliver_then<T>(
    data_dir: &Path,
    meeting_id: &str,
    files: &[MeetingAttachment],
    commit: impl FnOnce() -> Result<T>,
) -> Result<T> {
    if !valid_meeting_id(meeting_id) {
        return Err(invalid("invalid meeting id"));
    }
    if files.is_empty() {
        return commit();
    }
    let _serial = EVIDENCE_IO.lock().unwrap_or_else(|e| e.into_inner());
    let _data = pin_dir(data_dir)?;
    let _meetings = pin_dir(&data_dir.join("meetings"))?;
    let _meeting = pin_dir(&meeting_dir(data_dir, meeting_id))?;
    let staged = staged_dir(data_dir, meeting_id);
    let evidence = evidence_dir(data_dir, meeting_id);
    let _staged = pin_dir(&staged)?;
    let _evidence = pin_dir(&evidence)?;
    let staged = staged.canonicalize()?;
    let evidence = evidence.canonicalize()?;
    let mut moved = Vec::with_capacity(files.len());
    let result = (|| {
        let mut pending = Vec::with_capacity(files.len());
        for file in files {
            if safe_name(&file.name) != file.name {
                return Err(invalid("invalid stored evidence filename"));
            }
            let from = staged.join(&file.name);
            let to = evidence.join(&file.name);
            match (optional_file(&from)?, optional_file(&to)?) {
                (Some(source), None) if source.len() == file.bytes => pending.push((from, to)),
                // An interrupted database commit may have already moved the staged copy.
                (None, Some(dest)) if dest.len() == file.bytes => moved.push((from, to)),
                _ => return Err(invalid("missing or conflicting evidence copy")),
            }
        }
        for (from, to) in pending {
            move_without_replacing(&from, &to)?;
            moved.push((from, to));
        }
        commit()
    })();
    result.map_err(|error| {
        cleanup_error(
            error,
            try_every_operation(
                moved
                    .iter()
                    .rev()
                    .map(|(from, to)| move_without_replacing(to, from)),
            ),
        )
    })
}

pub(super) fn discard_staged(
    data_dir: &Path,
    meeting_id: &str,
    files: &[MeetingAttachment],
) -> Result<()> {
    if files.is_empty() {
        return Ok(());
    }
    if !valid_meeting_id(meeting_id) || files.iter().any(|file| safe_name(&file.name) != file.name)
    {
        return Err(invalid("invalid staged evidence reference"));
    }
    let _serial = EVIDENCE_IO.lock().unwrap_or_else(|e| e.into_inner());
    let _data = pin_dir(data_dir)?;
    let _meetings = pin_dir(&data_dir.join("meetings"))?;
    let _meeting = pin_dir(&meeting_dir(data_dir, meeting_id))?;
    let staged = staged_dir(data_dir, meeting_id);
    let _staged = pin_dir(&staged)?;
    try_every_operation(
        files
            .iter()
            .map(|file| remove_if_exists(&staged.join(&file.name))),
    )?;
    Ok(())
}

#[cfg(windows)]
fn opened_path(file: &File, _canonical: PathBuf) -> Result<PathBuf> {
    use std::ffi::OsString;
    use std::os::windows::{ffi::OsStringExt, io::AsRawHandle};
    use windows_sys::Win32::Storage::FileSystem::GetFinalPathNameByHandleW;
    let mut wide = vec![0u16; 32768];
    let len = unsafe {
        GetFinalPathNameByHandleW(
            file.as_raw_handle(),
            wide.as_mut_ptr(),
            wide.len() as u32,
            0,
        )
    } as usize;
    if len == 0 || len >= wide.len() {
        return Err(Error::last_os_error().into());
    }
    Ok(OsString::from_wide(&wide[..len]).into())
}

#[cfg(not(windows))]
fn opened_path(_file: &File, canonical: PathBuf) -> Result<PathBuf> {
    Ok(canonical)
}

pub fn read_source(repo: &Path, evidence: &Path, path: &str) -> Result<FileRead> {
    if path.contains(':') || path.chars().any(char::is_control) {
        return Err(invalid("invalid citation path"));
    }
    let mut parts = Path::new(path).components();
    let is_evidence = matches!(
        parts.next(),
        Some(Component::Normal(name)) if name.eq_ignore_ascii_case("evidence")
    );
    let (root, relative) = if is_evidence {
        let Some(Component::Normal(name)) = parts.next() else {
            return Err(invalid("evidence citation must name a single file"));
        };
        if parts.next().is_some() {
            return Err(invalid("evidence citation must name a single file"));
        }
        let name = name
            .to_str()
            .ok_or_else(|| invalid("invalid evidence filename"))?;
        if safe_name(name) != name {
            return Err(invalid("invalid evidence filename"));
        }
        (evidence, name)
    } else {
        (repo, path)
    };
    let _serial = is_evidence.then(|| EVIDENCE_IO.lock().unwrap_or_else(|e| e.into_inner()));
    let root_handle = pin_dir(root)?;
    let canonical_root = opened_path(&root_handle, root.canonicalize()?)?;
    fixed_drive(&canonical_root, true)?;
    let candidate = ensure_inside(root, relative)
        .map_err(|_| invalid("citation must stay inside its folder"))?
        .canonicalize()?;
    if !candidate.starts_with(&canonical_root) || !candidate.is_file() {
        return Err(invalid("citation must name a file inside its folder"));
    }
    let file = File::open(&candidate)?;
    if !opened_path(&file, candidate)?.starts_with(&canonical_root) {
        return Err(invalid("opened citation is outside its folder"));
    }
    files::read_open_file(file, path)
}

pub fn sweep_orphans(data_dir: &Path, known_meeting_ids: &[String]) -> Result<u32> {
    let _serial = EVIDENCE_IO.lock().unwrap_or_else(|e| e.into_inner());
    let _data = pin_dir(data_dir)?;
    let root = data_dir.join("meetings");
    let _root = match pin_dir(&root) {
        Ok(handle) => handle,
        Err(CoreError::Io(e)) if e.kind() == ErrorKind::NotFound => return Ok(0),
        Err(e) => return Err(e),
    };
    let mut removed = 0;
    for entry in root.read_dir()? {
        let entry = entry?;
        let name = entry.file_name();
        let meta = entry.path().symlink_metadata()?;
        if name.to_str().is_some_and(|name| {
            valid_meeting_id(name)
                && !known_meeting_ids
                    .iter()
                    .any(|known| known.eq_ignore_ascii_case(name))
        }) && meta.is_dir()
            && !reparse(&meta)
        {
            fs::remove_dir_all(entry.path())?;
            removed += 1;
        }
    }
    Ok(removed)
}
