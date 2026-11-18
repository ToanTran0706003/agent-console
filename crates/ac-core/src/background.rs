use crate::{model::Settings, settings::SettingsService};
use serde::{Deserialize, Serialize};
use std::{
    fs,
    io::{Read, Write},
    path::{Path, PathBuf},
    sync::{Arc, PoisonError},
};
use ts_rs::TS;

mod sniff;
pub use sniff::{inspect, ImageInfo};

pub const MAX_STATIC_BYTES: u32 = 20 * 1024 * 1024;
pub const MAX_ANIMATED_BYTES: u32 = 40 * 1024 * 1024;
pub const MAX_STATIC_PIXELS: u32 = 8_294_400;
pub const MAX_ANIMATED_PIXELS: u32 = 2_073_600;
pub const MAX_SIDE: u32 = 7680;

const SOURCE_NAME_FORMAT_AND_SEPARATORS: &[char] = &[
    '\u{202a}', '\u{202b}', '\u{202c}', '\u{202d}', '\u{202e}', '\u{2066}', '\u{2067}', '\u{2068}',
    '\u{2069}', '\u{200e}', '\u{200f}', '\u{061c}', '\u{200b}', '\u{200c}', '\u{200d}', '\u{2060}',
    '\u{feff}', '\u{2028}', '\u{2029}',
];

pub(crate) fn invalid_source_name_char(c: char) -> bool {
    c.is_control() || SOURCE_NAME_FORMAT_AND_SEPARATORS.contains(&c)
}

pub fn is_background_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("bg-") else {
        return false;
    };
    let Some((uuid, ext)) = rest.split_once('.') else {
        return false;
    };
    uuid.len() == 36
        && uuid.bytes().enumerate().all(|(index, byte)| {
            if matches!(index, 8 | 13 | 18 | 23) {
                byte == b'-'
            } else {
                byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte)
            }
        })
        && matches!(ext, "png" | "jpg" | "gif" | "webp" | "avif")
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, TS)]
#[serde(rename_all = "snake_case")]
#[ts(export)]
pub enum BackgroundErrorKind {
    Invalid,
    NotFound,
    Unsupported,
    Corrupt,
    TooBig,
    TooManyPixels,
    Io,
    Save,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS, thiserror::Error)]
#[error("{message}")]
#[ts(export)]
pub struct BackgroundError {
    pub kind: BackgroundErrorKind,
    pub message: String,
    pub limit: Option<u32>,
    pub actual: Option<u32>,
    pub width: Option<u32>,
    pub height: Option<u32>,
}

type Result<T> = std::result::Result<T, BackgroundError>;

impl BackgroundError {
    fn new(kind: BackgroundErrorKind, message: impl ToString) -> Self {
        Self {
            kind,
            message: message.to_string(),
            limit: None,
            actual: None,
            width: None,
            height: None,
        }
    }
    fn io(error: std::io::Error) -> Self {
        Self::new(BackgroundErrorKind::Io, error)
    }
    fn save(error: crate::CoreError) -> Self {
        Self::new(BackgroundErrorKind::Save, error)
    }
    fn too_big(cap: u32, actual: u64) -> Self {
        Self {
            limit: Some(cap),
            actual: Some(actual.min(u64::from(u32::MAX)) as u32),
            ..Self::new(
                BackgroundErrorKind::TooBig,
                format!("background is {actual} bytes; limit is {cap} bytes"),
            )
        }
    }
}

/// Core-only payload; BG-R3 adds HTTP headers without exposing filesystem paths.
#[derive(Debug)]
pub struct ServedBackground {
    pub bytes: Vec<u8>,
    pub mime: &'static str,
}

pub struct BackgroundService {
    data_dir: PathBuf,
    settings: Arc<SettingsService>,
}

impl BackgroundService {
    pub fn new(data_dir: PathBuf, settings: Arc<SettingsService>) -> Self {
        Self { data_dir, settings }
    }

    pub fn import(&self, path: &Path) -> Result<Settings> {
        self.import_with_reader(path, |path| {
            read_bounded(open_regular(path, true)?, MAX_ANIMATED_BYTES)
        })
    }

    fn import_with_reader(
        &self,
        path: &Path,
        read_source: impl FnOnce(&Path) -> Result<Vec<u8>>,
    ) -> Result<Settings> {
        // Bound source buffers across per-command service instances without blocking serve/clear.
        let _import = self
            .settings
            .background_import_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if !path.is_absolute() {
            return Err(BackgroundError::new(
                BackgroundErrorKind::Invalid,
                "background path must be absolute",
            ));
        }
        let data = read_source(path)?;
        let info = inspect(&data)?;
        let _lock = self
            .settings
            .background_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut settings = self.settings.get().map_err(BackgroundError::save)?;
        let old = settings.background.file.clone();
        let folder = self.folder(true)?;
        let name = format!("bg-{}.{}", crate::ids::new_id(), info.ext);
        let final_path = folder.join(&name);
        let temp_path = folder.join(format!("{name}.tmp"));
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temp_path)
            .map_err(BackgroundError::io)?;
        let write = (|| {
            file.write_all(&data)?;
            file.sync_all()?;
            drop(file);
            fs::rename(&temp_path, &final_path)
        })();
        if let Err(error) = write {
            let _ = fs::remove_file(&temp_path);
            return Err(BackgroundError::io(error));
        }
        let block = &mut settings.background;
        block.file = name;
        block.source_name = path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .chars()
            .filter(|c| !invalid_source_name_char(*c))
            .take(120)
            .collect();
        block.animated = info.animated;
        block.width = info.width;
        block.height = info.height;
        block.bytes = data.len() as u32;
        let saved = self.settings.save_background(settings.background);
        match saved {
            Ok(saved) => {
                if is_background_name(&old) {
                    let _ = fs::remove_file(folder.join(old));
                }
                Ok(saved)
            }
            Err(error) => {
                let _ = fs::remove_file(final_path);
                Err(BackgroundError::save(error))
            }
        }
    }

    pub fn clear(&self) -> Result<Settings> {
        let _lock = self
            .settings
            .background_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let mut settings = self.settings.get().map_err(BackgroundError::save)?;
        let old = settings.background.file.clone();
        let block = &mut settings.background;
        block.file.clear();
        block.source_name.clear();
        block.animated = false;
        block.width = 0;
        block.height = 0;
        block.bytes = 0;
        // Save first: a failed save must keep the previous wallpaper usable.
        let saved = self
            .settings
            .save_background(settings.background)
            .map_err(BackgroundError::save)?;
        let folder = match self.folder(false) {
            Ok(folder) => folder,
            Err(error) => {
                tracing::warn!("could not delete cleared background: {error}");
                return Ok(saved);
            }
        };
        if folder.present && is_background_name(&old) {
            let _ = fs::remove_file(folder.join(old));
        }
        Ok(saved)
    }

    pub fn serve(&self, name: &str) -> Result<ServedBackground> {
        let _lock = self
            .settings
            .background_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let current = self
            .settings
            .get()
            .map_err(BackgroundError::save)?
            .background;
        if !is_background_name(name) || name != current.file {
            return Err(BackgroundError::new(
                BackgroundErrorKind::NotFound,
                "background is not current",
            ));
        }
        let folder = self.folder(false)?;
        if !folder.present {
            return Err(BackgroundError::new(
                BackgroundErrorKind::NotFound,
                "background folder is missing",
            ));
        }
        // Only stored, validated state contributes a path component.
        let file = open_regular(&folder.join(&current.file), false)?;
        let cap = if current.animated {
            MAX_ANIMATED_BYTES
        } else {
            MAX_STATIC_BYTES
        };
        let bytes = read_bounded(file, cap)?;
        let mime = match current.file.rsplit('.').next() {
            Some("png") => "image/png",
            Some("jpg") => "image/jpeg",
            Some("gif") => "image/gif",
            Some("webp") => "image/webp",
            Some("avif") => "image/avif",
            _ => unreachable!(),
        };
        Ok(ServedBackground { bytes, mime })
    }

    pub fn sweep(&self) -> Result<()> {
        let _lock = self
            .settings
            .background_lock
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let folder = self.folder(false)?;
        if !folder.present {
            return Ok(());
        }
        let entries = match fs::read_dir(&folder) {
            Ok(entries) => entries,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
            Err(e) => return Err(BackgroundError::io(e)),
        };
        let current = self
            .settings
            .get()
            .map_err(BackgroundError::save)?
            .background
            .file;
        for entry in entries {
            let result: Result<()> = (|| {
                let entry = entry.map_err(BackgroundError::io)?;
                let metadata = fs::symlink_metadata(entry.path()).map_err(BackgroundError::io)?;
                // Never recurse, and never open a reparse point (including junctions).
                if metadata.is_file()
                    && !is_link(&metadata)
                    && !(is_background_name(&current)
                        && entry.file_name() == std::ffi::OsStr::new(&current))
                {
                    fs::remove_file(entry.path()).map_err(BackgroundError::io)?;
                }
                Ok(())
            })();
            if let Err(error) = result {
                tracing::warn!("could not sweep background entry: {error}");
            }
        }
        Ok(())
    }

    fn folder(&self, create: bool) -> Result<BackgroundFolder> {
        let folder = self.data_dir.join("background");
        if create {
            fs::create_dir_all(&self.data_dir).map_err(BackgroundError::io)?;
            match fs::create_dir(&folder) {
                Ok(()) => (),
                Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => (),
                Err(e) => return Err(BackgroundError::io(e)),
            }
        }
        let missing = match fs::symlink_metadata(&folder) {
            Ok(m) if m.is_dir() && !is_link(&m) => false,
            Err(e) if !create && e.kind() == std::io::ErrorKind::NotFound => true,
            Err(e) => return Err(BackgroundError::io(e)),
            Ok(_) => {
                return Err(BackgroundError::new(
                    BackgroundErrorKind::Io,
                    "background folder is not a regular directory",
                ))
            }
        };
        let mut result = BackgroundFolder {
            path: folder,
            _handle: None,
            present: !missing,
        };
        // Pin the directory against rename/replacement during this operation. Opening the
        // reparse point itself closes the gap between symlink_metadata and opening it.
        #[cfg(windows)]
        if !missing {
            use std::os::windows::fs::OpenOptionsExt;
            let handle = fs::OpenOptions::new()
                .read(true)
                .custom_flags(0x02200000) // BACKUP_SEMANTICS | OPEN_REPARSE_POINT
                .share_mode(0x3) // read/write sharing, deliberately no delete sharing
                .open(&result.path)
                .map_err(BackgroundError::io)?;
            let metadata = handle.metadata().map_err(BackgroundError::io)?;
            if !metadata.is_dir() || is_link(&metadata) {
                return Err(BackgroundError::new(
                    BackgroundErrorKind::Io,
                    "background folder is a reparse point",
                ));
            }
            result._handle = Some(handle);
        }
        #[cfg(not(windows))]
        let _ = missing;
        Ok(result)
    }
}

struct BackgroundFolder {
    path: PathBuf,
    _handle: Option<fs::File>,
    present: bool,
}
impl std::ops::Deref for BackgroundFolder {
    type Target = Path;
    fn deref(&self) -> &Path {
        &self.path
    }
}
impl AsRef<Path> for BackgroundFolder {
    fn as_ref(&self) -> &Path {
        &self.path
    }
}

pub fn sweep(data_dir: &Path, settings: Arc<SettingsService>) -> Result<()> {
    BackgroundService::new(data_dir.to_path_buf(), settings).sweep()
}

fn is_link(metadata: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        metadata.file_attributes() & 0x400 != 0
    }
    #[cfg(not(windows))]
    {
        metadata.file_type().is_symlink()
    }
}

fn open_regular(path: &Path, source: bool) -> Result<fs::File> {
    let metadata = fs::symlink_metadata(path).map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound {
            BackgroundError::new(BackgroundErrorKind::NotFound, e)
        } else {
            BackgroundError::io(e)
        }
    })?;
    // Sources may be Cloud Files placeholders; stored files must never be reparse points.
    if !metadata.is_file() || metadata.file_type().is_symlink() || (!source && is_link(&metadata)) {
        return Err(BackgroundError::new(
            BackgroundErrorKind::NotFound,
            "background is not a regular file",
        ));
    }
    if metadata.len() == 0 {
        return Err(BackgroundError::new(
            BackgroundErrorKind::Corrupt,
            "background is empty",
        ));
    }
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(windows)]
    {
        use std::os::windows::fs::OpenOptionsExt;
        options.custom_flags(0x00200000);
    } // FILE_FLAG_OPEN_REPARSE_POINT
    let file = options.open(path).map_err(BackgroundError::io)?;
    let metadata = file.metadata().map_err(BackgroundError::io)?;
    if !metadata.is_file()
        || if source {
            source_is_link(&file, &metadata)?
        } else {
            is_link(&metadata)
        }
    {
        return Err(BackgroundError::new(
            BackgroundErrorKind::NotFound,
            "background is not a regular file",
        ));
    }
    Ok(file)
}

fn source_is_link(file: &fs::File, metadata: &fs::Metadata) -> Result<bool> {
    if metadata.file_type().is_symlink() {
        return Ok(true);
    }
    #[cfg(windows)]
    if is_link(metadata) {
        use std::{ffi::c_void, os::windows::io::AsRawHandle};
        #[repr(C)]
        struct AttributeTagInfo {
            attributes: u32,
            reparse_tag: u32,
        }
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetFileInformationByHandleEx(
                file: *mut c_void,
                class: i32,
                info: *mut c_void,
                size: u32,
            ) -> i32;
        }
        let mut info = AttributeTagInfo {
            attributes: 0,
            reparse_tag: 0,
        };
        // SAFETY: the handle is live and info has the layout and size of
        // FILE_ATTRIBUTE_TAG_INFO (FileAttributeTagInfo = 9).
        let ok = unsafe {
            GetFileInformationByHandleEx(
                file.as_raw_handle(),
                9,
                (&mut info as *mut AttributeTagInfo).cast(),
                std::mem::size_of::<AttributeTagInfo>() as u32,
            )
        };
        if ok == 0 {
            return Err(BackgroundError::io(std::io::Error::last_os_error()));
        }
        return Ok(info.reparse_tag & 0x20000000 != 0); // name-surrogate bit
    }
    #[cfg(not(windows))]
    let _ = file;
    Ok(false)
}

fn read_bounded(file: fs::File, cap: u32) -> Result<Vec<u8>> {
    let size = file.metadata().map_err(BackgroundError::io)?.len();
    if size == 0 {
        return Err(BackgroundError::new(
            BackgroundErrorKind::Corrupt,
            "background is empty",
        ));
    }
    if size > u64::from(cap) {
        return Err(BackgroundError::too_big(cap, size));
    }
    let mut data = Vec::new();
    file.take(u64::from(cap) + 1)
        .read_to_end(&mut data)
        .map_err(BackgroundError::io)?;
    if data.len() > cap as usize {
        return Err(BackgroundError::too_big(cap, data.len() as u64));
    }
    Ok(data)
}

#[cfg(test)]
mod tests;
