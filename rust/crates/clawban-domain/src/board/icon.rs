//! What can be a board's icon.

/// Largest image taken as an icon.
pub const MAX_BYTES: usize = 5 * 1024 * 1024;

/// The kinds of image an icon can be, and a picture from the web.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImageKind {
    Png,
    Jpeg,
    Gif,
    WebP,
}

/// Why an image can't be an icon.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub enum IconError {
    #[error("The image is empty.")]
    Empty,
    #[error("The image is over 5 MB.")]
    TooLarge,
    #[error("That isn't a PNG, JPEG, GIF or WebP image.")]
    UnknownKind,
}

impl ImageKind {
    /// Tells the kind from the first bytes, and refuses what can't be an icon.
    pub fn of(image: &[u8]) -> Result<Self, IconError> {
        if image.is_empty() {
            return Err(IconError::Empty);
        }
        if image.len() > MAX_BYTES {
            return Err(IconError::TooLarge);
        }
        Self::sniff(image).ok_or(IconError::UnknownKind)
    }

    /// The kind `image` starts like, whatever its size.
    pub fn sniff(image: &[u8]) -> Option<Self> {
        match image {
            [0x89, b'P', b'N', b'G', ..] => Some(Self::Png),
            [0xFF, 0xD8, 0xFF, ..] => Some(Self::Jpeg),
            [b'G', b'I', b'F', b'8', ..] => Some(Self::Gif),
            [
                b'R',
                b'I',
                b'F',
                b'F',
                _,
                _,
                _,
                _,
                b'W',
                b'E',
                b'B',
                b'P',
                ..,
            ] => Some(Self::WebP),
            _ => None,
        }
    }

    /// The end of its file name.
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Gif => "gif",
            Self::WebP => "webp",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_first_bytes_tell_the_kind() {
        let kind = |bytes: &[u8]| ImageKind::of(bytes).map(ImageKind::extension);
        assert_eq!(kind(b"\x89PNG\r\n\x1a\n"), Ok("png"));
        assert_eq!(kind(b"\xFF\xD8\xFF\xE0"), Ok("jpg"));
        assert_eq!(kind(b"GIF89a"), Ok("gif"));
        assert_eq!(kind(b"RIFF\0\0\0\0WEBPVP8 "), Ok("webp"));
        assert_eq!(kind(b"RIFF\0\0\0\0WAVE"), Err(IconError::UnknownKind));
        assert_eq!(kind(b"<svg/>"), Err(IconError::UnknownKind));
        assert_eq!(kind(b""), Err(IconError::Empty));
        assert_eq!(kind(&vec![0; MAX_BYTES + 1]), Err(IconError::TooLarge));
    }
}
