use super::*;
use crate::{db::Db, events::RecordingSink, model::SettingsPatch, settings::SettingsService};
use std::{fs, path::Path, sync::Arc};

fn chunk(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = (payload.len() as u32).to_be_bytes().to_vec();
    out.extend(kind);
    out.extend(payload);
    out.extend([0; 4]); // CRCs and pixel decoding belong to the webview.
    out
}
fn png(w: u32, h: u32, animated: bool) -> Vec<u8> {
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = w.to_be_bytes().to_vec();
    ihdr.extend(h.to_be_bytes());
    ihdr.extend([8, 6, 0, 0, 0]);
    out.extend(chunk(b"IHDR", &ihdr));
    if animated {
        out.extend(chunk(b"acTL", &[0, 0, 0, 2, 0, 0, 0, 0]));
    }
    out.extend(chunk(b"IDAT", &[]));
    out.extend(chunk(b"IEND", &[]));
    out
}
fn jpg() -> Vec<u8> {
    let mut out = vec![255, 216, 255, 225, 0x10, 0x02];
    out.extend(vec![0; 4096]);
    out.extend([255, 192, 0, 11, 8, 0, 40, 0, 60, 1, 1, 0x11, 0, 255, 217]);
    out
}
fn gif(frames: usize, beyond: bool) -> Vec<u8> {
    let mut out = b"GIF89a".to_vec();
    out.extend([60, 0, 40, 0, 0, 0, 0]);
    for _ in 0..frames {
        out.extend([
            0x2c,
            if beyond { 30 } else { 0 },
            0,
            0,
            0,
            60,
            0,
            40,
            0,
            0,
            2,
            1,
            0,
            0,
        ]);
    }
    out.push(0x3b);
    out
}
fn webp(kind: &[u8; 4], animated: bool) -> Vec<u8> {
    let payload: Vec<u8> = match kind {
        b"VP8 " => vec![0, 0, 0, 0x9d, 1, 0x2a, 60, 0, 40, 0],
        b"VP8L" => {
            let n = 59u32 | (39 << 14);
            let mut v = vec![0x2f];
            v.extend(n.to_le_bytes());
            v
        }
        _ => vec![if animated { 2 } else { 0 }, 0, 0, 0, 59, 0, 0, 39, 0, 0],
    };
    let mut body = b"WEBP".to_vec();
    body.extend(kind);
    body.extend((payload.len() as u32).to_le_bytes());
    body.extend(&payload);
    if !payload.len().is_multiple_of(2) {
        body.push(0);
    }
    let mut out = b"RIFF".to_vec();
    out.extend((body.len() as u32).to_le_bytes());
    out.extend(body);
    out
}
fn bx(kind: &[u8; 4], payload: &[u8]) -> Vec<u8> {
    let mut out = ((payload.len() + 8) as u32).to_be_bytes().to_vec();
    out.extend(kind);
    out.extend(payload);
    out
}
fn avif(animated: bool) -> Vec<u8> {
    let mut ftyp = if animated {
        b"avis".to_vec()
    } else {
        b"mif1".to_vec()
    };
    ftyp.extend([0; 4]);
    ftyp.extend(b"avif");
    let mut ispe = vec![0; 4];
    ispe.extend(60u32.to_be_bytes());
    ispe.extend(40u32.to_be_bytes());
    let mut meta = vec![0; 4];
    meta.extend(bx(b"iprp", &bx(b"ipco", &bx(b"ispe", &ispe))));
    let mut out = bx(b"ftyp", &ftyp);
    out.extend(bx(b"meta", &meta));
    out
}
fn service() -> (
    crate::testing::TestDir,
    BackgroundService,
    Arc<Db>,
    Arc<RecordingSink>,
) {
    let dir = crate::testing::temp_dir();
    let db = Arc::new(Db::open_in_memory().unwrap());
    let sink = RecordingSink::new();
    let settings = Arc::new(SettingsService::new(db.clone(), sink.clone()));
    let svc = BackgroundService::new(dir.path().join("dữ liệu app"), settings);
    (dir, svc, db, sink)
}
fn source(root: &Path, bytes: &[u8]) -> std::path::PathBuf {
    let folder = root.join("ảnh nền của tôi");
    fs::create_dir_all(&folder).unwrap();
    let path = folder.join("bầu trời.png");
    fs::write(&path, bytes).unwrap();
    path
}
fn files(svc: &BackgroundService) -> Vec<String> {
    fs::read_dir(svc.data_dir.join("background"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect()
}
// S-BG-1, S-BG-2: byte-vector fixtures deliberately need no image decoder.
#[test]
fn bg_sniffs_every_supported_format() {
    let mut old_gif = gif(1, false);
    old_gif[..6].copy_from_slice(b"GIF87a");
    for (bytes, ext, mime) in [
        (png(60, 40, false), "png", "image/png"),
        (jpg(), "jpg", "image/jpeg"),
        (gif(1, false), "gif", "image/gif"),
        (old_gif, "gif", "image/gif"),
        (webp(b"VP8 ", false), "webp", "image/webp"),
        (webp(b"VP8L", false), "webp", "image/webp"),
        (webp(b"VP8X", false), "webp", "image/webp"),
        (avif(false), "avif", "image/avif"),
        (avif(true), "avif", "image/avif"),
    ] {
        let info = inspect(&bytes).unwrap();
        assert_eq!(
            (info.ext, info.mime, info.width, info.height),
            (ext, mime, 60, 40)
        );
    }
}
#[test]
fn bg_rejects_unsupported_and_empty() {
    for data in [
        b"".as_slice(),
        b"text",
        b"<svg/>",
        b"BM....",
        b"\0\0\x01\0",
        &bx(b"ftyp", b"heic\0\0\0\0heic"),
    ] {
        assert_eq!(
            inspect(data).unwrap_err().kind,
            BackgroundErrorKind::Unsupported
        );
    }
}
#[test]
fn bg_rejects_truncated_headers_as_corrupt() {
    for bytes in [
        png(60, 40, false),
        jpg(),
        gif(1, false),
        webp(b"VP8 ", false),
        webp(b"VP8L", false),
        webp(b"VP8X", false),
        avif(false),
    ] {
        // A recognized signature with missing mandatory size fields is corrupt.
        let start = if bytes.starts_with(b"RIFF") {
            12
        } else if bytes.starts_with(b"\0") {
            24
        } else if bytes.starts_with(b"GIF") {
            6
        } else if bytes.starts_with(b"\xff") {
            3
        } else {
            8
        };
        assert_eq!(
            inspect(&bytes[..start]).unwrap_err().kind,
            BackgroundErrorKind::Corrupt
        );
    }
    assert_eq!(
        inspect(&png(0, 40, false)).unwrap_err().kind,
        BackgroundErrorKind::Corrupt
    );
}
#[test]
fn bg_detects_animation() {
    for animated in [false, true] {
        for bytes in [
            png(60, 40, animated),
            gif(if animated { 2 } else { 1 }, false),
            webp(b"VP8X", animated),
            avif(animated),
        ] {
            assert_eq!(inspect(&bytes).unwrap().animated, animated);
        }
    }
}
#[test]
fn bg_gif_size_covers_frames_beyond_the_screen() {
    let i = inspect(&gif(2, true)).unwrap();
    assert_eq!((i.width, i.height), (90, 40));
}
#[test]
fn bg_enforces_byte_caps_exactly() {
    let (dir, svc, _, _) = service();
    for (animated, cap) in [(false, MAX_STATIC_BYTES), (true, MAX_ANIMATED_BYTES)] {
        for size in [cap, cap + 1] {
            let path = source(dir.path(), &png(60, 40, animated));
            fs::OpenOptions::new()
                .write(true)
                .open(&path)
                .unwrap()
                .set_len(size.into())
                .unwrap();
            let result = svc.import(&path);
            if size == cap {
                assert!(result.is_ok(), "{result:?}");
            } else {
                let e = result.unwrap_err();
                assert_eq!(
                    (e.kind, e.limit, e.actual),
                    (BackgroundErrorKind::TooBig, Some(cap), Some(size))
                );
            }
        }
    }
    let path = source(dir.path(), &png(60, 40, false));
    fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_len(u64::from(MAX_STATIC_BYTES) + 10)
        .unwrap();
    assert_eq!(
        svc.import(&path).unwrap_err().kind,
        BackgroundErrorKind::TooBig
    );
    let path = source(dir.path(), &png(60, 40, true));
    fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_len(u64::from(MAX_STATIC_BYTES) + 10)
        .unwrap();
    assert!(svc.import(&path).is_ok());
}
#[test]
fn bg_enforces_pixel_caps_exactly() {
    for (animated, w, h) in [(false, 3840, 2160), (true, 1920, 1080)] {
        assert!(inspect(&png(w, h, animated)).is_ok());
        let e = inspect(&png(w + 1, h, animated)).unwrap_err();
        assert_eq!(
            (e.kind, e.width, e.height, e.limit, e.actual),
            (
                BackgroundErrorKind::TooManyPixels,
                Some(w + 1),
                Some(h),
                Some(w * h),
                Some((w + 1) * h)
            )
        );
    }
    assert_eq!(
        inspect(&png(7681, 1, false)).unwrap_err().kind,
        BackgroundErrorKind::TooManyPixels
    );
    assert!(inspect(&png(7680, 1, false)).is_ok());
}
#[test]
fn bg_import_copies_validates_and_updates_settings() {
    let (dir, svc, _, sink) = service();
    let bytes = png(60, 40, true);
    let path = source(dir.path(), &bytes);
    let saved = svc.import(&path).unwrap();
    let b = &saved.background;
    assert!(is_background_name(&b.file));
    assert_eq!(
        (
            b.source_name.as_str(),
            b.animated,
            b.width,
            b.height,
            b.bytes
        ),
        ("bầu trời.png", true, 60, 40, bytes.len() as u32)
    );
    assert_eq!(fs::read(path).unwrap(), bytes);
    assert_eq!(
        fs::read(svc.data_dir.join("background").join(&b.file)).unwrap(),
        bytes
    );
    assert_eq!(files(&svc), vec![b.file.clone()]);
    assert!(
        matches!(sink.events().last(),Some(crate::events::CoreEvent::SettingsChanged(s)) if s==&saved)
    );
}
#[test]
fn bg_extension_comes_from_the_bytes_not_the_name() {
    let (dir, svc, _, _) = service();
    let s = svc.import(&source(dir.path(), &jpg())).unwrap();
    assert!(s.background.file.ends_with(".jpg"));
}
#[test]
fn bg_import_never_reads_the_original_again() {
    let (dir, svc, _, _) = service();
    let bytes = png(60, 40, false);
    let path = source(dir.path(), &bytes);
    let s = svc.import(&path).unwrap();
    fs::remove_file(path).unwrap();
    let served = svc.serve(&s.background.file).unwrap();
    assert_eq!(served.bytes, bytes);
    assert_eq!(served.mime, "image/png");
}
#[test]
fn bg_second_import_replaces_the_first() {
    let (dir, svc, _, _) = service();
    let path = source(dir.path(), &png(60, 40, false));
    let first = svc.import(&path).unwrap();
    let second = svc.import(&path).unwrap();
    assert_ne!(first.background.file, second.background.file);
    assert_eq!(files(&svc), vec![second.background.file]);
}
#[test]
fn bg_failed_import_changes_nothing() {
    let (dir, svc, _, _) = service();
    let s = svc
        .import(&source(dir.path(), &png(60, 40, false)))
        .unwrap();
    assert!(svc.import(&source(dir.path(), b"bad")).is_err());
    assert_eq!(svc.settings.get().unwrap(), s);
    assert_eq!(files(&svc), vec![s.background.file]);
}
#[test]
fn bg_import_save_failure_removes_the_new_file() {
    let (dir, mut svc, db, sink) = service();
    let path = source(dir.path(), &png(60, 40, false));
    let s = svc.import(&path).unwrap();
    let mut settings = SettingsService::new(db, sink);
    settings.block_validation_hook =
        Some(|_| Err(crate::CoreError::Invalid("injected save failure".into())));
    svc.settings = Arc::new(settings);
    assert_eq!(
        svc.import(&path).unwrap_err().kind,
        BackgroundErrorKind::Save
    );
    assert_eq!(svc.settings.get().unwrap(), s);
    assert_eq!(files(&svc), vec![s.background.file]);
}
#[test]
fn bg_clear_removes_file_and_fields_and_is_idempotent() {
    let (dir, svc, _, _) = service();
    let mut s = svc.import(&source(dir.path(), &png(60, 40, true))).unwrap();
    s.background.dim = 70;
    s.background.panel_transparency = 30;
    s.background.blur = true;
    s.background.paused = true;
    s.background.pause_inactive = false;
    s.background.fit = crate::settings_blocks::background::BackgroundFit::Tile;
    svc.settings
        .set(SettingsPatch {
            background: Some(s.background.clone()),
            ..Default::default()
        })
        .unwrap();
    for missing in [false, true] {
        if missing {
            let s = svc.import(&source(dir.path(), &png(60, 40, true))).unwrap();
            fs::remove_file(svc.data_dir.join("background").join(s.background.file)).unwrap();
        }
        let cleared = svc.clear().unwrap();
        let mut expected = s.background.clone();
        expected.file.clear();
        expected.source_name.clear();
        expected.animated = false;
        expected.width = 0;
        expected.height = 0;
        expected.bytes = 0;
        assert_eq!(cleared.background, expected);
        assert_eq!(svc.clear().unwrap(), cleared);
        assert!(files(&svc).is_empty());
    }
}
#[test]
fn bg_serve_only_serves_the_current_file() {
    let (dir, svc, _, _) = service();
    let path = source(dir.path(), &png(60, 40, false));
    let old = svc.import(&path).unwrap().background.file;
    let current = svc.import(&path).unwrap().background.file;
    for bad in [
        old,
        "bg-01234567-89ab-cdef-0123-456789abcdef.png".into(),
        "../a".into(),
        "..\\a".into(),
        "%2e%2e%2fa".into(),
        format!("{current}."),
        format!("{current}:x"),
        current.to_uppercase(),
        path.to_string_lossy().into_owned(),
        String::new(),
    ] {
        assert!(svc.serve(&bad).is_err(), "{bad}");
    }
    assert!(svc.serve(&current).is_ok());
    let stored = svc.data_dir.join("background").join(&current);
    fs::OpenOptions::new()
        .write(true)
        .open(&stored)
        .unwrap()
        .set_len(u64::from(MAX_ANIMATED_BYTES) + 1)
        .unwrap();
    assert!(svc.serve(&current).is_err());
}
#[test]
fn bg_sweep_removes_orphans_and_temps() {
    let (dir, svc, _, _) = service();
    let s = svc
        .import(&source(dir.path(), &png(60, 40, false)))
        .unwrap();
    let folder = svc.data_dir.join("background");
    fs::write(folder.join("orphan.png"), b"orphan").unwrap();
    fs::write(folder.join("bg-left.tmp"), b"temp").unwrap();
    let outside = dir.path().join("keep");
    fs::write(&outside, b"safe").unwrap();
    fs::create_dir(folder.join("nested")).unwrap();
    fs::write(folder.join("nested/keep"), b"safe").unwrap();
    svc.sweep().unwrap();
    assert!(folder.join(s.background.file).exists());
    assert!(!folder.join("orphan.png").exists());
    assert!(!folder.join("bg-left.tmp").exists());
    assert_eq!(fs::read(outside).unwrap(), b"safe");
    assert!(folder.join("nested/keep").exists());
}
#[test]
fn bg_import_rejects_non_files() {
    let (dir, svc, _, _) = service();
    assert_eq!(
        svc.import(Path::new("relative.png")).unwrap_err().kind,
        BackgroundErrorKind::Invalid
    );
    for p in [dir.path().to_path_buf(), dir.path().join("missing")] {
        assert_eq!(
            svc.import(&p).unwrap_err().kind,
            BackgroundErrorKind::NotFound
        );
    }
}
#[test]
fn bg_import_handles_spaces_and_unicode_paths() {
    let (dir, svc, _, _) = service();
    let s = svc
        .import(&source(dir.path(), &png(60, 40, false)))
        .unwrap();
    assert_eq!(s.background.source_name, "bầu trời.png");
    assert!(svc.serve(&s.background.file).is_ok());
}
#[test]
fn bg_limits_are_the_documented_literals() {
    // Mirror: ui/src/features/background/limits.test.ts
    assert_eq!(
        (
            MAX_STATIC_BYTES,
            MAX_ANIMATED_BYTES,
            MAX_STATIC_PIXELS,
            MAX_ANIMATED_PIXELS,
            MAX_SIDE
        ),
        (
            20 * 1024 * 1024,
            40 * 1024 * 1024,
            3840 * 2160,
            1920 * 1080,
            7680
        )
    );
}

#[test]
fn bg_clear_save_failure_preserves_previous_file() {
    let (dir, mut svc, db, sink) = service();
    let s = svc
        .import(&source(dir.path(), &png(60, 40, false)))
        .unwrap();
    let mut settings = SettingsService::new(db, sink);
    settings.block_validation_hook = Some(|_| Err(crate::CoreError::Invalid("injected".into())));
    svc.settings = Arc::new(settings);
    assert_eq!(svc.clear().unwrap_err().kind, BackgroundErrorKind::Save);
    assert_eq!(svc.settings.get().unwrap(), s);
    assert!(svc.serve(&s.background.file).is_ok());
}

#[test]
fn bg_startup_sweeps_background_folder() {
    let dir = crate::testing::temp_dir();
    let folder = dir.path().join("background");
    fs::create_dir(&folder).unwrap();
    fs::write(folder.join("orphan.tmp"), b"temp").unwrap();
    let core = crate::Core::open(dir.path(), RecordingSink::new()).unwrap();
    assert!(fs::read_dir(folder).unwrap().next().is_none());
    drop(core);
}

#[cfg(windows)]
#[test]
fn bg_sweep_and_serve_never_follow_junctions() {
    use std::os::windows::process::CommandExt;
    let (dir, svc, _, _) = service();
    let s = svc
        .import(&source(dir.path(), &png(60, 40, false)))
        .unwrap();
    let folder = svc.data_dir.join("background");
    let outside = dir.path().join("outside");
    fs::rename(&folder, &outside).unwrap();
    let status = std::process::Command::new("C:\\Windows\\System32\\cmd.exe")
        .args(["/c", "mklink", "/J"])
        .arg(&folder)
        .arg(&outside)
        .creation_flags(0x08000000)
        .output()
        .unwrap();
    assert!(
        status.status.success(),
        "{}",
        String::from_utf8_lossy(&status.stderr)
    );
    assert!(svc.serve(&s.background.file).is_err());
    assert!(svc.sweep().is_err());
    assert!(svc.import(&source(dir.path(), &jpg())).is_err());
    assert!(outside.join(&s.background.file).exists());
    assert!(svc.clear().unwrap().background.file.is_empty());
    assert!(outside.join(&s.background.file).exists());
    fs::remove_dir(&folder).unwrap(); // Remove the junction itself, never its target.
}

#[test]
fn bg_malformed_chunk_lengths_and_headers_never_panic() {
    for bytes in [
        png(60, 40, true),
        jpg(),
        gif(2, false),
        webp(b"VP8X", true),
        avif(true),
    ] {
        for end in 0..bytes.len() {
            let _ = inspect(&bytes[..end]);
        }
        for start in 0..bytes.len() {
            let mut broken = bytes.clone();
            let end = (start + 4).min(broken.len());
            broken[start..end].fill(0xff);
            let _ = inspect(&broken);
        }
    }
    let e = inspect(&png(u32::MAX, u32::MAX, false)).unwrap_err();
    assert_eq!(
        (e.kind, e.actual),
        (BackgroundErrorKind::TooManyPixels, Some(u32::MAX))
    );
}

#[test]
fn bg_png_animation_control_must_precede_image_data() {
    let mut bytes = png(60, 40, false);
    bytes.extend(chunk(b"acTL", &[0, 0, 0, 2, 0, 0, 0, 0]));
    assert!(!inspect(&bytes).unwrap().animated);
    let mut one = png(60, 40, true);
    one[44] = 1;
    assert!(!inspect(&one).unwrap().animated);
}

#[test]
fn bg_avif_uses_largest_nested_ispe_and_64_bit_boxes() {
    let mut ispe = vec![0; 4];
    ispe.extend(6000u32.to_be_bytes());
    ispe.extend(4000u32.to_be_bytes());
    let mut small = vec![0; 4];
    small.extend(60u32.to_be_bytes());
    small.extend(40u32.to_be_bytes());
    let mut properties = bx(b"ispe", &small);
    properties.extend(bx(b"ispe", &ispe));
    let mut meta = vec![0; 4];
    meta.extend(bx(b"iprp", &bx(b"ipco", &properties)));
    let mut bytes = avif(false);
    bytes.truncate(20);
    bytes.extend(bx(b"meta", &meta));
    let e = inspect(&bytes).unwrap_err();
    assert_eq!(
        (e.kind, e.width, e.height),
        (BackgroundErrorKind::TooManyPixels, Some(6000), Some(4000))
    );
    let bytes = avif(false);
    let mut extended = bytes[..20].to_vec();
    extended.extend(1u32.to_be_bytes());
    extended.extend(b"meta");
    extended.extend(((bytes.len() - 20 + 8) as u64).to_be_bytes());
    extended.extend(&bytes[28..]);
    assert_eq!(
        (
            inspect(&extended).unwrap().width,
            inspect(&extended).unwrap().height
        ),
        (60, 40)
    );
}

#[test]
fn bg_avif_rejects_truncated_ftyp_as_corrupt() {
    let mut bytes = avif(false);
    bytes[..4].copy_from_slice(&u32::MAX.to_be_bytes());
    assert_eq!(
        inspect(&bytes).unwrap_err().kind,
        BackgroundErrorKind::Corrupt
    );
}

#[test]
fn bg_avif_largest_ispe_keeps_its_dimension_pair() {
    let mut properties = Vec::new();
    for (w, h) in [(2000u32, 1000u32), (1000, 1800)] {
        let mut ispe = vec![0; 4];
        ispe.extend(w.to_be_bytes());
        ispe.extend(h.to_be_bytes());
        properties.extend(bx(b"ispe", &ispe));
    }
    let mut meta = vec![0; 4];
    meta.extend(bx(b"iprp", &bx(b"ipco", &properties)));
    let mut bytes = avif(false);
    bytes.truncate(20);
    bytes.extend(bx(b"meta", &meta));
    let info = inspect(&bytes).unwrap();
    assert_eq!((info.width, info.height), (2000, 1000));
}

#[test]
fn bg_empty_source_is_corrupt_without_reading() {
    let (dir, svc, _, _) = service();
    let path = source(dir.path(), b"");
    // A write-only handle would fail with Io if read_bounded attempted a read.
    let file = fs::OpenOptions::new().write(true).open(&path).unwrap();
    assert_eq!(
        read_bounded(file, MAX_ANIMATED_BYTES).unwrap_err().kind,
        BackgroundErrorKind::Corrupt
    );
    assert_eq!(
        svc.import(&path).unwrap_err().kind,
        BackgroundErrorKind::Corrupt
    );
}

#[test]
fn bg_source_read_does_not_hold_background_lock() {
    use std::{sync::mpsc, time::Duration};
    let (dir, svc, _, _) = service();
    let bytes = png(60, 40, false);
    let path = source(dir.path(), &bytes);
    let current = svc.import(&path).unwrap().background.file;
    let (started_tx, started_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let (served_tx, served_rx) = mpsc::channel();
    std::thread::scope(|scope| {
        let svc_ref = &svc;
        let source_bytes = &bytes;
        let importer = scope.spawn(move || {
            svc_ref.import_with_reader(&path, |_| {
                started_tx.send(()).unwrap();
                release_rx.recv_timeout(Duration::from_secs(10)).unwrap();
                Ok(source_bytes.clone())
            })
        });
        started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        scope.spawn(|| served_tx.send(svc.serve(&current)).unwrap());
        let served = served_rx.recv_timeout(Duration::from_secs(2));
        release_tx.send(()).unwrap();
        importer.join().unwrap().unwrap();
        assert!(
            served.is_ok(),
            "serve blocked while the source reader was waiting"
        );
        assert_eq!(served.unwrap().unwrap().bytes, bytes);
    });
}

// S-BG-1, S-BG-2: one source buffer at a time, across service instances sharing settings.
#[test]
fn bg_import_single_flight_keeps_current_file_servable() {
    use std::{sync::mpsc, time::Duration};
    let (dir, svc, _, _) = service();
    let bytes = png(60, 40, false);
    let path = source(dir.path(), &bytes);
    let current = svc.import(&path).unwrap().background.file;
    let other = BackgroundService::new(svc.data_dir.clone(), svc.settings.clone());
    let (started_tx, started_rx) = mpsc::channel();
    let (release_tx, release_rx) = mpsc::channel();
    let (attempt_tx, attempt_rx) = mpsc::channel();
    let (second_tx, second_rx) = mpsc::channel();
    let (served_tx, served_rx) = mpsc::channel();
    std::thread::scope(|scope| {
        let svc_ref = &svc;
        let path_ref = &path;
        let bytes_ref = &bytes;
        let first = scope.spawn(move || {
            svc_ref.import_with_reader(path_ref, |_| {
                started_tx.send(()).unwrap();
                release_rx.recv_timeout(Duration::from_secs(10)).unwrap();
                Ok(bytes_ref.clone())
            })
        });
        started_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let second = scope.spawn(|| {
            attempt_tx.send(()).unwrap();
            other.import_with_reader(&path, |_| {
                second_tx.send(()).unwrap();
                Ok(bytes.clone())
            })
        });
        attempt_rx.recv_timeout(Duration::from_secs(5)).unwrap();
        scope.spawn(|| served_tx.send(svc.serve(&current)).unwrap());
        let served = served_rx.recv_timeout(Duration::from_secs(2));
        let second_started = second_rx.recv_timeout(Duration::from_millis(200));
        release_tx.send(()).unwrap();
        first.join().unwrap().unwrap();
        second.join().unwrap().unwrap();
        assert!(
            matches!(second_started, Err(mpsc::RecvTimeoutError::Timeout)),
            "second import read its source before the first import released the gate"
        );
        assert_eq!(served.unwrap().unwrap().bytes, bytes);
        second_rx.recv_timeout(Duration::from_secs(2)).unwrap();
    });
}

#[test]
fn bg_source_name_strips_format_and_separator_characters() {
    let (dir, svc, _, _) = service();
    for c in [
        '\u{202a}', '\u{202b}', '\u{202c}', '\u{202d}', '\u{202e}', '\u{2066}', '\u{2067}',
        '\u{2068}', '\u{2069}', '\u{200e}', '\u{200f}', '\u{061c}', '\u{200b}', '\u{200c}',
        '\u{200d}', '\u{2060}', '\u{feff}', '\u{2028}', '\u{2029}',
    ] {
        let path = dir.path().join(format!("sky{c}.png"));
        fs::write(&path, png(60, 40, false)).unwrap();
        assert_eq!(svc.import(&path).unwrap().background.source_name, "sky.png");
    }
}

#[test]
fn bg_settings_rejects_rlo_source_name() {
    let (dir, svc, _, _) = service();
    let mut settings = svc
        .import(&source(dir.path(), &png(60, 40, false)))
        .unwrap()
        .background;
    settings.source_name = "sky\u{202e}.png".into();
    assert!(settings.validate().is_err());
}

#[test]
fn bg_clear_resets_settings_when_folder_is_not_a_directory() {
    let (dir, svc, _, _) = service();
    let saved = svc
        .import(&source(dir.path(), &png(60, 40, false)))
        .unwrap();
    let folder = svc.data_dir.join("background");
    fs::rename(&folder, svc.data_dir.join("old-background")).unwrap();
    fs::write(&folder, b"leave alone").unwrap();
    assert!(svc.clear().unwrap().background.file.is_empty());
    assert!(svc.settings.get().unwrap().background.file.is_empty());
    assert_eq!(fs::read(&folder).unwrap(), b"leave alone");
    assert!(svc
        .data_dir
        .join("old-background")
        .join(saved.background.file)
        .exists());
}

#[cfg(windows)]
#[test]
fn bg_sweep_continues_after_an_undeletable_entry() {
    use std::os::windows::fs::OpenOptionsExt;
    let (dir, svc, _, _) = service();
    svc.import(&source(dir.path(), &png(60, 40, false)))
        .unwrap();
    let folder = svc.data_dir.join("background");
    fs::write(folder.join("a-locked.tmp"), b"locked").unwrap();
    fs::write(folder.join("z-orphan.tmp"), b"orphan").unwrap();
    let held = fs::OpenOptions::new()
        .read(true)
        .share_mode(1)
        .open(folder.join("a-locked.tmp"))
        .unwrap();
    let result = svc.sweep();
    let orphan_exists = folder.join("z-orphan.tmp").exists();
    drop(held);
    assert!(result.is_ok(), "{result:?}");
    assert!(!orphan_exists);
}
