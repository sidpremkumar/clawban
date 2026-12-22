//! The files beside `workspace.json` that boards refer to: canvas pages and icon images.

use std::path::PathBuf;

use clawban_domain::ids::CanvasId;

use crate::atomic::{self, ReadError, WriteError};
use crate::paths::DataRoot;

const CANVASES: &str = "canvases";
const ICONS: &str = "icons";

/// Why a canvas page can't be read.
#[derive(Debug, thiserror::Error)]
pub enum PageError {
    #[error("The canvas's page is gone.")]
    Gone,
    #[error("The canvas's page isn't text.")]
    NotText,
    #[error(transparent)]
    Read(#[from] ReadError),
}

/// A name that would lead out of its folder.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` can't be a file name")]
pub struct BadName(String);

/// Why a file can't be written.
#[derive(Debug, thiserror::Error)]
pub enum FileError {
    #[error(transparent)]
    Name(#[from] BadName),
    #[error(transparent)]
    Write(#[from] WriteError),
}

/// The data folder's canvas pages and icons. Every call reads or writes the disk, so none belongs on the UI thread.
#[derive(Clone, Debug)]
pub struct Files {
    root: DataRoot,
}

/// Names come from the store's file, so they are checked: one plain file name, and not a hidden one.
fn checked(name: &str) -> Result<&str, BadName> {
    let is_plain = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
    if name.is_empty() || name.starts_with('.') || !name.chars().all(is_plain) {
        return Err(BadName(name.to_owned()));
    }
    Ok(name)
}

impl Files {
    pub const fn new(root: DataRoot) -> Self {
        Self { root }
    }

    /// Where a canvas's page is.
    pub fn canvas_path(&self, id: &CanvasId) -> Result<PathBuf, BadName> {
        let name = format!("{}.html", checked(id.as_str())?);
        Ok(self.root.path().join(CANVASES).join(name))
    }

    pub fn canvas_page(&self, id: &CanvasId) -> Result<String, PageError> {
        let path = self.canvas_path(id).map_err(|_| PageError::Gone)?;
        let bytes = atomic::read(&path)?.ok_or(PageError::Gone)?;
        String::from_utf8(bytes).map_err(|_| PageError::NotText)
    }

    pub fn write_canvas(&self, id: &CanvasId, page: &str) -> Result<(), FileError> {
        let path = self.canvas_path(id)?;
        self.write(CANVASES, &path, page.as_bytes())
    }

    /// Removes a canvas's page. One that isn't there is no problem.
    pub fn remove_canvas(&self, id: &CanvasId) {
        if let Ok(path) = self.canvas_path(id) {
            let _ = std::fs::remove_file(path);
        }
    }

    /// Where an icon's image is.
    pub fn icon_path(&self, name: &str) -> Result<PathBuf, BadName> {
        Ok(self.root.path().join(ICONS).join(checked(name)?))
    }

    pub fn write_icon(&self, name: &str, image: &[u8]) -> Result<(), FileError> {
        let path = self.icon_path(name)?;
        self.write(ICONS, &path, image)
    }

    /// Removes an icon's image. One that isn't there is no problem.
    pub fn remove_icon(&self, name: &str) {
        if let Ok(path) = self.icon_path(name) {
            let _ = std::fs::remove_file(path);
        }
    }

    fn write(&self, folder: &str, path: &std::path::Path, bytes: &[u8]) -> Result<(), FileError> {
        self.root.create()?;
        atomic::create_inner_dir(&self.root.path().join(folder))?;
        Ok(atomic::write(path, bytes)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pages_and_icons_are_written_read_and_removed() {
        let dir = tempfile::tempdir().unwrap();
        let files = Files::new(DataRoot::new(dir.path().join("data")).unwrap());
        let id = CanvasId::from("abc-1");
        assert!(matches!(files.canvas_page(&id), Err(PageError::Gone)));
        files.write_canvas(&id, "<p>hi</p>").unwrap();
        assert_eq!(files.canvas_page(&id).unwrap(), "<p>hi</p>");
        files.remove_canvas(&id);
        files.remove_canvas(&id);
        assert!(matches!(files.canvas_page(&id), Err(PageError::Gone)));
        files.write_icon("a.png", b"png").unwrap();
        assert!(files.icon_path("a.png").unwrap().exists());
        files.remove_icon("a.png");
        assert!(!files.icon_path("a.png").unwrap().exists());
    }

    #[test]
    fn a_name_never_leads_out_of_its_folder() {
        let dir = tempfile::tempdir().unwrap();
        let files = Files::new(DataRoot::new(dir.path().join("data")).unwrap());
        for bad in ["", "..", ".hidden", "../x.png", "a/b.png", "/etc/x", "a\0b"] {
            assert!(files.icon_path(bad).is_err(), "{bad:?}");
            assert!(files.canvas_path(&bad.into()).is_err(), "{bad:?}");
            assert!(files.write_icon(bad, b"x").is_err(), "{bad:?}");
        }
        assert!(!dir.path().join("data").exists(), "nothing was written");
    }
}
