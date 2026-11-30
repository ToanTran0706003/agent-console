use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use ts_rs::TS;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct FontInfo {
    /// Family name as Windows lists it; used as the CSS family name.
    pub family: String,
    pub monospace: bool,
    /// Has every letter of VIETNAMESE_LETTERS.
    pub vietnamese: bool,
}

/// The 134 precomposed (NFC) Vietnamese letters: 67 lower case, then 67 upper case.
pub const VIETNAMESE_LETTERS: &str =
    "àáảãạăằắẳẵặâầấẩẫậđèéẻẽẹêềếểễệìíỉĩịòóỏõọôồốổỗộơờớởỡợùúủũụưừứửữựỳýỷỹỵ\
ÀÁẢÃẠĂẰẮẲẴẶÂẦẤẨẪẬĐÈÉẺẼẸÊỀẾỂỄỆÌÍỈĨỊÒÓỎÕỌÔỒỐỔỖỘƠỜỚỞỠỢÙÚỦŨỤƯỪỨỬỮỰỲÝỶỸỴ";
const STYLE_WORDS: [&str; 13] = [
    "Thin",
    "ExtraLight",
    "Light",
    "SemiLight",
    "Regular",
    "Medium",
    "SemiBold",
    "Semibold",
    "Bold",
    "ExtraBold",
    "Black",
    "Heavy",
    "Condensed",
];

pub fn covers_vietnamese(ranges: &[(u32, u32)]) -> bool {
    VIETNAMESE_LETTERS.chars().all(|letter| {
        let point = letter as u32;
        ranges
            .iter()
            .any(|&(first, count)| point >= first && point - first < count)
    })
}

pub fn tidy_font_list(fonts: Vec<FontInfo>) -> Vec<FontInfo> {
    let mut seen = HashSet::new();
    let mut fonts: Vec<_> = fonts
        .into_iter()
        .filter(|font| !font.family.starts_with('@') && seen.insert(font.family.to_lowercase()))
        .collect();
    fonts.retain(|font| {
        !STYLE_WORDS.iter().any(|style| {
            let suffix = format!(" {}", style.to_lowercase());
            let family = font.family.to_lowercase();
            family
                .strip_suffix(&suffix)
                .is_some_and(|base| seen.contains(base))
        })
    });
    fonts.sort_by_cached_key(|font| font.family.to_lowercase());
    fonts
}
#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    // S-VI-17
    #[test]
    fn vietnamese_letters_are_134_precomposed() {
        let letters: Vec<_> = VIETNAMESE_LETTERS.chars().collect();
        assert_eq!(letters.len(), 134);
        assert_eq!(letters.iter().copied().collect::<HashSet<_>>().len(), 134);
        assert!(letters
            .iter()
            .all(|c| !c.is_ascii() && !('\u{0300}'..='\u{036f}').contains(c)));
    }

    // S-VI-17
    #[test]
    fn covers_vietnamese_needs_every_letter() {
        let all: Vec<_> = VIETNAMESE_LETTERS.chars().map(|c| (c as u32, 1)).collect();
        assert!(covers_vietnamese(&all));
        let missing: Vec<_> = all
            .iter()
            .copied()
            .filter(|(start, _)| *start != 0x1ed7)
            .collect();
        assert!(!covers_vietnamese(&missing));
        assert!(!covers_vietnamese(&[(0, 256)]));
        assert!(!covers_vietnamese(&[]));
        assert!(!covers_vietnamese(&[(u32::MAX, u32::MAX)]));
    }

    // S-VI-17
    #[test]
    fn tidy_font_list_folds_styles_dedupes_and_sorts() {
        let font = |family: &str, vietnamese| FontInfo {
            family: family.into(),
            monospace: true,
            vietnamese,
        };
        let actual = tidy_font_list(vec![
            font("Zed", true),
            font("Consolas", false),
            font("consolas", true),
            font("@Consolas", true),
            font("Consolas Bold", true),
            font("CONSOLAS semibold", true),
            font("Cascadia Code ExtraLight", true),
            font("Cascadia Code", true),
            font("Orphan Bold", true),
            font("Arial", true),
        ]);
        assert_eq!(
            actual.iter().map(|f| f.family.as_str()).collect::<Vec<_>>(),
            vec!["Arial", "Cascadia Code", "Consolas", "Orphan Bold", "Zed"]
        );
        assert!(
            !actual[2].vietnamese,
            "the first duplicate wins, not the richer one"
        );
    }
}
