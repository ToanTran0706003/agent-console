#[cfg(windows)]
pub(crate) use win::installed_fonts;
#[cfg(not(windows))]
pub(crate) fn installed_fonts() -> Vec<ac_core::fonts::FontInfo> {
    Vec::new()
}

#[cfg(windows)]
mod win {
    use ac_core::fonts::{covers_vietnamese, tidy_font_list, FontInfo};
    use std::mem::{offset_of, size_of};
    use windows::Win32::Foundation::LPARAM;
    use windows::Win32::Graphics::Gdi::{
        CreateCompatibleDC, CreateFontIndirectW, DeleteDC, DeleteObject, EnumFontFamiliesExW,
        GetFontUnicodeRanges, GetTextFaceW, SelectObject, DEFAULT_CHARSET, GLYPHSET, HDC, HGDIOBJ,
        LOGFONTW, RASTER_FONTTYPE, SYMBOL_CHARSET, TEXTMETRICW, TMPF_FIXED_PITCH, WCRANGE,
    };

    // ponytail: GDI family names (31-char LF_FACESIZE cut; weight families folded by
    // tidy_font_list). DirectWrite families need a new windows feature, i.e. an ARCHITECTURE §1 change.
    pub fn installed_fonts() -> Vec<FontInfo> {
        // SAFETY: this DC and every font are owned on this thread; callback data stays alive
        // through the synchronous enumeration, and selected objects are restored before deletion.
        unsafe {
            let dc = CreateCompatibleDC(None);
            if dc.is_invalid() {
                return Vec::new();
            }
            let mut families: Vec<(LOGFONTW, bool)> = Vec::new();
            let query = LOGFONTW {
                lfCharSet: DEFAULT_CHARSET,
                ..Default::default()
            };
            let enumerated = EnumFontFamiliesExW(
                dc,
                &query,
                Some(collect),
                LPARAM((&mut families as *mut Vec<(LOGFONTW, bool)>) as isize),
                0,
            );
            if enumerated == 0 {
                let _ = DeleteDC(dc);
                return Vec::new();
            }
            let mut fonts = Vec::new();
            for (mut logical, monospace) in families {
                let family = face_name(&logical.lfFaceName);
                if family.is_empty() || family.starts_with('@') {
                    continue;
                }
                logical.lfHeight = -16;
                let font = CreateFontIndirectW(&logical);
                if font.is_invalid() {
                    continue;
                }
                let old = SelectObject(dc, HGDIOBJ(font.0));
                if old.is_invalid() {
                    let _ = DeleteObject(HGDIOBJ(font.0));
                    continue;
                }
                let vietnamese = selected_font_vietnamese(dc, &family);
                let _ = SelectObject(dc, old);
                let _ = DeleteObject(HGDIOBJ(font.0));
                if let Some(vietnamese) = vietnamese {
                    fonts.push(FontInfo {
                        family,
                        monospace,
                        vietnamese,
                    });
                }
            }
            let _ = DeleteDC(dc);
            tidy_font_list(fonts)
        }
    }

    unsafe extern "system" fn collect(
        logical: *const LOGFONTW,
        metrics: *const TEXTMETRICW,
        font_type: u32,
        data: LPARAM,
    ) -> i32 {
        if logical.is_null()
            || metrics.is_null()
            || data.0 == 0
            || font_type == 0
            || font_type & RASTER_FONTTYPE != 0
        {
            return 1;
        }
        // SAFETY: EnumFontFamiliesExW supplies valid LOGFONTW/TEXTMETRICW pointers for this
        // callback and data points at its caller's live Vec until enumeration returns.
        unsafe {
            // shortcut: legacy symbol fonts map letters to pictures; typed names still work, revisit if a safe symbol preview is added.
            if (*logical).lfCharSet == SYMBOL_CHARSET {
                return 1;
            }
            let families = &mut *(data.0 as *mut Vec<(LOGFONTW, bool)>);
            families.push((
                *logical,
                (*metrics).tmPitchAndFamily.0 & TMPF_FIXED_PITCH.0 == 0,
            ));
        }
        1
    }

    fn face_name(name: &[u16]) -> String {
        let end = name.iter().position(|c| *c == 0).unwrap_or(name.len());
        String::from_utf16_lossy(&name[..end])
    }

    unsafe fn selected_font_vietnamese(dc: HDC, expected: &str) -> Option<bool> {
        // SAFETY: dc has the caller's live font selected. The UTF-16 buffer is bounded;
        // the u32 allocation aligns GLYPHSET, and range count is checked against returned bytes.
        unsafe {
            let mut actual = [0u16; 128];
            let length = GetTextFaceW(dc, Some(&mut actual));
            if length <= 0 || length as usize > actual.len() {
                return None;
            }
            if face_name(&actual).to_lowercase() != expected.to_lowercase() {
                return Some(false);
            }
            let size = GetFontUnicodeRanges(dc, None) as usize;
            if size < size_of::<GLYPHSET>() {
                return None;
            }
            let mut buffer = vec![0u32; size.div_ceil(size_of::<u32>())];
            let pointer = buffer.as_mut_ptr().cast::<GLYPHSET>();
            let written = GetFontUnicodeRanges(dc, Some(pointer)) as usize;
            if written < size_of::<GLYPHSET>() || written > size {
                return None;
            }
            let count = (*pointer).cRanges as usize;
            if count > (written - offset_of!(GLYPHSET, ranges)) / size_of::<WCRANGE>() {
                return None;
            }
            let ranges = std::slice::from_raw_parts(
                std::ptr::addr_of!((*pointer).ranges).cast::<WCRANGE>(),
                count,
            );
            let ranges: Vec<_> = ranges
                .iter()
                .map(|range| (u32::from(range.wcLow), u32::from(range.cGlyphs)))
                .collect();
            Some(covers_vietnamese(&ranges))
        }
    }
}
#[cfg(windows)]
#[cfg(test)]
mod tests {
    use super::*;

    // S-VI-17
    #[test]
    fn installed_fonts_reads_windows_fonts() {
        let fonts = installed_fonts();
        assert!(!fonts.is_empty());
        for (family, monospace, vietnamese) in [
            ("Consolas", true, true),
            ("Courier New", true, true),
            ("Lucida Console", true, false),
            ("Arial", false, true),
            ("Segoe UI", false, true),
        ] {
            let font = fonts
                .iter()
                .find(|font| font.family == family)
                .unwrap_or_else(|| panic!("missing {family}"));
            assert_eq!(
                (font.monospace, font.vietnamese),
                (monospace, vietnamese),
                "{family}"
            );
        }
        assert!(fonts.iter().all(|font| !font.family.starts_with('@')));
        for family in [
            "Wingdings",
            "Webdings",
            "Symbol",
            "Marlett",
            "Bookshelf Symbol 7",
        ] {
            assert!(
                fonts.iter().all(|font| font.family != family),
                "symbol font {family} must not be offered"
            );
        }
        assert!(fonts
            .windows(2)
            .all(|pair| pair[0].family.to_lowercase() < pair[1].family.to_lowercase()));
    }
}
