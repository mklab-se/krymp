//! The image formats krymp reads and writes.

/// An image file format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// PNG: lossless, supports transparency.
    Png,
    /// JPEG: lossy, no transparency.
    Jpg,
    /// HEIF with HEVC (what iPhones call HEIC): lossy, supports transparency.
    Heic,
}

impl Format {
    /// The format a file extension stands for (case-insensitive, no dot).
    pub fn from_extension(ext: &str) -> Option<Self> {
        match ext.to_ascii_lowercase().as_str() {
            "png" => Some(Format::Png),
            "jpg" | "jpeg" => Some(Format::Jpg),
            "heic" | "heif" => Some(Format::Heic),
            _ => None,
        }
    }

    /// The format of image data, judged by its first bytes.
    pub fn detect(data: &[u8]) -> Option<Self> {
        if data.starts_with(b"\x89PNG\r\n\x1a\n") {
            return Some(Format::Png);
        }
        if data.starts_with(b"\xff\xd8\xff") {
            return Some(Format::Jpg);
        }
        if data.len() >= 12 && &data[4..8] == b"ftyp" {
            const BRANDS: [&[u8; 4]; 8] = [
                b"heic", b"heix", b"heim", b"heis", b"hevc", b"hevx", b"mif1", b"msf1",
            ];
            if BRANDS.iter().any(|b| &data[8..12] == *b) {
                return Some(Format::Heic);
            }
        }
        None
    }

    /// The file extension krymp writes for this format.
    pub fn extension(self) -> &'static str {
        match self {
            Format::Png => "png",
            Format::Jpg => "jpg",
            Format::Heic => "heic",
        }
    }

    /// The name shown to people.
    pub fn name(self) -> &'static str {
        match self {
            Format::Png => "PNG",
            Format::Jpg => "JPG",
            Format::Heic => "HEIC",
        }
    }
}
