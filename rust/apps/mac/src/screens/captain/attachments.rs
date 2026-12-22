//! Files added to a message. Each is copied to Clawban's own folder at once, because T3's command line can't send files:
//! the message carries the path, for the agent to open.

use std::hash::{BuildHasher, Hasher, RandomState};
use std::io;
use std::path::{Path, PathBuf};

use clawban_store::paths::DataRoot;

use super::chat::File;

/// How long the part is that keeps two files of one name apart, dash included.
const PREFIX: usize = 9;

const IMAGES: [&str; 10] = [
    "png", "jpg", "jpeg", "gif", "webp", "heic", "tiff", "tif", "bmp", "svg",
];

pub fn folder(root: &DataRoot) -> PathBuf {
    root.path().join("attachments")
}

fn is_image(path: &Path) -> bool {
    let kind = path.extension().and_then(|kind| kind.to_str());
    kind.is_some_and(|kind| IMAGES.contains(&kind.to_lowercase().as_str()))
}

fn random() -> u64 {
    // Each `RandomState` hashes its own way.
    RandomState::new().build_hasher().finish()
}

/// 16 digits.
pub fn random_hex() -> String {
    format!("{:016x}", random())
}

/// A new place in `folder` for a file of this name.
fn place(folder: &Path, name: &str) -> PathBuf {
    folder.join(format!("{:08X}-{name}", random() >> 32))
}

/// Copies a file under its own name, so the agent sees `report.pdf`. A folder is nothing the agent can read. Blocks.
pub fn copy(folder: &Path, file: &Path) -> io::Result<File> {
    if !std::fs::metadata(file)?.is_file() {
        return Err(io::Error::other("it isn't a file"));
    }
    std::fs::create_dir_all(folder)?;
    let name = file.file_name().unwrap_or_default().to_string_lossy();
    let path = place(folder, &name);
    std::fs::copy(file, &path)?;
    Ok(File {
        is_image: is_image(&path),
        path,
    })
}

/// Keeps a picture that has no file, such as a screenshot on the clipboard. Blocks.
pub fn save_picture(folder: &Path, png: &[u8]) -> io::Result<File> {
    std::fs::create_dir_all(folder)?;
    let path = place(folder, "image.png");
    std::fs::write(&path, png)?;
    Ok(File {
        path,
        is_image: true,
    })
}

/// The name to show: the file's, without what [`copy`] put before it.
pub fn display_name(path: &Path) -> String {
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let own = name.split_at_checked(PREFIX).filter(|(prefix, rest)| {
        let hex = prefix.strip_suffix('-');
        let is_ours = hex.is_some_and(|hex| hex.chars().all(|c| c.is_ascii_hexdigit()));
        is_ours && !rest.is_empty()
    });
    own.map_or(&*name, |(_, rest)| rest).to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_clawbans_own_prefix_is_left_off_a_name() {
        let name = |text: &str| display_name(Path::new(text));
        assert_eq!(name("/a/1A2B3C4D-report.pdf"), "report.pdf");
        assert_eq!(name("/a/quarterly-report.pdf"), "quarterly-report.pdf");
        assert_eq!(name("/a/a.png"), "a.png");
        assert_eq!(name("/a/überübe-x.png"), "überübe-x.png");
    }

    #[test]
    fn a_file_is_copied_under_its_name_and_a_folder_is_not() {
        let dir = tempfile::tempdir().unwrap();
        let from = dir.path().join("report.pdf");
        std::fs::write(&from, "text").unwrap();
        let to = dir.path().join("attachments");
        let file = copy(&to, &from).unwrap();
        assert_eq!(std::fs::read_to_string(&file.path).unwrap(), "text");
        assert_eq!(display_name(&file.path), "report.pdf");
        assert!(!file.is_image);
        assert!(copy(&to, dir.path()).is_err());

        let picture = save_picture(&to, b"png").unwrap();
        assert!(picture.is_image);
        assert_eq!(display_name(&picture.path), "image.png");
    }
}
