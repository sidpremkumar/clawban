//! Pictures from the web: board icons, and the pictures in pull request descriptions and comments.
//!
//! Checked by their first bytes. Whether the whole file decodes only shows when something draws it.

use std::time::Duration;

use super::HttpError;
use super::guarded::{GuardError, GuardedClient, Limits};

/// The largest board icon, downloaded or picked from disk.
pub const MAX_ICON_BYTES: u64 = 5 * 1024 * 1024;

const ICON: Limits = Limits {
    max_bytes: MAX_ICON_BYTES,
    timeout: Duration::from_secs(15),
    max_redirects: 0,
    content_type: "image/",
};

/// GitHub answers for an uploaded picture with a redirect to a signed address, and for `?raw=true` with two.
const PR_IMAGE: Limits = Limits {
    max_bytes: 20 * 1024 * 1024,
    timeout: Duration::from_secs(30),
    max_redirects: 5,
    content_type: "image/",
};

/// A picture's file format.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ImageFormat {
    Png,
    Jpeg,
    Gif,
    WebP,
}

impl ImageFormat {
    /// The format `bytes` start like.
    pub fn sniff(bytes: &[u8]) -> Option<Self> {
        match bytes {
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

    /// The file extension it is saved with.
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Png => "png",
            Self::Jpeg => "jpg",
            Self::Gif => "gif",
            Self::WebP => "webp",
        }
    }
}

/// A picture that passed the checks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Image {
    pub format: ImageFormat,
    pub bytes: Vec<u8>,
}

/// Why there is no picture.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ImageError {
    #[error("The image is empty.")]
    Empty,
    #[error("The image is over {} MB.", .limit / (1024 * 1024))]
    TooLarge { limit: u64 },
    #[error("That isn't a PNG, JPEG, GIF or WebP image.")]
    NotAnImage,
    #[error(transparent)]
    Download(GuardError),
}

impl Image {
    /// Checks `bytes`, from a download or a file.
    pub fn check(bytes: Vec<u8>, limit: u64) -> Result<Self, ImageError> {
        if bytes.is_empty() {
            return Err(ImageError::Empty);
        }
        if bytes.len() as u64 > limit {
            return Err(ImageError::TooLarge { limit });
        }
        let format = ImageFormat::sniff(&bytes).ok_or(ImageError::NotAnImage)?;
        Ok(Self { format, bytes })
    }
}

/// Downloads a board icon.
pub fn board_icon(web: &GuardedClient, url: &str) -> Result<Image, ImageError> {
    download(web, url, &ICON)
}

/// Downloads a picture from a pull request's description or comment.
pub fn pr_image(web: &GuardedClient, url: &str) -> Result<Image, ImageError> {
    download(web, url, &PR_IMAGE)
}

fn download(web: &GuardedClient, url: &str, limits: &Limits) -> Result<Image, ImageError> {
    let bytes = web.get(url, limits).map_err(|error| match error {
        GuardError::Http(HttpError::TooLarge { limit }) => ImageError::TooLarge { limit },
        other => ImageError::Download(other),
    })?;
    Image::check(bytes, limits.max_bytes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_is_known_by_its_first_bytes() {
        let check = |bytes: &[u8]| Image::check(bytes.to_vec(), 64).map(|i| i.format.extension());
        assert_eq!(check(b"\x89PNG\r\n\x1a\n"), Ok("png"));
        assert_eq!(check(b"\xFF\xD8\xFF\xE0"), Ok("jpg"));
        assert_eq!(check(b"GIF89a"), Ok("gif"));
        assert_eq!(check(b"RIFF\0\0\0\0WEBPVP8 "), Ok("webp"));
        assert_eq!(
            check(b"RIFF\0\0\0\0WAVEfmt "),
            Err(ImageError::NotAnImage),
            "RIFF alone is not a picture"
        );
        assert_eq!(check(b"<svg/>"), Err(ImageError::NotAnImage));
        assert_eq!(check(b""), Err(ImageError::Empty));
        assert_eq!(check(&[0x89; 65]), Err(ImageError::TooLarge { limit: 64 }));
        assert_eq!(
            ImageError::TooLarge {
                limit: MAX_ICON_BYTES
            }
            .to_string(),
            "The image is over 5 MB."
        );
    }

    #[test]
    fn neither_download_reaches_this_machine() {
        let web = GuardedClient::new();
        for get in [board_icon, pr_image] {
            let refused = get(&web, "https://127.0.0.1/a.png").unwrap_err();
            assert!(refused.to_string().contains("private"), "{refused}");
        }
    }
}
