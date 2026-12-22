//! The tree of a pull request's changed files.

use std::collections::{BTreeMap, HashSet};

use super::review::ChangedFile;

/// A folder or a file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Node {
    /// From the root of the repo.
    pub path: String,
    /// The last part of the path; for a folder that holds only one folder, the parts of both (`src/lib`).
    pub name: String,
    pub kind: NodeKind,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NodeKind {
    File(ChangedFile),
    Folder(Vec<Node>),
}

impl Node {
    /// What is in it, for a folder.
    pub fn children(&self) -> &[Self] {
        match &self.kind {
            NodeKind::File(_) => &[],
            NodeKind::Folder(children) => children,
        }
    }

    pub const fn is_folder(&self) -> bool {
        matches!(self.kind, NodeKind::Folder(_))
    }

    /// The files in it, at any depth; 1 for a file.
    pub fn file_count(&self) -> usize {
        match &self.kind {
            NodeKind::File(_) => 1,
            NodeKind::Folder(children) => children.iter().map(Self::file_count).sum(),
        }
    }
}

#[derive(Default)]
struct Folder<'a> {
    folders: BTreeMap<&'a str, Folder<'a>>,
    files: Vec<(&'a str, &'a ChangedFile)>,
}

impl Folder<'_> {
    /// Folders first, then files, each by name.
    fn nodes(self, parent: &str) -> Vec<Node> {
        let path = |name: &str| {
            if parent.is_empty() {
                name.to_owned()
            } else {
                format!("{parent}/{name}")
            }
        };
        let mut folders: Vec<Node> = self
            .folders
            .into_iter()
            .map(|(name, folder)| folder.node(path(name), name))
            .collect();
        let mut files: Vec<Node> = self
            .files
            .into_iter()
            .map(|(name, file)| Node {
                path: path(name),
                name: name.to_owned(),
                kind: NodeKind::File(file.clone()),
            })
            .collect();
        folders.sort_by_key(|n| n.name.to_lowercase());
        files.sort_by_key(|n| n.name.to_lowercase());
        folders.append(&mut files);
        folders
    }

    fn node(self, path: String, name: &str) -> Node {
        let mut children = self.nodes(&path);
        if children.len() == 1 && children[0].is_folder() {
            let mut only = children.remove(0);
            only.name = format!("{name}/{}", only.name);
            return only;
        }
        Node {
            path,
            name: name.to_owned(),
            kind: NodeKind::Folder(children),
        }
    }
}

/// The top level of the tree. A folder that holds nothing but one folder shares its row.
pub fn build(files: &[ChangedFile]) -> Vec<Node> {
    let mut root = Folder::default();
    for file in files {
        let mut folder = &mut root;
        let (parents, name) = file.path.rsplit_once('/').unwrap_or(("", &file.path));
        for part in parents.split('/').filter(|p| !p.is_empty()) {
            folder = folder.folders.entry(part).or_default();
        }
        folder.files.push((name, file));
    }
    root.nodes("")
}

/// The rows to draw, each with its depth, leaving out what is under a folded folder (by path).
pub fn rows<'a>(nodes: &'a [Node], folded: &HashSet<String>) -> Vec<(&'a Node, usize)> {
    fn add<'a>(
        nodes: &'a [Node],
        folded: &HashSet<String>,
        depth: usize,
        out: &mut Vec<(&'a Node, usize)>,
    ) {
        for node in nodes {
            out.push((node, depth));
            if !folded.contains(&node.path) {
                add(node.children(), folded, depth + 1, out);
            }
        }
    }
    let mut out = Vec::new();
    add(nodes, folded, 0, &mut out);
    out
}

/// The files with `query` in their path, ignoring case; all of them for an empty one.
pub fn filtered(files: &[ChangedFile], query: &str) -> Vec<ChangedFile> {
    let query = query.trim().to_lowercase();
    files
        .iter()
        .filter(|f| f.path.to_lowercase().contains(&query))
        .cloned()
        .collect()
}
