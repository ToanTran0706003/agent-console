use serde::{Deserialize, Serialize};
use ts_rs::TS;

pub const MAX_STATIC_BYTES: u32 = 20 * 1024 * 1024;
pub const MAX_ANIMATED_BYTES: u32 = 40 * 1024 * 1024;
pub const MAX_STATIC_PIXELS: u32 = 8_294_400;
pub const MAX_ANIMATED_PIXELS: u32 = 2_073_600;
pub const MAX_SIDE: u32 = 7680;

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
