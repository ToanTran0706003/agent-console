use super::{
    BackgroundError, BackgroundErrorKind, Result, MAX_ANIMATED_BYTES, MAX_ANIMATED_PIXELS,
    MAX_SIDE, MAX_STATIC_BYTES, MAX_STATIC_PIXELS,
};

#[derive(Debug)]
pub struct ImageInfo {
    pub ext: &'static str,
    pub mime: &'static str,
    pub width: u32,
    pub height: u32,
    pub animated: bool,
}

pub fn inspect(data: &[u8]) -> Result<ImageInfo> {
    let (ext, mime, dimensions) = if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        ("png", "image/png", png(data))
    } else if data.starts_with(b"\xff\xd8\xff") {
        ("jpg", "image/jpeg", jpeg(data))
    } else if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        ("gif", "image/gif", gif(data))
    } else if data.starts_with(b"RIFF") && data.get(8..12) == Some(b"WEBP") {
        ("webp", "image/webp", webp(data))
    } else if data.get(4..8) == Some(b"ftyp") {
        let Some(animated) = avif_brand(data)? else {
            return Err(BackgroundError::new(
                BackgroundErrorKind::Unsupported,
                "unsupported ISO image brand",
            ));
        };
        (
            "avif",
            "image/avif",
            avif(data).map(|(w, h)| (w, h, animated)),
        )
    } else {
        return Err(BackgroundError::new(
            BackgroundErrorKind::Unsupported,
            "unsupported background format",
        ));
    };
    let (width, height, animated) = dimensions.ok_or_else(|| {
        BackgroundError::new(
            BackgroundErrorKind::Corrupt,
            "background header is truncated or invalid",
        )
    })?;
    if width == 0 || height == 0 {
        return Err(BackgroundError::new(
            BackgroundErrorKind::Corrupt,
            "background dimensions must be nonzero",
        ));
    }
    let cap = if animated {
        MAX_ANIMATED_BYTES
    } else {
        MAX_STATIC_BYTES
    };
    if data.len() > cap as usize {
        return Err(BackgroundError::too_big(cap, data.len() as u64));
    }
    let limit = if animated {
        MAX_ANIMATED_PIXELS
    } else {
        MAX_STATIC_PIXELS
    };
    let pixels = u64::from(width) * u64::from(height);
    if width > MAX_SIDE || height > MAX_SIDE || pixels > u64::from(limit) {
        return Err(BackgroundError {limit:Some(limit), actual:Some(pixels.min(u64::from(u32::MAX)) as u32), width:Some(width), height:Some(height), ..BackgroundError::new(BackgroundErrorKind::TooManyPixels,format!("background is {width} x {height} ({pixels} pixels); limit is {limit} pixels and {MAX_SIDE} per side"))});
    }
    Ok(ImageInfo {
        ext,
        mime,
        width,
        height,
        animated,
    })
}

// All offsets originate in checked slices; container sizes can never wrap a cursor.
fn be32(data: &[u8]) -> Option<u32> {
    Some(u32::from_be_bytes(data.get(..4)?.try_into().ok()?))
}
fn le24(data: &[u8]) -> Option<u32> {
    let d = data.get(..3)?;
    Some(u32::from(d[0]) | (u32::from(d[1]) << 8) | (u32::from(d[2]) << 16))
}
fn le16(data: &[u8]) -> Option<u32> {
    Some(u32::from(u16::from_le_bytes(
        data.get(..2)?.try_into().ok()?,
    )))
}
fn le32(data: &[u8]) -> Option<u32> {
    Some(u32::from_le_bytes(data.get(..4)?.try_into().ok()?))
}

fn png(data: &[u8]) -> Option<(u32, u32, bool)> {
    if be32(data.get(8..)?)? != 13 || data.get(12..16)? != b"IHDR" {
        return None;
    }
    data.get(..33)?;
    let width = be32(data.get(16..)?)?;
    let height = be32(data.get(20..)?)?;
    let mut rest = data.get(33..)?;
    let mut animated = false;
    while !rest.is_empty() {
        let size = usize::try_from(be32(rest)?).ok()?;
        let kind = rest.get(4..8)?;
        let end = 12usize.checked_add(size)?;
        let chunk = rest.get(8..8usize.checked_add(size)?)?;
        rest.get(..end)?;
        if kind == b"acTL" {
            if chunk.len() != 8 {
                return None;
            }
            animated = be32(chunk)? > 1;
        }
        if kind == b"IDAT" {
            return Some((width, height, animated));
        }
        if kind == b"IEND" {
            return None;
        }
        rest = rest.get(end..)?;
    }
    None
}

fn jpeg(data: &[u8]) -> Option<(u32, u32, bool)> {
    let mut rest = data.get(2..)?;
    while !rest.is_empty() {
        if *rest.first()? != 0xff {
            return None;
        }
        while rest.first() == Some(&0xff) {
            rest = rest.get(1..)?;
        }
        let marker = *rest.first()?;
        rest = rest.get(1..)?;
        if matches!(marker, 0xd9 | 0xda | 0x00) {
            return None;
        }
        if matches!(marker, 0x01 | 0xd0..=0xd7) {
            continue;
        }
        let size = usize::from(u16::from_be_bytes(rest.get(..2)?.try_into().ok()?));
        if size < 2 {
            return None;
        }
        let segment = rest.get(..size)?;
        if matches!(marker,0xc0..=0xc3|0xc5..=0xc7|0xc9..=0xcb|0xcd..=0xcf) {
            let h = u32::from(u16::from_be_bytes(segment.get(3..5)?.try_into().ok()?));
            let w = u32::from(u16::from_be_bytes(segment.get(5..7)?.try_into().ok()?));
            let components = usize::from(*segment.get(7)?);
            if components == 0 || size != 8 + 3 * components {
                return None;
            }
            return Some((w, h, false));
        }
        rest = rest.get(size..)?;
    }
    None
}

fn gif_subblocks(mut rest: &[u8]) -> Option<&[u8]> {
    loop {
        let size = usize::from(*rest.first()?);
        rest = rest.get(1..)?;
        rest = rest.get(size..)?;
        if size == 0 {
            return Some(rest);
        }
    }
}
fn gif(data: &[u8]) -> Option<(u32, u32, bool)> {
    let mut width = le16(data.get(6..)?)?;
    let mut height = le16(data.get(8..)?)?;
    let packed = *data.get(10)?;
    let mut rest = data.get(13..)?;
    if packed & 0x80 != 0 {
        rest = rest.get((3usize * (1usize << ((packed & 7) + 1)))..)?;
    }
    let mut frames = 0usize;
    loop {
        let kind = *rest.first()?;
        rest = rest.get(1..)?;
        match kind {
            0x3b => return (frames > 0).then_some((width, height, frames > 1)),
            0x21 => {
                rest = gif_subblocks(rest.get(1..)?)?;
            }
            0x2c => {
                let left = le16(rest)?;
                let top = le16(rest.get(2..)?)?;
                let w = le16(rest.get(4..)?)?;
                let h = le16(rest.get(6..)?)?;
                if w == 0 || h == 0 {
                    return None;
                }
                width = width.max(left + w);
                height = height.max(top + h);
                let packed = *rest.get(8)?;
                rest = rest.get(9..)?;
                if packed & 0x80 != 0 {
                    rest = rest.get((3usize * (1usize << ((packed & 7) + 1)))..)?;
                }
                let lzw = *rest.first()?;
                if !(2..=8).contains(&lzw) {
                    return None;
                }
                rest = gif_subblocks(rest.get(1..)?)?;
                frames += 1;
            }
            _ => return None,
        }
    }
}

fn webp(data: &[u8]) -> Option<(u32, u32, bool)> {
    let end = usize::try_from(le32(data.get(4..)?)?)
        .ok()?
        .checked_add(8)?;
    let mut rest = data.get(12..end)?;
    while !rest.is_empty() {
        let kind = rest.get(..4)?;
        let size = usize::try_from(le32(rest.get(4..)?)?).ok()?;
        let next = 8usize.checked_add(size)?.checked_add(size % 2)?;
        let chunk = rest.get(8..8usize.checked_add(size)?)?;
        rest.get(..next)?;
        match kind {
            b"VP8X" => {
                if chunk.len() != 10 {
                    return None;
                }
                return Some((
                    le24(chunk.get(4..)?)? + 1,
                    le24(chunk.get(7..)?)? + 1,
                    chunk[0] & 2 != 0,
                ));
            }
            b"VP8 " => {
                if chunk.get(3..6)? != b"\x9d\x01\x2a" || chunk[0] & 1 != 0 {
                    return None;
                }
                return Some((
                    le16(chunk.get(6..)?)? & 0x3fff,
                    le16(chunk.get(8..)?)? & 0x3fff,
                    false,
                ));
            }
            b"VP8L" => {
                if chunk.first() != Some(&0x2f) {
                    return None;
                }
                let bits = le32(chunk.get(1..)?)?;
                if bits >> 29 != 0 {
                    return None;
                }
                return Some(((bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1, false));
            }
            _ => (),
        }
        rest = rest.get(next..)?;
    }
    None
}

/// ISO boxes: 32/64-bit lengths and size-to-end, always within the parent slice.
fn next_box(data: &[u8]) -> Option<(&[u8], &[u8], &[u8])> {
    let size = be32(data)?;
    let kind = data.get(4..8)?;
    let (size, header) = match size {
        0 => (data.len(), 8usize),
        1 => (
            usize::try_from(u64::from_be_bytes(data.get(8..16)?.try_into().ok()?)).ok()?,
            16,
        ),
        n => (usize::try_from(n).ok()?, 8),
    };
    if size < header {
        return None;
    }
    Some((kind, data.get(header..size)?, data.get(size..)?))
}
fn avif_brand(data: &[u8]) -> Result<Option<bool>> {
    let corrupt = || {
        BackgroundError::new(
            BackgroundErrorKind::Corrupt,
            "AVIF ftyp header is truncated or invalid",
        )
    };
    let (_, ftyp, _) = next_box(data).ok_or_else(corrupt)?;
    if ftyp.len() < 8 || (ftyp.len() - 8) % 4 != 0 {
        return Err(corrupt());
    }
    let mut supported = false;
    let mut animated = false;
    for brand in std::iter::once(&ftyp[..4]).chain(ftyp[8..].chunks_exact(4)) {
        supported |= brand == b"avif" || brand == b"avis";
        animated |= brand == b"avis";
    }
    Ok(supported.then_some(animated))
}
fn avif(mut data: &[u8]) -> Option<(u32, u32)> {
    let mut size = None;
    while !data.is_empty() {
        let (kind, body, rest) = next_box(data)?;
        data = rest;
        if kind != b"meta" {
            continue;
        }
        let mut meta = body.get(4..)?;
        while !meta.is_empty() {
            let (kind, mut iprp, rest) = next_box(meta)?;
            meta = rest;
            if kind != b"iprp" {
                continue;
            }
            while !iprp.is_empty() {
                let (kind, mut ipco, rest) = next_box(iprp)?;
                iprp = rest;
                if kind != b"ipco" {
                    continue;
                }
                while !ipco.is_empty() {
                    let (kind, ispe, rest) = next_box(ipco)?;
                    ipco = rest;
                    if kind != b"ispe" {
                        continue;
                    }
                    let w = be32(ispe.get(4..)?)?;
                    let h = be32(ispe.get(8..)?)?;
                    if w == 0 || h == 0 {
                        return None;
                    }
                    let (old_w, old_h) = size.unwrap_or((0u32, 0u32));
                    // Preserve the dimension pair of the largest property; do not combine
                    // width from one image with height from another. Any excessive side
                    // still has priority so a narrow strip cannot evade MAX_SIDE.
                    let candidate = (w > MAX_SIDE || h > MAX_SIDE, u64::from(w) * u64::from(h));
                    let previous = (
                        old_w > MAX_SIDE || old_h > MAX_SIDE,
                        u64::from(old_w) * u64::from(old_h),
                    );
                    if candidate > previous {
                        size = Some((w, h));
                    }
                }
            }
        }
    }
    size
}
