use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

#[cfg(all(windows, test))]
use win::dib_to_png;
#[cfg(windows)]
pub(crate) use win::read_attachments;

#[cfg(windows)]
mod win {
    use super::{hdrop_paths, save_png, sweep};
    use std::path::PathBuf;
    use std::time::Duration;
    use std::{ptr::null, thread};
    use windows::core::w;
    use windows::Win32::Foundation::{HANDLE, HGLOBAL};
    use windows::Win32::Graphics::Imaging::{
        CLSID_WICImagingFactory, GUID_ContainerFormatPng, IWICImagingFactory,
        WICBitmapEncoderNoCache, WICDecodeMetadataCacheOnLoad,
    };
    use windows::Win32::System::Com::{
        CoCreateInstance, CoIncrementMTAUsage, CLSCTX_INPROC_SERVER, STREAM_SEEK_END,
        STREAM_SEEK_SET,
    };
    use windows::Win32::System::DataExchange::{
        CloseClipboard, GetClipboardData, IsClipboardFormatAvailable, OpenClipboard,
        RegisterClipboardFormatW,
    };
    use windows::Win32::System::Memory::{GlobalLock, GlobalSize, GlobalUnlock};
    use windows::Win32::System::Ole::{CF_DIB, CF_DIBV5, CF_HDROP};
    use windows::Win32::UI::Shell::SHCreateMemStream;

    const MAX_CLIPBOARD_BYTES: usize = 256 * 1024 * 1024;

    pub(crate) fn read_attachments(
        data_dir: impl FnOnce() -> Result<PathBuf, String>,
    ) -> Result<Vec<String>, String> {
        let png = match ClipboardData::read()? {
            ClipboardData::Empty => return Ok(Vec::new()),
            ClipboardData::Files(bytes) => {
                return hdrop_paths(&bytes)?.into_iter().map(path_for_ipc).collect();
            }
            ClipboardData::Png(bytes) => bytes,
            ClipboardData::Dib(bytes) => dib_to_png(&bytes)?,
        };
        let dir = data_dir()?.join("pasted");
        let path = save_png(&dir, &png)?;
        sweep(&dir, Duration::from_secs(7 * 24 * 60 * 60));
        Ok(vec![path_for_ipc(path)?])
    }

    fn path_for_ipc(path: PathBuf) -> Result<String, String> {
        path.into_os_string()
            .into_string()
            .map_err(|_| "clipboard path is not valid Unicode".into())
    }

    enum ClipboardData {
        Empty,
        Files(Vec<u8>),
        Png(Vec<u8>),
        Dib(Vec<u8>),
    }

    impl ClipboardData {
        fn read() -> Result<Self, String> {
            let clipboard = Clipboard::open()?;
            // SAFETY: the clipboard is open on this thread for the duration of these calls.
            unsafe {
                if IsClipboardFormatAvailable(CF_HDROP.0.into()).is_ok() {
                    return clipboard.copy(CF_HDROP.0.into()).map(Self::Files);
                }
                let png = RegisterClipboardFormatW(w!("PNG"));
                if png == 0 {
                    return Err("could not register clipboard PNG format".into());
                }
                if IsClipboardFormatAvailable(png).is_ok() {
                    return clipboard.copy(png).map(Self::Png);
                }
                // Windows also exposes these DIB formats when the source supplies CF_BITMAP.
                for format in [CF_DIBV5, CF_DIB] {
                    if IsClipboardFormatAvailable(format.0.into()).is_ok() {
                        return clipboard.copy(format.0.into()).map(Self::Dib);
                    }
                }
            }
            Ok(Self::Empty)
        }
    }

    struct Clipboard;

    impl Clipboard {
        fn open() -> Result<Self, String> {
            for attempt in 0..10 {
                // SAFETY: no window handle is needed for read-only clipboard access.
                if unsafe { OpenClipboard(None) }.is_ok() {
                    return Ok(Self);
                }
                if attempt < 9 {
                    thread::sleep(Duration::from_millis(20));
                }
            }
            Err("the clipboard is busy".into())
        }

        fn copy(&self, format: u32) -> Result<Vec<u8>, String> {
            // SAFETY: the clipboard is open and the caller requests a global-memory format.
            let HANDLE(handle) = unsafe { GetClipboardData(format) }
                .map_err(|_| "could not read clipboard data".to_owned())?;
            let handle = HGLOBAL(handle);
            // SAFETY: this is the clipboard-owned global memory block returned above.
            let size = unsafe { GlobalSize(handle) };
            if size == 0 {
                return Err("invalid clipboard data size".into());
            }
            if size > MAX_CLIPBOARD_BYTES {
                return Err("the clipboard data is too large".into());
            }
            // SAFETY: the clipboard is still open and the handle is valid until it closes.
            let ptr = unsafe { GlobalLock(handle) }.cast::<u8>();
            if ptr.is_null() {
                return Err("could not lock clipboard data".into());
            }
            let _lock = GlobalLockGuard(handle);
            // SAFETY: the non-null pointer is locked and size is bounded by GlobalSize.
            Ok(unsafe { std::slice::from_raw_parts(ptr, size) }.to_vec())
        }
    }

    impl Drop for Clipboard {
        fn drop(&mut self) {
            // SAFETY: this guard is created only after OpenClipboard succeeds.
            let _ = unsafe { CloseClipboard() };
        }
    }

    struct GlobalLockGuard(HGLOBAL);

    impl Drop for GlobalLockGuard {
        fn drop(&mut self) {
            // SAFETY: this guard is created only after GlobalLock succeeds.
            let _ = unsafe { GlobalUnlock(self.0) };
        }
    }

    /// Keeps the process-wide multithreaded COM apartment alive for WIC, from the first paste until the app exits.
    /// ponytail: never released. A per-call CoInitializeEx/CoUninitialize let a thread tear the MTA down while another
    /// thread still used it (STATUS_ACCESS_VIOLATION in the parallel test run).
    pub(super) fn ensure_mta() -> windows::core::Result<()> {
        static MTA: std::sync::OnceLock<windows::core::HRESULT> = std::sync::OnceLock::new();
        // SAFETY: CoIncrementMTAUsage has no preconditions; the cookie is deliberately never released.
        MTA.get_or_init(|| {
            unsafe { CoIncrementMTAUsage() }
                .map_or_else(|e| e.code(), |_| windows::core::HRESULT(0))
        })
        .ok()
    }

    pub(super) fn dib_to_png(dib: &[u8]) -> Result<Vec<u8>, String> {
        let bitmap = bitmap_stream_bytes(dib)?;
        encode_png(&bitmap).map_err(|_| "could not encode clipboard bitmap".into())
    }

    fn bitmap_stream_bytes(dib: &[u8]) -> Result<Vec<u8>, String> {
        const FILE_HEADER: u32 = 14;
        const MAX_CLIPBOARD_PIXELS: u64 = 100_000_000;
        const BI_RGB: u32 = 0;
        const BI_RLE8: u32 = 1;
        const BI_RLE4: u32 = 2;
        const BI_BITFIELDS: u32 = 3;
        const BI_ALPHABITFIELDS: u32 = 6;
        const PROFILE_LINKED: u32 = 0x4c49_4e4b;
        const PROFILE_EMBEDDED: u32 = 0x4d42_4544;
        const LCS_SRGB: u32 = 0x7352_4742;

        let invalid = || "invalid clipboard bitmap".to_owned();
        if dib.len() < 40 {
            return Err(invalid());
        }
        // The first 40 bytes are common to BITMAPINFOHEADER, BITMAPV4HEADER and BITMAPV5HEADER.
        let word = |at| u16::from_le_bytes(dib[at..at + 2].try_into().unwrap());
        let dword = |at| u32::from_le_bytes(dib[at..at + 4].try_into().unwrap());
        let header = dword(0);
        if !matches!(header, 40 | 52 | 56 | 108 | 124) || header as usize > dib.len() {
            return Err(invalid());
        }
        let (width, height) = (dword(4) as i32, dword(8) as i32);
        let (bits, compression) = (word(14), dword(16));
        if width <= 0 || height == 0 || height == i32::MIN || word(12) != 1 {
            return Err(invalid());
        }
        let width = width as u64;
        let rows = u64::from(height.unsigned_abs());
        let declared = u64::from(dword(20));
        let pixel_size = match (compression, bits) {
            (BI_RGB, 1 | 4 | 8 | 16 | 24 | 32) | (BI_BITFIELDS | BI_ALPHABITFIELDS, 16 | 32) => {
                let row_bits = width.checked_mul(u64::from(bits)).ok_or_else(invalid)?;
                let row = row_bits.div_ceil(32).checked_mul(4).ok_or_else(invalid)?;
                declared.max(row.checked_mul(rows).ok_or_else(invalid)?)
            }
            (BI_RLE8, 8) | (BI_RLE4, 4) if height > 0 && declared != 0 => declared,
            _ => return Err(invalid()),
        };
        if width.checked_mul(rows).ok_or_else(invalid)? > MAX_CLIPBOARD_PIXELS {
            return Err("the clipboard image is too large".into());
        }
        let colors = match dword(32) {
            0 if matches!(bits, 1 | 4 | 8) => 1 << bits,
            count => count,
        };
        let masks = match (header, compression) {
            (40, BI_BITFIELDS) => 12,
            (40, BI_ALPHABITFIELDS) => 16,
            _ => 0,
        };
        let palette_size = u64::from(colors).checked_mul(4).ok_or_else(invalid)?;
        let offset = u64::from(header)
            .checked_add(masks)
            .and_then(|offset| offset.checked_add(palette_size))
            .ok_or_else(invalid)?;
        let pixels_end = offset.checked_add(pixel_size).ok_or_else(invalid)?;
        if pixels_end > dib.len() as u64 {
            return Err(invalid());
        }
        let color_space = if header == 124 { dword(56) } else { 0 };
        let mut end = pixels_end;
        if matches!(color_space, PROFILE_LINKED | PROFILE_EMBEDDED) {
            let profile = u64::from(dword(112));
            let profile_end = profile
                .checked_add(u64::from(dword(116)))
                .ok_or_else(invalid)?;
            if profile < pixels_end || profile_end > dib.len() as u64 {
                return Err(invalid());
            }
            if color_space == PROFILE_EMBEDDED {
                end = profile_end;
            }
        }
        // Prefix the packed DIB with a BITMAPFILEHEADER so WIC can decode it as BMP.
        let file_size = u32::try_from(end)
            .map_err(|_| invalid())?
            .checked_add(FILE_HEADER)
            .ok_or_else(invalid)?;
        if file_size as usize > isize::MAX as usize {
            return Err(invalid());
        }
        let pixel_offset = u32::try_from(offset)
            .map_err(|_| invalid())?
            .checked_add(FILE_HEADER)
            .ok_or_else(invalid)?;
        let mut bmp = Vec::with_capacity(file_size as usize);
        bmp.extend_from_slice(b"BM");
        bmp.extend_from_slice(&file_size.to_le_bytes());
        bmp.extend_from_slice(&[0; 4]);
        bmp.extend_from_slice(&pixel_offset.to_le_bytes());
        bmp.extend_from_slice(&dib[..end as usize]);
        if color_space == PROFILE_LINKED {
            // A clipboard bitmap should not cause the decoder to open an external color profile.
            let start = FILE_HEADER as usize;
            bmp[start + 56..start + 60].copy_from_slice(&LCS_SRGB.to_le_bytes());
            bmp[start + 112..start + 120].fill(0);
        }
        Ok(bmp)
    }

    fn encode_png(bitmap: &[u8]) -> windows::core::Result<Vec<u8>> {
        ensure_mta()?;
        let error = || windows::core::Error::from_hresult(windows::Win32::Foundation::E_FAIL);
        // SAFETY: COM is initialized on this thread. Bitmap bytes fit the stream's u32 length
        // and all buffers and interfaces live for the calls that use them.
        unsafe {
            let factory: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let input = SHCreateMemStream(Some(bitmap)).ok_or_else(error)?;
            let decoder =
                factory.CreateDecoderFromStream(&input, null(), WICDecodeMetadataCacheOnLoad)?;
            let source = decoder.GetFrame(0)?;
            let output = SHCreateMemStream(None).ok_or_else(error)?;
            let encoder = factory.CreateEncoder(&GUID_ContainerFormatPng, null())?;
            encoder.Initialize(&output, WICBitmapEncoderNoCache)?;
            let mut frame = None;
            encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
            let frame = frame.ok_or_else(error)?;
            frame.Initialize(None)?;
            frame.WriteSource(&source, null())?;
            frame.Commit()?;
            encoder.Commit()?;

            let mut size = 0;
            output.Seek(0, STREAM_SEEK_END, Some(&mut size))?;
            let size = u32::try_from(size).map_err(|_| error())?;
            if size as usize > isize::MAX as usize {
                return Err(error());
            }
            let mut bytes = vec![0; size as usize];
            output.Seek(0, STREAM_SEEK_SET, None)?;
            let mut read = 0;
            output
                .Read(bytes.as_mut_ptr().cast(), size, Some(&mut read))
                .ok()?;
            if read != size {
                return Err(error());
            }
            Ok(bytes)
        }
    }
}

fn hdrop_paths(bytes: &[u8]) -> Result<Vec<PathBuf>, String> {
    const HEADER_SIZE: usize = 20;
    let invalid = || "invalid clipboard file list".to_owned();
    if bytes.len() < HEADER_SIZE {
        return Err(invalid());
    }
    let offset = u32::from_le_bytes(bytes[..4].try_into().unwrap()) as usize;
    let list = bytes
        .get(offset..)
        .filter(|_| offset >= HEADER_SIZE)
        .ok_or_else(invalid)?;
    let wide = bytes[16..20] != [0; 4];
    if wide {
        nul_paths(list.as_chunks::<2>().0, [0; 2], |path| {
            let units: Vec<_> = path.iter().copied().map(u16::from_le_bytes).collect();
            Ok(wide_path(&units))
        })
    } else {
        nul_paths(list, 0, ansi_path)
    }
}

fn nul_paths<T: PartialEq + Copy>(
    list: &[T],
    nul: T,
    path_from: impl Fn(&[T]) -> Result<PathBuf, String>,
) -> Result<Vec<PathBuf>, String> {
    const MAX_PATHS: usize = 4_096;
    const MAX_PATH_UNITS: usize = 1_048_576;
    if list.starts_with(&[nul, nul]) {
        return Ok(Vec::new());
    }
    let mut paths = Vec::new();
    let mut rest = list;
    let mut remaining = MAX_PATH_UNITS;
    let invalid = || "invalid clipboard file list".to_owned();
    loop {
        let allowed = if paths.len() == MAX_PATHS {
            0
        } else {
            remaining
        };
        // Look one unit past the path budget to allow the NUL at the boundary.
        let Some(end) = rest.iter().take(allowed + 1).position(|&unit| unit == nul) else {
            return Err(if rest.len() > allowed {
                "too many files on the clipboard".into()
            } else {
                invalid()
            });
        };
        if end == 0 {
            return if paths.is_empty() {
                Err(invalid())
            } else {
                Ok(paths)
            };
        }
        paths.push(path_from(&rest[..end])?);
        remaining -= end;
        rest = &rest[end + 1..];
    }
}

#[cfg(windows)]
fn wide_path(path: &[u16]) -> PathBuf {
    use std::os::windows::ffi::OsStringExt;
    std::ffi::OsString::from_wide(path).into()
}

#[cfg(not(windows))]
fn wide_path(path: &[u16]) -> PathBuf {
    String::from_utf16_lossy(path).into()
}

#[cfg(windows)]
fn ansi_path(path: &[u8]) -> Result<PathBuf, String> {
    use windows::Win32::Globalization::{MultiByteToWideChar, CP_ACP, MB_ERR_INVALID_CHARS};
    let invalid = || "invalid ANSI clipboard path".to_owned();
    i32::try_from(path.len()).map_err(|_| invalid())?;
    // SAFETY: the lengths fit Win32's signed counts and both slices remain live for the calls.
    unsafe {
        let count = MultiByteToWideChar(CP_ACP, MB_ERR_INVALID_CHARS, path, None);
        if count <= 0 {
            return Err(invalid());
        }
        let mut wide = vec![0; count as usize];
        if MultiByteToWideChar(CP_ACP, MB_ERR_INVALID_CHARS, path, Some(&mut wide)) != count {
            return Err(invalid());
        }
        Ok(wide_path(&wide))
    }
}

#[cfg(not(windows))]
fn ansi_path(path: &[u8]) -> Result<PathBuf, String> {
    Ok(PathBuf::from(String::from_utf8_lossy(path).into_owned()))
}

fn is_png(bytes: &[u8]) -> bool {
    bytes.starts_with(b"\x89PNG\r\n\x1a\n")
}

fn save_png(dir: &Path, bytes: &[u8]) -> Result<PathBuf, String> {
    use std::io::Write;

    if !is_png(bytes) {
        return Err("invalid clipboard PNG".into());
    }
    fs::create_dir_all(dir).map_err(|err| {
        tracing::warn!(error = %err, "could not create the pasted folder");
        "could not create the pasted folder".to_owned()
    })?;
    let path = dir.join(format!("{}.png", ac_core::ids::new_id()));
    let mut file = fs::File::create_new(&path).map_err(|err| {
        tracing::warn!(error = %err, "could not create the pasted image file");
        "could not save the pasted image".to_owned()
    })?;
    if let Err(err) = file.write_all(bytes) {
        tracing::warn!(error = %err, "could not write the pasted image file");
        drop(file);
        let _ = fs::remove_file(&path);
        return Err("could not save the pasted image".into());
    }
    Ok(path)
}

// ponytail: a time sweep, independent of the session lifetime.
fn sweep(dir: &Path, max_age: Duration) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let now = SystemTime::now();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("png"))
        {
            continue;
        }
        let Ok(metadata) = entry.metadata() else {
            continue;
        };
        if metadata.is_file()
            && metadata
                .modified()
                .is_ok_and(|time| now.duration_since(time).is_ok_and(|age| age > max_age))
        {
            let _ = fs::remove_file(path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dropfiles(wide: bool, list: &[u8]) -> Vec<u8> {
        let mut block = vec![0; 20];
        block[..4].copy_from_slice(&20u32.to_le_bytes());
        block[16] = u8::from(wide);
        block.extend_from_slice(list);
        block
    }

    // S-CH-4
    #[test]
    fn reads_wide_hdrop_paths_in_order() {
        let list = "C:\\Tài liệu\\ảnh.png\0D:\\Thư mục\0\0";
        let bytes: Vec<_> = list.encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert_eq!(
            hdrop_paths(&dropfiles(true, &bytes)).unwrap(),
            [
                PathBuf::from("C:\\Tài liệu\\ảnh.png"),
                PathBuf::from("D:\\Thư mục")
            ]
        );
    }

    // S-CH-4
    #[test]
    fn reads_ansi_hdrop_path() {
        let block = dropfiles(false, b"C:\\a b.txt\0\0");
        assert_eq!(hdrop_paths(&block).unwrap(), [PathBuf::from("C:\\a b.txt")]);
    }

    // S-CH-4
    #[test]
    fn bounds_hdrop_entry_count() {
        for wide in [true, false] {
            let entry: &[u8] = if wide { &[b'a', 0, 0, 0] } else { b"a\0" };
            let terminator = if wide { &[0, 0][..] } else { &[0][..] };
            let mut list = entry.repeat(4096);
            list.extend_from_slice(terminator);
            assert_eq!(hdrop_paths(&dropfiles(wide, &list)).unwrap().len(), 4096);

            list.truncate(list.len() - terminator.len());
            list.extend_from_slice(entry);
            list.extend_from_slice(terminator);
            assert_eq!(
                hdrop_paths(&dropfiles(wide, &list)).map(|paths| paths.len()),
                Err("too many files on the clipboard".into()),
                "wide={wide}"
            );
        }
    }

    // S-CH-4
    #[test]
    fn bounds_total_hdrop_path_length() {
        for wide in [true, false] {
            let unit: &[u8] = if wide { &[b'a', 0] } else { b"a" };
            let nul = if wide { &[0, 0][..] } else { &[0][..] };
            let half = unit.repeat(524_288);
            let mut list = half.clone();
            list.extend_from_slice(nul);
            list.extend_from_slice(&half);
            let boundary = list.len();
            list.extend_from_slice(nul);
            list.extend_from_slice(nul);
            assert_eq!(hdrop_paths(&dropfiles(wide, &list)).unwrap().len(), 2);

            list.truncate(boundary);
            list.extend_from_slice(unit);
            list.extend_from_slice(nul);
            list.extend_from_slice(nul);
            assert_eq!(
                hdrop_paths(&dropfiles(wide, &list)).map(|paths| paths.len()),
                Err("too many files on the clipboard".into()),
                "wide={wide}"
            );
        }
    }

    // S-CH-4
    #[test]
    fn reads_empty_hdrop_lists() {
        assert!(hdrop_paths(&dropfiles(true, &[0; 4])).unwrap().is_empty());
        assert!(hdrop_paths(&dropfiles(false, &[0; 2])).unwrap().is_empty());
    }

    // S-CH-4
    #[test]
    fn rejects_truncated_hdrop() {
        assert!(hdrop_paths(&[0; 19]).is_err());
        assert!(hdrop_paths(&dropfiles(false, b"a\0")).is_err());
        assert!(hdrop_paths(&dropfiles(true, &[b'a', 0, 0, 0, 0])).is_err());
    }

    // S-CH-4
    #[test]
    fn rejects_hdrop_offset_past_the_block() {
        let mut block = dropfiles(false, b"a\0\0");
        block[..4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(hdrop_paths(&block).is_err());
    }

    struct TempDir(PathBuf);

    impl TempDir {
        fn new() -> Self {
            let path = std::env::temp_dir().join(ac_core::ids::new_id());
            fs::create_dir(&path).unwrap();
            Self(path)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    // S-CH-4
    #[test]
    fn saves_signature_checked_png_bytes_under_unique_names() {
        let temp = TempDir::new();
        let dir = temp.0.join("pasted");
        let png = b"\x89PNG\r\n\x1a\nimage data";
        assert!(is_png(png));
        assert!(!is_png(&png[..7]));
        assert!(save_png(&dir, b"not PNG").is_err());
        assert!(!dir.exists());
        let first = save_png(&dir, png).unwrap();
        let second = save_png(&dir, png).unwrap();
        assert_ne!(first, second);
        assert_eq!(first.parent(), Some(dir.as_path()));
        assert_eq!(first.extension().unwrap(), "png");
        assert_eq!(fs::read(first).unwrap(), png);
    }

    // S-CH-4
    #[test]
    fn reports_a_fixed_error_when_the_pasted_folder_cannot_be_created() {
        let temp = TempDir::new();
        let file = temp.0.join("file");
        fs::File::create(&file).unwrap();

        assert_eq!(
            save_png(&file.join("pasted"), b"\x89PNG\r\n\x1a\n").unwrap_err(),
            "could not create the pasted folder"
        );
    }

    // S-CH-4
    #[test]
    fn sweeps_only_old_png_files_directly_in_the_pasted_folder() {
        let temp = TempDir::new();
        let week = Duration::from_secs(7 * 24 * 60 * 60);
        let old = SystemTime::now() - week * 2;
        let old_png = temp.0.join("old.png");
        let new_png = temp.0.join("new.png");
        let other = temp.0.join("old.txt");
        let nested = temp.0.join("nested.png");
        fs::create_dir(&nested).unwrap();
        let nested_png = nested.join("old.png");
        for path in [&old_png, &other, &nested_png] {
            fs::File::create(path).unwrap().set_modified(old).unwrap();
        }
        fs::File::create(&new_png).unwrap();
        sweep(&temp.0, week);
        assert!(!old_png.exists());
        for path in [&new_png, &other, &nested_png] {
            assert!(path.exists());
        }
    }

    #[cfg(windows)]
    fn info_dib(width: i32, bits: u16, pixels: &[u8]) -> Vec<u8> {
        let mut dib = vec![0; 40];
        dib[..4].copy_from_slice(&40u32.to_le_bytes());
        dib[4..8].copy_from_slice(&width.to_le_bytes());
        dib[8..12].copy_from_slice(&2i32.to_le_bytes());
        dib[12..14].copy_from_slice(&1u16.to_le_bytes());
        dib[14..16].copy_from_slice(&bits.to_le_bytes());
        dib.extend_from_slice(pixels);
        dib
    }

    #[cfg(windows)]
    fn check_png(png: &[u8], size: (u32, u32), top_left: [u8; 4]) {
        use std::ptr::null;
        use windows::Win32::Graphics::Imaging::*;
        use windows::Win32::System::Com::*;
        use windows::Win32::UI::Shell::SHCreateMemStream;

        assert!(is_png(png));
        super::win::ensure_mta().unwrap();
        unsafe {
            let factory: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).unwrap();
            let stream = SHCreateMemStream(Some(png)).unwrap();
            let decoder = factory
                .CreateDecoderFromStream(&stream, null(), WICDecodeMetadataCacheOnLoad)
                .unwrap();
            let frame = decoder.GetFrame(0).unwrap();
            let (mut width, mut height) = (0, 0);
            frame.GetSize(&mut width, &mut height).unwrap();
            assert_eq!((width, height), size);
            let converter = factory.CreateFormatConverter().unwrap();
            converter
                .Initialize(
                    &frame,
                    &GUID_WICPixelFormat32bppBGRA,
                    WICBitmapDitherTypeNone,
                    None,
                    0.0,
                    WICBitmapPaletteTypeCustom,
                )
                .unwrap();
            let rect = WICRect {
                X: 0,
                Y: 0,
                Width: 1,
                Height: 1,
            };
            let mut pixel = [0; 4];
            converter.CopyPixels(&rect, 4, &mut pixel).unwrap();
            assert_eq!(pixel, top_left);
        }
    }

    // S-CH-4
    #[cfg(windows)]
    #[test]
    fn encodes_bottom_up_32_bit_dib_to_png() {
        let dib = info_dib(2, 32, &[0, 255, 0, 0, 0, 0, 0, 0, 0, 0, 255, 0, 0, 0, 0, 0]);
        check_png(&dib_to_png(&dib).unwrap(), (2, 2), [0, 0, 255, 255]);
    }

    // S-CH-4
    #[cfg(windows)]
    #[test]
    fn encodes_24_bit_dib_with_padded_rows_to_png() {
        let mut pixels = [0; 24];
        pixels[1] = 255;
        pixels[9..12].fill(77);
        pixels[12] = 255;
        let dib = info_dib(3, 24, &pixels);
        check_png(&dib_to_png(&dib).unwrap(), (3, 2), [255, 0, 0, 255]);
    }

    // S-CH-4
    #[cfg(windows)]
    #[test]
    fn encodes_32_bit_dib_with_masks_after_the_header() {
        let mut dib = info_dib(1, 32, &[]);
        dib[16..20].copy_from_slice(&3u32.to_le_bytes()); // BI_BITFIELDS
        for mask in [0x00ff_0000u32, 0x0000_ff00, 0x0000_00ff] {
            dib.extend_from_slice(&mask.to_le_bytes());
        }
        dib.extend_from_slice(&[0, 255, 0, 0, 0, 0, 255, 0]);
        check_png(&dib_to_png(&dib).unwrap(), (1, 2), [0, 0, 255, 255]);
    }

    // S-CH-4
    #[cfg(windows)]
    #[test]
    fn encodes_8_bit_dib_with_a_two_color_palette() {
        let mut dib = info_dib(2, 8, &[]);
        dib[32..36].copy_from_slice(&2u32.to_le_bytes()); // biClrUsed
        dib.extend_from_slice(&[0, 255, 0, 0, 255, 0, 0, 0]);
        dib.extend_from_slice(&[0, 1, 0, 0, 1, 0, 0, 0]);
        check_png(&dib_to_png(&dib).unwrap(), (2, 2), [255, 0, 0, 255]);
    }

    // S-CH-4
    #[cfg(windows)]
    #[test]
    fn encodes_top_down_dibv5_with_alpha_to_png() {
        let mut dib = info_dib(1, 32, &[]);
        dib.resize(124, 0);
        dib[..4].copy_from_slice(&124u32.to_le_bytes());
        dib[8..12].copy_from_slice(&(-2i32).to_le_bytes());
        dib[16..20].copy_from_slice(&3u32.to_le_bytes()); // BI_BITFIELDS
        for (field, value) in dib[40..60].chunks_exact_mut(4).zip([
            0x00ff_0000u32,
            0x0000_ff00,
            0x0000_00ff,
            0xff00_0000,
            0x7352_4742,
        ]) {
            field.copy_from_slice(&value.to_le_bytes());
        }
        dib.extend_from_slice(&[0, 0, 255, 128, 0, 255, 0, 255]);
        check_png(&dib_to_png(&dib).unwrap(), (1, 2), [0, 0, 255, 128]);
    }

    // S-CH-4
    #[cfg(windows)]
    #[test]
    fn rejects_dib_sizes_that_exceed_the_block() {
        assert!(dib_to_png(&info_dib(3, 24, &[0; 23])).is_err());
        let mut dib = info_dib(2, 32, &[0; 16]);
        dib[20..24].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(dib_to_png(&dib).is_err());
        dib[..4].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(dib_to_png(&dib).is_err());

        let mut dib = info_dib(i32::MAX, 32, &[]);
        dib.resize(124, 0);
        dib[..4].copy_from_slice(&124u32.to_le_bytes());
        dib[8..12].copy_from_slice(&i32::MAX.to_le_bytes());
        dib[32..36].copy_from_slice(&u32::MAX.to_le_bytes());
        assert!(dib_to_png(&dib).is_err());
    }

    // S-CH-4
    #[cfg(windows)]
    #[test]
    fn rejects_dib_over_the_pixel_limit() {
        let mut dib = info_dib(20_000, 32, &[]);
        dib[8..12].copy_from_slice(&20_000i32.to_le_bytes());
        assert_eq!(
            dib_to_png(&dib).unwrap_err(),
            "the clipboard image is too large"
        );
    }

    // S-CH-4
    #[cfg(windows)]
    #[test]
    fn rejects_dib_with_near_maximum_dimensions_without_panicking() {
        let mut dib = info_dib(i32::MAX, 32, &[]);
        dib[8..12].copy_from_slice(&(i32::MAX - 1).to_le_bytes());
        assert!(dib_to_png(&dib).is_err());
    }

    // S-CH-4
    #[cfg(windows)]
    #[test]
    fn rejects_embedded_image_payloads_in_dibs() {
        let png = dib_to_png(&info_dib(1, 24, &[0; 8])).unwrap();
        let mut dib = info_dib(1, 0, &png);
        dib[20..24].copy_from_slice(&(png.len() as u32).to_le_bytes());
        for compression in [4u32, 5] {
            dib[16..20].copy_from_slice(&compression.to_le_bytes());
            assert_eq!(dib_to_png(&dib), Err("invalid clipboard bitmap".into()));
        }
    }
}
