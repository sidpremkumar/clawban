//! The files a pull request changes: their tree on the left, and every diff in one column.

use std::collections::{HashMap, HashSet};

use clawban_domain::pr::ids::PrId;
use clawban_engine::command::ReviewEdit;
use clawban_integrations::github::diff::Side;
use clawban_integrations::github::review::{ChangedFile, FileStatus, Thread};
use clawban_integrations::github::tree::{self, Node, NodeKind};
use clawban_kit::effects::spinner;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{MEDIUM, SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{Button, ErrorState, Field, LoadingState, counted, rule};
use rune::{El, Key, KeyEvent, ScrollSpec, TextEdit, Tx, col, el, row};

use super::parts::{Page, lit};
use super::state::{Cursor, Pull, Tab};
use super::{diff, words};
use crate::screens::prs::advice;
use crate::screens::prs::parts::size;
use crate::shell::state::AppState;

const TREE_WIDTH: f32 = 270.0;
/// The least width a diff can be read at beside the files. In less, they go above it.
const DIFF_LEAST: f32 = 320.0;
const TREE_HEIGHT: f32 = 220.0;
pub const TREE: &str = "review-files";
pub const DIFFS: &str = "review-diffs";
const FILTER: &str = "review-file-filter";

pub fn node_key(path: &str) -> String {
    format!("file-row-{path}")
}

fn is_stacked(page: &Page<'_>) -> bool {
    page.width < TREE_WIDTH + DIFF_LEAST
}

pub fn view(page: &Page<'_>) -> El {
    let theme = page.theme;
    let viewed = page.app.viewed_files(page.pr);
    let threads = by_file(&page.detail.threads);
    let marks = (&viewed, &threads);
    let (side, diffs) = (side(page, marks), diffs(page, marks));
    if is_stacked(page) {
        return col()
            .w_full()
            .h_full()
            .child(side)
            .child(rule(theme))
            .child(el().w_full().grow(1.0).min_h(0.0).child(diffs));
    }
    row()
        .w_full()
        .h_full()
        .child(side)
        .child(el().w(1.0).h_full().fill(theme.p.hairline.color()))
        .child(el().grow(1.0).min_w(0.0).h_full().child(diffs))
}

/// The files that are marked viewed, and the review threads of each file.
type Marks<'a> = (&'a HashSet<String>, &'a HashMap<&'a str, Vec<&'a Thread>>);

/// Every file's diff, each folding by its header.
fn diffs(page: &Page<'_>, (viewed, threads): Marks<'_>) -> El {
    let (theme, pull) = (page.theme, page.pull);
    let middle = |child: El| el().w_full().h_full().center().child(child);
    if pull.files.is_empty() {
        if let Some(why) = &pull.files_error {
            let pr = page.pr.clone();
            let again = Button::secondary("Try Again")
                .key("review-files-retry")
                .on_press(move |app: &mut AppState, tx| app.read_files(&pr, true, tx));
            let error = ErrorState::new("Couldn't read the files").reason(advice(page.app, why));
            return middle(error.retry(again).build(theme));
        }
        if pull.is_reading_files || pull.files_at.is_none() {
            return middle(LoadingState::Spinner("Reading the files".to_owned()).build(theme));
        }
        return middle(theme.text("No changed files", TypeRole::Body, theme.p.text_faint));
    }
    let beside = if is_stacked(page) {
        0.0
    } else {
        TREE_WIDTH + 1.0
    };
    let width = page.width - beside - 24.0;
    let cards = pull.files.iter();
    let cards = cards.map(|file| {
        let threads = threads
            .get(file.path.as_str())
            .map_or(&[][..], Vec::as_slice);
        diff::card(page, file, (viewed.contains(&file.path), threads), width)
    });
    col()
        .key(DIFFS)
        .role("region")
        .label("Changes")
        .w_full()
        .h_full()
        .scroll(ScrollSpec::default())
        .child(col().w_full().gap(12.0).padding(12.0).children(cards))
}

/// The folders that are folded. What is typed looks into all of them.
fn folded(pull: &Pull) -> HashSet<String> {
    if pull.filter.text.is_empty() {
        pull.folded_folders.clone()
    } else {
        HashSet::new()
    }
}

/// The review threads of each file.
fn by_file(threads: &[Thread]) -> HashMap<&str, Vec<&Thread>> {
    let mut out: HashMap<&str, Vec<&Thread>> = HashMap::new();
    for thread in threads {
        out.entry(&thread.path).or_default().push(thread);
    }
    out
}

fn side(page: &Page<'_>, (viewed, threads): Marks<'_>) -> El {
    let (theme, p, pull) = (page.theme, &page.theme.p, page.pull);
    let nodes = pull.tree.nodes(&pull.files, &pull.filter.text);
    let rows = tree::rows(&nodes, &folded(pull));
    let at = pull.tree_at.as_ref().or(pull.file.as_ref());
    let rows = rows.into_iter().map(|(node, depth)| {
        let is_picked = at == Some(&node.path);
        let count = threads.get(node.path.as_str()).map_or(0, Vec::len);
        node_row(page, node, depth, (is_picked, count), viewed)
    });
    let cut = pull.is_cut.then(|| {
        row()
            .center_y()
            .gap(5.0)
            .padding(8.0)
            .role("status")
            .child(glyph(theme, &icons::WARNING, TypeRole::Meta, p.amber_text))
            .child(theme.text(
                "Showing the first 500 files only.",
                TypeRole::Meta,
                p.amber_text,
            ))
    });
    let has_files = !pull.files.is_empty();
    let list = col()
        .key(TREE)
        .role("tree")
        .label("Changed files")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .focusable(true)
        .no_focus_ring()
        .active_descendant(at.map(|path| node_key(path)).unwrap_or_default())
        .on_key(keys)
        .scroll(ScrollSpec::default())
        .child(col().w_full().gap(1.0).py(4.0).children(rows));
    let side = if is_stacked(page) {
        col().w_full().h(TREE_HEIGHT)
    } else {
        col().w(TREE_WIDTH).h_full()
    };
    side.shrink_by(0.0)
        .fill(p.sidebar.color())
        .child(filter(page))
        .children(has_files.then(|| totals(theme, &pull.files, viewed)))
        .child(rule(theme))
        .children(cut)
        .child(list)
}

fn filter(page: &Page<'_>) -> El {
    let (theme, edit) = (page.theme, &page.pull.filter);
    let (edits, leaves, clears, reads) = (
        page.pr.clone(),
        page.pr.clone(),
        page.pr.clone(),
        page.pr.clone(),
    );
    let field = Field::new("Filter files", edit)
        .key(FILTER)
        .placeholder("Filter files")
        .role(TypeRole::Meta)
        .on_edit(move |app: &mut AppState| &mut app.pull_mut(&edits).filter)
        .on_escape(move |app: &mut AppState, tx| {
            app.pull_mut(&leaves).filter = TextEdit::default();
            tx.focus(TREE, true);
        })
        .on_submit(|_: &mut AppState, tx| tx.focus(TREE, true));
    let clear = (!edit.text.is_empty()).then(|| {
        Button::icon(&icons::XMARK_CIRCLE_FILL, "Clear the filter")
            .key("review-file-filter-clear")
            .on_press(move |app: &mut AppState, tx| {
                app.pull_mut(&clears).filter = TextEdit::default();
                tx.focus(FILTER, true);
            })
            .build(theme)
    });
    let busy = page.pull.is_reading_files.then(|| {
        row()
            .role("status")
            .label("Reading the files")
            .busy(true)
            .child(spinner(theme.p.text_dim.color(), theme.t.scaled(10.0), 1.5))
    });
    let again = Button::icon(&icons::ARROW_CLOCKWISE, "Read the files again")
        .key("review-files-refresh")
        .on_press(move |app: &mut AppState, tx| app.read_files(&reads, true, tx));
    row()
        .w_full()
        .center_y()
        .gap(4.0)
        .px(8.0)
        .py(7.0)
        .child(el().grow(1.0).min_w(0.0).child(field.build(theme)))
        .children(clear)
        .children(busy)
        .child(again.build(theme))
}

fn totals(theme: &Theme, files: &[ChangedFile], viewed: &HashSet<String>) -> El {
    let p = &theme.p;
    let seen = files
        .iter()
        .filter(|file| viewed.contains(&file.path))
        .count();
    let count = counted(files.len(), "file");
    row()
        .w_full()
        .gap(6.0)
        .px(10.0)
        .pb(6.0)
        .child(theme.text(count, TypeRole::Mono, p.text_dim))
        .child(theme.text(format!("{seen} viewed"), TypeRole::Mono, p.text_faint))
        .child(el().grow(1.0))
        .child(size(
            theme,
            files.iter().map(|file| file.additions).sum(),
            files.iter().map(|file| file.deletions).sum(),
        ))
}

fn node_row(
    page: &Page<'_>,
    node: &Node,
    depth: usize,
    (is_picked, threads): (bool, usize),
    viewed: &HashSet<String>,
) -> El {
    let (theme, path) = (page.theme, node.path.clone());
    let indent = f32::from(u8::try_from(depth).unwrap_or(u8::MAX)) * 12.0 + 8.0;
    let is_folded = page.pull.folded_folders.contains(&path);
    let level = u32::try_from(depth + 1).unwrap_or(1);
    let mut line = lit(theme, row(), is_picked)
        .key(node_key(&path))
        .role("treeitem")
        .level(level)
        .checked(is_picked)
        .help(path.clone())
        .hover_group()
        .center_y()
        .gap(5.0)
        .mx(4.0)
        .pl(indent)
        .pr(8.0)
        .py(3.5)
        .radius(radius::SM);
    line = match &node.kind {
        NodeKind::File(file) => {
            let is_viewed = viewed.contains(&file.path);
            line.label(spoken(file, is_viewed, threads))
                .children(file_parts(
                    theme,
                    node,
                    file,
                    (is_picked, is_viewed, threads),
                ))
        }
        NodeKind::Folder(_) => {
            let folders = page.pull.tree.folders(&page.pull.files);
            let all = folders.get(&path).map_or(&[][..], Vec::as_slice);
            let seen = all.iter().filter(|path| viewed.contains(*path)).count();
            line.label(format!("{}, {seen} of {} viewed", node.name, all.len()))
                .expanded(!is_folded)
                .children(folder_parts(page, node, is_folded, (seen, all.len())))
        }
    };
    let is_folder = node.is_folder();
    line.on_press(move |app: &mut AppState, tx: &mut Tx| {
        if app.is_mention(|| words::of_file(&path), tx) {
            return;
        }
        tx.focus(TREE, false);
        if is_folder {
            app.fold_folder(&path);
        } else {
            app.show_file(&path, None, tx);
        }
    })
}

fn spoken(file: &ChangedFile, is_viewed: bool, threads: usize) -> String {
    let status = match file.status {
        FileStatus::Added => "added",
        FileStatus::Removed => "deleted",
        FileStatus::Renamed => "renamed",
        FileStatus::Modified => "changed",
    };
    let mut out = format!("{}, {status}", file.path);
    if is_viewed {
        out.push_str(", viewed");
    }
    if threads > 0 {
        out.push_str(", ");
        out.push_str(&counted(threads, "review thread"));
    }
    out
}

/// "3" beside a bubble.
pub fn thread_count(theme: &Theme, count: usize) -> Option<El> {
    let ink = theme.p.accent;
    (count > 0).then(|| {
        row()
            .center_y()
            .gap(2.0)
            .shrink_by(0.0)
            .child(glyph(theme, &icons::BUBBLE_TEXT, TypeRole::Micro, ink))
            .child(theme.text(count.to_string(), TypeRole::Mono, ink))
    })
}

fn file_parts(
    theme: &Theme,
    node: &Node,
    file: &ChangedFile,
    (is_picked, is_viewed, threads): (bool, bool, usize),
) -> Vec<El> {
    let p = &theme.p;
    let weight = if is_picked { SEMIBOLD } else { MEDIUM };
    let ink = if is_viewed { p.text_faint } else { p.text };
    let name = theme.styled(&node.name, theme.t.font_weight(TypeRole::Meta, weight), ink);
    let status = match file.status {
        FileStatus::Added => p.green,
        FileStatus::Removed => p.red_text,
        FileStatus::Renamed | FileStatus::Modified => p.text_faint,
    };
    let mark = glyph(theme, &icons::DOCUMENT, TypeRole::Micro, p.text_faint);
    let seen = is_viewed.then(|| glyph(theme, &icons::CHECKMARK, TypeRole::Micro, p.green));
    let letter = theme.strong(file.status.letter().to_string(), TypeRole::Mono, status);
    let mut out = vec![
        mark.shrink_by(0.0),
        name.truncate().shrink().min_w(0.0),
        el().grow(1.0).min_w(4.0),
    ];
    out.extend(thread_count(theme, threads));
    out.extend(seen);
    out.push(letter.shrink_by(0.0));
    out
}

fn folder_parts(
    page: &Page<'_>,
    node: &Node,
    is_folded: bool,
    (seen, all): (usize, usize),
) -> Vec<El> {
    let (theme, p) = (page.theme, &page.theme.p);
    let fold = if is_folded {
        &icons::CHEVRON_RIGHT
    } else {
        &icons::CHEVRON_DOWN
    };
    let mut out = vec![
        glyph(theme, fold, TypeRole::Micro, p.text_faint).shrink_by(0.0),
        glyph(theme, &icons::FOLDER, TypeRole::Micro, p.text_faint).shrink_by(0.0),
        theme
            .text(&node.name, TypeRole::Meta, p.text_dim)
            .truncate()
            .shrink()
            .min_w(0.0),
        el().grow(1.0).min_w(4.0),
    ];
    let is_all = seen == all;
    if seen > 0 && !is_all {
        out.push(theme.text(format!("{seen}/{all}"), TypeRole::Mono, p.text_faint));
    }
    let (icon, ink, words) = if is_all {
        let words = "Mark the files in this folder not viewed";
        (&icons::CHECK_CIRCLE_FILL, p.green, words)
    } else {
        let words = "Mark every file in this folder viewed";
        (&icons::CIRCLE, p.text_faint, words)
    };
    let path = node.path.clone();
    let mark = el()
        .key(format!("folder-viewed-{path}"))
        .role("button")
        .label(format!("{words}: {path}"))
        .help(words)
        .shrink_by(0.0)
        .on_press(move |app: &mut AppState, tx: &mut Tx| app.toggle_viewed(&path, tx))
        .child(glyph(theme, icon, TypeRole::Meta, ink));
    out.push(if seen > 0 {
        mark
    } else {
        mark.group_opacity(0.0, 1.0)
    });
    out
}

/// The arrows move through the tree, left and right fold a folder, Return shows a file and Space marks it viewed.
fn keys(app: &mut AppState, event: &KeyEvent, tx: &mut Tx) -> bool {
    let has_mods = event.mods.ctrl || event.mods.alt || event.mods.cmd;
    if tx.focused() != Some(TREE) || has_mods {
        return false;
    }
    let Some(pr) = app.pull_on_show() else {
        return false;
    };
    let pull = app.pull_mut(&pr);
    let nodes = pull.tree.nodes(&pull.files, &pull.filter.text);
    let rows = tree::rows(&nodes, &folded(pull));
    let at = pull.tree_at.as_ref().or(pull.file.as_ref());
    let at = rows.iter().position(|(node, _)| Some(&node.path) == at);
    let last = rows.len().saturating_sub(1);
    let on = at
        .and_then(|at| rows.get(at))
        .map(|(node, _)| (node.path.clone(), node.is_folder()));
    let to = match &event.key {
        Key::Up => at.map_or(0, |at| at.saturating_sub(1)),
        Key::Down => at.map_or(0, |at| (at + 1).min(last)),
        Key::Home => 0,
        Key::End => last,
        Key::Left | Key::Right => {
            let opens = event.key == Key::Right;
            if let Some((path, true)) = on
                && pull.folded_folders.contains(&path) == opens
            {
                app.fold_folder(&path);
            }
            return true;
        }
        Key::Enter => {
            match on {
                Some((path, true)) => app.fold_folder(&path),
                Some((path, false)) => {
                    app.show_file(&path, None, tx);
                }
                None => {}
            }
            return true;
        }
        Key::Text(text) if text == " " => {
            if let Some((path, _)) = on {
                app.toggle_viewed(&path, tx);
            }
            return true;
        }
        _ => return false,
    };
    if let Some((node, _)) = rows.get(to) {
        let path = node.path.clone();
        tx.scroll_into_view_in(TREE, node_key(&path));
        pull.tree_at = Some(path);
    }
    true
}

impl AppState {
    pub(super) fn pull_on_show(&self) -> Option<PrId> {
        self.review_pull(&self.review_board()?)
    }

    fn fold_folder(&mut self, path: &str) {
        let Some(pr) = self.pull_on_show() else {
            return;
        };
        let pull = self.pull_mut(&pr);
        pull.tree_at = Some(path.to_owned());
        if !pull.folded_folders.remove(path) {
            pull.folded_folders.insert(path.to_owned());
        }
    }

    pub(super) fn fold_file(&mut self, path: &str) {
        let Some(pr) = self.pull_on_show() else {
            return;
        };
        let open = &mut self.pull_mut(&pr).open;
        if !open.remove(path) {
            open.insert(path.to_owned());
        }
    }

    /// Goes to a file's diff, or to a line of it. `false` when the pull request doesn't change that file.
    pub(super) fn show_file(&mut self, path: &str, line: Option<u32>, tx: &mut Tx) -> bool {
        let Some(pr) = self.pull_on_show() else {
            return false;
        };
        let pull = self.pull_mut(&pr);
        if !pull.files.iter().any(|file| file.path == path) {
            return false;
        }
        pull.tab = Tab::Files;
        pull.file = Some(path.to_owned());
        pull.tree_at = None;
        pull.open.insert(path.to_owned());
        let anchor = line.map(|line| (Side::Right, line));
        let at = pull.diffs.get(path).and_then(|rows| {
            let anchor = anchor?;
            rows.iter().position(|row| row.anchor() == Some(anchor))
        });
        if let Some(at) = at {
            pull.show_row(path, at);
            pull.cursor = Some(Cursor {
                path: path.to_owned(),
                from: at,
                at,
            });
            tx.scroll_center(diff::row_key(path, at));
        } else {
            tx.scroll_into_view_in(DIFFS, diff::header_key(path));
        }
        tx.scroll_into_view_in(TREE, node_key(path));
        true
    }

    /// Goes to the file before or after another one.
    pub(super) fn step_file(&mut self, from: &str, is_back: bool, tx: &mut Tx) {
        let Some(pr) = self.pull_on_show() else {
            return;
        };
        let files = &self.pull_mut(&pr).files;
        let at = files.iter().position(|file| file.path == from);
        let to = at.and_then(|at| {
            if is_back {
                at.checked_sub(1)
            } else {
                Some(at + 1)
            }
        });
        let path = to
            .and_then(|to| files.get(to))
            .map(|file| file.path.clone());
        if let Some(path) = path {
            self.show_file(&path, None, tx);
            tx.focus_when_shown(diff::header_key(&path), true);
        }
    }

    /// Marks a file, or every file of a folder, viewed, which folds them. When all are already, it takes that back.
    pub(super) fn toggle_viewed(&mut self, path: &str, tx: &mut Tx) {
        let Some(pr) = self.pull_on_show() else {
            return;
        };
        let mut viewed = self.viewed_files(&pr);
        let pull = self.pull_mut(&pr);
        let folders = pull.tree.folders(&pull.files);
        let paths = folders.get(path).cloned();
        let paths = paths.unwrap_or_else(|| vec![path.to_owned()]);
        if paths.iter().all(|path| viewed.contains(path)) {
            viewed.retain(|path| !paths.contains(path));
            pull.open.extend(paths);
        } else {
            pull.open.retain(|path| !paths.contains(path));
            viewed.extend(paths);
        }
        let mut viewed: Vec<String> = viewed.into_iter().collect();
        viewed.sort();
        self.edit_review(ReviewEdit::Viewed(pr.to_string(), viewed), tx);
    }
}
