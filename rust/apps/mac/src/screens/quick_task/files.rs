//! The files that go with the prompt. T3's CLI can't send attachments, so each is copied into Clawban's own folder and the
//! prompt says where it is.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use clawban_engine::ports::Openable;
use clawban_integrations::rex::private_files::{self, private_folder};
use clawban_integrations::t3::transcript::{file_marker, image_marker};
use clawban_kit::composer::Attachment;
use rune::{ClipboardContent, Tx};

use super::state::Added;
use crate::shell::state::AppState;

const PICTURES: [&str; 11] = [
    "png", "jpg", "jpeg", "gif", "webp", "heic", "heif", "tiff", "tif", "bmp", "svg",
];

pub fn is_picture(path: &Path) -> bool {
    let kind = path.extension().and_then(|kind| kind.to_str());
    kind.is_some_and(|kind| PICTURES.contains(&kind.to_lowercase().as_str()))
}

/// The prompt as the agent gets it: what was typed, and a line for each file. Files alone are asked to be looked at.
pub fn message_text<'a>(typed: &str, files: impl IntoIterator<Item = &'a Path>) -> String {
    let typed = typed.trim();
    let files: Vec<_> = files.into_iter().collect();
    if files.is_empty() {
        return typed.to_owned();
    }
    let what = if files.iter().all(|file| is_picture(file)) {
        "image"
    } else {
        "file"
    };
    let body = match (typed, files.len()) {
        ("", 1) => format!("Please look at the attached {what}."),
        ("", _) => format!("Please look at the attached {what}s."),
        (typed, _) => typed.to_owned(),
    };
    let markers = files.iter().map(|file| {
        if is_picture(file) {
            image_marker(file)
        } else {
            file_marker(file)
        }
    });
    let markers: Vec<_> = markers.collect();
    format!("{body}\n\n{}", markers.join("\n"))
}

/// A folder of its own in `attachments`, so that the agent sees `report.pdf` and no two files are in each other's way.
fn new_folder(attachments: &Path) -> io::Result<PathBuf> {
    private_folder(attachments).map_err(io::Error::other)?;
    let folder = tempfile::Builder::new()
        .prefix("")
        .tempdir_in(attachments)?;
    Ok(folder.keep())
}

pub fn copied(from: &Path, attachments: &Path) -> io::Result<PathBuf> {
    let from = fs::canonicalize(from)?;
    let name = from.file_name().filter(|_| from.is_file());
    let name = name.ok_or_else(|| io::Error::other("it isn't a file"))?;
    let path = new_folder(attachments)?.join(name);
    fs::copy(&from, &path)?;
    Ok(path)
}

pub fn pasted(bytes: &[u8], attachments: &Path) -> io::Result<PathBuf> {
    let path = new_folder(attachments)?.join("image.png");
    private_files::write(&path, bytes).map_err(io::Error::other)?;
    Ok(path)
}

fn added(path: PathBuf, name: String) -> Added {
    Added {
        shown: Attachment {
            name,
            picture: None,
            is_image: is_picture(&path),
        },
        path,
    }
}

impl AppState {
    pub fn attachments_folder(&self) -> PathBuf {
        self.place.root.path().join("attachments")
    }

    pub(super) fn attach_files(&mut self, files: Vec<PathBuf>, tx: &mut Tx) {
        let folder = self.attachments_folder();
        let copy = move || {
            let copy = |file: PathBuf| {
                let name = file.file_name().unwrap_or_default().to_string_lossy();
                let name = name.into_owned();
                match copied(&file, &folder) {
                    Ok(path) => Ok(added(path, name)),
                    Err(why) => Err(format!("Couldn't attach {name}: {why}")),
                }
            };
            files.into_iter().map(copy).collect()
        };
        self.in_background(copy, Self::attached, tx);
    }

    fn attached(&mut self, files: Vec<Result<Added, String>>, tx: &mut Tx) {
        for file in files {
            match file {
                Ok(file) => self.new_session_mut().files.push(file),
                Err(why) => self.warn(why, tx),
            }
        }
        // They may arrive after the sheet was closed.
        if self.sheet.is_none() {
            self.discard_files(tx);
        }
    }

    /// Takes files and pictures from a paste; its text is the box's.
    pub(super) fn paste_into_session(&mut self, content: &ClipboardContent, tx: &mut Tx) -> bool {
        if !content.files().is_empty() {
            self.attach_files(content.files().to_vec(), tx);
            return true;
        }
        // A copied cell or web page brings a picture of itself along with its text.
        let picture = content.image().filter(|_| content.text().is_empty());
        let Some(picture) = picture else {
            return false;
        };
        let (bytes, folder) = (picture.png().to_vec(), self.attachments_folder());
        let write = move || {
            let written = pasted(&bytes, &folder);
            let file = written.map(|path| added(path, "image.png".to_owned()));
            vec![file.map_err(|why| format!("Couldn't attach the picture: {why}"))]
        };
        self.in_background(write, Self::attached, tx);
        true
    }

    pub(super) fn open_attached(&mut self, at: usize, tx: &mut Tx) {
        let file = self.new_session().and_then(|new| new.files.get(at));
        let Some(path) = file.map(|file| file.path.clone()) else {
            return;
        };
        self.open_on_mac(&Openable::File(path), tx);
    }

    pub(super) fn remove_attached(&mut self, at: usize, tx: &mut Tx) {
        let files = &mut self.new_session_mut().files;
        if at < files.len() {
            let file = files.remove(at);
            self.delete_copies(vec![file], tx);
        }
    }

    /// Files that were never sent go with the sheet.
    pub(super) fn discard_files(&mut self, tx: &mut Tx) {
        let new = self.new_session_mut();
        let files = std::mem::take(&mut new.files);
        if !new.started {
            self.delete_copies(files, tx);
        }
    }

    fn delete_copies(&mut self, files: Vec<Added>, tx: &mut Tx) {
        if files.is_empty() {
            return;
        }
        let folder = self.attachments_folder();
        let delete = move || {
            for file in files {
                // Only Clawban's own copies.
                if file.path.starts_with(&folder) {
                    let _ = fs::remove_file(&file.path);
                    // Its own folder, which is empty now.
                    let _ = file.path.parent().map(fs::remove_dir);
                }
            }
        };
        self.in_background(delete, |_, (), _| {}, tx);
    }
}
