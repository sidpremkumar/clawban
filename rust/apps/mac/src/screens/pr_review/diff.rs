//! One file of the diff: a header that folds it, its rows, and what was said about them.

use std::collections::HashMap;

use clawban_integrations::github::diff::{Row, RowKind, Side};
use clawban_integrations::github::review::{ChangedFile, DraftComment, Thread};
use clawban_kit::theme::Theme;
use clawban_kit::tokens::{SEMIBOLD, TypeRole, radius};
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{Button, rule};
use rune::{El, Key, KeyEvent, TextEdit, Tx, col, el, row};

use super::files::{DIFFS, thread_count};
use super::parts::Page;
use super::state::{Cursor, Lines, Pull};
use super::{threads, words};
use crate::screens::prs::parts::size;
use crate::shell::state::AppState;
use crate::shell::views::ring;

/// Every row of an open diff is built, so a long one shows in steps.
const FIRST: usize = 200;
const MORE: usize = 300;
/// The room for the two line numbers.
const GUTTER: f32 = 92.0;

pub fn header_key(path: &str) -> String {
    format!("diff-{path}")
}

pub fn rows_key(path: &str) -> String {
    format!("diff-rows-{path}")
}

pub fn row_key(path: &str, at: usize) -> String {
    format!("diff-row-{at}-{path}")
}

impl Pull {
    pub fn limit(&self, path: &str) -> usize {
        self.limits.get(path).copied().unwrap_or(FIRST)
    }

    /// Shows enough of a file's diff to have this row.
    pub fn show_row(&mut self, path: &str, at: usize) {
        if at >= self.limit(path) {
            self.limits.insert(path.to_owned(), at + MORE);
        }
    }

    /// The lines a comment would be for, from where the arrow keys are. It stays on the side they are on now.
    fn lines(&self) -> Option<Lines> {
        let cursor = self.cursor.as_ref()?;
        let rows = self.diffs.get(&cursor.path)?;
        let (side, to) = rows.get(cursor.at)?.anchor()?;
        let (first, last) = (cursor.from.min(cursor.at), cursor.from.max(cursor.at));
        let on_side = rows.get(first..=last)?.iter().filter_map(Row::anchor);
        let mut on_side = on_side.filter(|(s, _)| *s == side).map(|(_, line)| line);
        let from = if cursor.from <= cursor.at {
            on_side.next()
        } else {
            on_side.next_back()
        };
        Some(Lines {
            path: cursor.path.clone(),
            side,
            from: from.unwrap_or(to),
            to,
        })
    }
}

pub fn card(page: &Page<'_>, file: &ChangedFile, is_viewed: bool, width: f32) -> El {
    let (theme, p) = (page.theme, &page.theme.p);
    let is_open = page.pull.open.contains(&file.path);
    let threads: Vec<&Thread> = page
        .detail
        .threads
        .iter()
        .filter(|t| t.path == file.path)
        .collect();
    let header = header(page, file, (is_open, is_viewed), threads.len());
    col()
        .w_full()
        .shrink_by(0.0)
        .clip_rounded(radius::LG)
        .radius(radius::LG)
        .fill(p.canvas.color())
        .border(1.0, p.hairline_strong.color())
        .child(header)
        .children(is_open.then(|| rule(theme)))
        .children(is_open.then(|| content(page, file, &threads, width)))
}

fn header(
    page: &Page<'_>,
    file: &ChangedFile,
    (is_open, is_viewed): (bool, bool),
    threads: usize,
) -> El {
    let (theme, p) = (page.theme, &page.theme.p);
    let path = &file.path;
    let mark = if is_open {
        &icons::CHEVRON_DOWN
    } else {
        &icons::CHEVRON_RIGHT
    };
    let ink = if is_viewed { p.text_dim } else { p.text };
    let style = theme.t.font_weight(TypeRole::Mono, SEMIBOLD);
    let old = file.previous_path.as_ref().map(|old| {
        let faint = |text: &str| theme.text(text, TypeRole::Mono, p.text_faint);
        row()
            .gap(6.0)
            .shrink()
            .min_w(0.0)
            .child(faint("←").shrink_by(0.0))
            .child(faint(old).truncate_head().shrink().min_w(0.0))
    });
    let pressed = path.clone();
    let title = ring(theme, row())
        .key(header_key(path))
        .role("button")
        .label(path.clone())
        .help(path.clone())
        .expanded(is_open)
        .focusable(true)
        .press_on_return()
        .on_press(move |app: &mut AppState, tx: &mut Tx| {
            if !app.is_mention(|| words::of_file(&pressed), tx) {
                app.fold_file(&pressed);
            }
        })
        .grow(1.0)
        .min_w(0.0)
        .center_y()
        .gap(8.0)
        .radius(radius::SM)
        .child(glyph(theme, mark, TypeRole::Micro, p.text_faint).shrink_by(0.0))
        .child(
            theme
                .styled(path, style, ink)
                .truncate_head()
                .shrink()
                .min_w(0.0),
        )
        .children(old)
        .child(size(theme, file.additions, file.deletions))
        .children(thread_count(theme, threads));
    let step = |icon, words: &str, is_back: bool| {
        let from = path.clone();
        Button::icon(icon, format!("{words}, after {path}"))
            .help(words)
            .key(format!("diff-step-{is_back}-{path}"))
            .on_press(move |app: &mut AppState, tx| app.step_file(&from, is_back, tx))
            .build(theme)
    };
    let back = step(&icons::CHEVRON_UP, "Previous file", true);
    let next = step(&icons::CHEVRON_DOWN, "Next file", false);
    let (named, viewed) = (path.clone(), path.clone());
    let mention = Button::icon(&icons::AT, "Mention this file in the chat")
        .key(format!("diff-mention-{path}"))
        .on_press(move |app: &mut AppState, tx| {
            app.mention_in_review(&words::of_file(&named), tx);
        });
    let icon = if is_viewed {
        glyph(theme, &icons::CHECK_SQUARE_FILL, TypeRole::Body, p.accent)
    } else {
        glyph(theme, &icons::SQUARE, TypeRole::Body, p.text_dim)
    };
    let check = ring(theme, row())
        .key(format!("diff-viewed-{path}"))
        .role("checkbox")
        .label(format!("Viewed {path}"))
        .help("Mark as viewed, which folds the file")
        .checked(is_viewed)
        .focusable(true)
        .on_press(move |app: &mut AppState, tx: &mut Tx| app.toggle_viewed(&viewed, tx))
        .shrink_by(0.0)
        .center_y()
        .gap(5.0)
        .radius(radius::SM)
        .child(icon)
        .child(theme.text("Viewed", TypeRole::Meta, p.text_dim));
    row()
        .w_full()
        .center_y()
        .gap(6.0)
        .px(10.0)
        .py(5.0)
        .fill(p.column.color())
        .child(title)
        .child(back)
        .child(next)
        .child(mention.build(theme))
        .child(check)
}

fn content(page: &Page<'_>, file: &ChangedFile, about: &[&Thread], width: f32) -> El {
    let rows = page.pull.diffs.get(&file.path).map_or(&[][..], |rows| rows);
    let inset = |child: El| el().w_full().px(12.0).py(6.0).child(child);
    // Those on lines that aren't in the diff any more.
    let lost = |thread: &&&Thread| {
        let line = thread.line.map(|line| (thread.side, line));
        line.is_none() || !rows.iter().any(|row| row.anchor() == line)
    };
    let lost = about.iter().filter(lost);
    let lost = lost.map(|thread| inset(threads::thread(page, thread, width - 24.0)));
    let out = col().w_full().children(lost);
    if rows.is_empty() {
        return out.child(nothing(page, file));
    }
    let mut at_line: HashMap<(Side, u32), Vec<El>> = HashMap::new();
    for thread in about {
        if let Some(line) = thread.line {
            let shown = inset(threads::thread(page, thread, width - 24.0));
            at_line.entry((thread.side, line)).or_default().push(shown);
        }
    }
    for (at, draft) in page.pull.drafts.iter().enumerate() {
        if draft.path == file.path {
            let shown = inset(threads::draft(page, at, draft));
            at_line
                .entry((draft.side, draft.line))
                .or_default()
                .push(shown);
        }
    }
    let writing = page.pull.writing.as_ref();
    let writing = writing.filter(|(lines, _)| lines.path == file.path);
    if let Some((lines, edit)) = writing {
        let shown = inset(threads::line_composer(page, lines, edit));
        at_line
            .entry((lines.side, lines.last()))
            .or_default()
            .push(shown);
    }
    let cursor = page.pull.cursor.as_ref().filter(|c| c.path == file.path);
    let limit = page.pull.limit(&file.path);
    let mut list = col()
        .key(rows_key(&file.path))
        .role("listbox")
        .label(format!("Lines of {}. Return comments on one.", file.path))
        .w_full()
        .focusable(true)
        .no_focus_ring()
        .active_descendant(
            cursor
                .map(|c| row_key(&file.path, c.at))
                .unwrap_or_default(),
        );
    let path = file.path.clone();
    list = list.on_key(move |app: &mut AppState, event: &KeyEvent, tx: &mut Tx| {
        app.diff_key(&path, event, tx)
    });
    for (at, line) in rows.iter().take(limit).enumerate() {
        let anchor = line.anchor();
        let is_marked = writing.is_some_and(|(lines, _)| {
            anchor.is_some_and(|(side, line)| {
                side == lines.side && (lines.first()..=lines.last()).contains(&line)
            })
        });
        let is_at = cursor.is_some_and(|c| (c.from.min(c.at)..=c.from.max(c.at)).contains(&at));
        list = list.child(diff_row(
            page.theme,
            &file.path,
            (at, line),
            is_marked || is_at,
        ));
        if let Some(said) = anchor.and_then(|anchor| at_line.remove(&anchor)) {
            list = list.children(said);
        }
    }
    let left = rows.len().saturating_sub(limit);
    let more = (left > 0).then(|| {
        let path = file.path.clone();
        let words = format!("Show {} more lines ({left} hidden)", left.min(MORE));
        let more = Button::secondary(words)
            .key(format!("diff-more-{path}"))
            .on_press(move |app: &mut AppState, _| {
                if let Some(pr) = app.pull_on_show() {
                    app.pull_mut(&pr).limits.insert(path.clone(), limit + MORE);
                }
            });
        row().padding(12.0).child(more.build(page.theme))
    });
    out.child(list).children(more)
}

/// GitHub gives no lines for some files.
fn nothing(page: &Page<'_>, file: &ChangedFile) -> El {
    let (theme, p) = (page.theme, &page.theme.p);
    let words = if file.additions + file.deletions == 0 {
        "No content changes (renamed or mode change)."
    } else {
        "GitHub doesn't show this diff (binary, or too large)."
    };
    let url = format!("{}/files", page.pr.url());
    let open = Button::secondary("Open on GitHub")
        .key(format!("diff-github-{}", file.path))
        .help(format!("Open the changes of {} on GitHub", file.path))
        .on_press(move |app: &mut AppState, tx| app.open_on_github(&url, tx));
    row()
        .w_full()
        .center_y()
        .gap(10.0)
        .padding(14.0)
        .child(glyph(theme, &icons::DOCUMENT, TypeRole::Body, p.text_faint).shrink_by(0.0))
        .child(
            theme
                .text(words, TypeRole::Body, p.text_dim)
                .wrap()
                .shrink()
                .min_w(0.0),
        )
        .child(open.build(theme))
}

/// "added line 12: let x = 1"
fn spoken(line: &Row) -> String {
    let text = &line.text;
    match line.kind {
        RowKind::Added { new } => format!("added line {new}: {text}"),
        RowKind::Removed { old } => format!("removed line {old}: {text}"),
        RowKind::Context { new, .. } => format!("line {new}: {text}"),
        RowKind::Hunk | RowKind::Note => text.clone(),
    }
}

fn diff_row(theme: &Theme, path: &str, (at, line): (usize, &Row), is_marked: bool) -> El {
    let p = &theme.p;
    let mono = |text: String, ink| theme.text(text, TypeRole::Mono, ink);
    let fill = match line.kind {
        _ if is_marked => p.accent.faded(0.2),
        RowKind::Added { .. } => p.green.faded(0.14),
        RowKind::Removed { .. } => p.red.faded(0.14),
        RowKind::Hunk => p.blue.faded(0.10),
        RowKind::Context { .. } | RowKind::Note => p.canvas.color(),
    };
    let body = row()
        .key(row_key(path, at))
        .role("option")
        .label(spoken(line))
        .checked(is_marked)
        .w_full()
        .fill(fill);
    if line.kind == RowKind::Hunk {
        return body
            .px(12.0)
            .py(2.0)
            .child(mono(line.text.clone(), p.blue).truncate());
    }
    let (old, new) = match line.kind {
        RowKind::Context { old, new } => (Some(old), Some(new)),
        RowKind::Added { new } => (None, Some(new)),
        RowKind::Removed { old } => (Some(old), None),
        RowKind::Hunk | RowKind::Note => (None, None),
    };
    let number = |line: Option<u32>| {
        let text = line.map_or_else(String::new, |line| line.to_string());
        row()
            .w(theme.t.scaled(42.0))
            .justify_end()
            .child(mono(text, p.text_faint))
    };
    let (sign, ink) = match line.kind {
        RowKind::Added { .. } => ("+", p.green),
        RowKind::Removed { .. } => ("−", p.red),
        _ => (" ", p.text_faint),
    };
    let text = if line.text.is_empty() {
        " ".to_owned()
    } else {
        line.text.clone()
    };
    let ink_of_text = if line.kind == RowKind::Note {
        p.text_faint
    } else {
        p.text
    };
    let anchor = line.anchor();
    // The arrow keys and Return do the same, so the plus is for the pointer only.
    let plus = anchor.map(|_| {
        let path = path.to_owned();
        el().absolute(2.0, 0.0)
            .key(format!("diff-plus-{at}-{path}"))
            .a11y_hidden()
            .help("Comment on this line (shift-click to extend)")
            .group_opacity(0.0, 1.0)
            .on_press(move |app: &mut AppState, tx: &mut Tx| {
                let is_longer = tx.mods().shift;
                app.move_in_diff(&path, at, is_longer);
                app.write_on_lines(tx);
            })
            .padding(2.0)
            .radius(radius::SM)
            .fill(p.accent.color())
            .child(glyph(
                theme,
                &icons::PLUS,
                TypeRole::Micro,
                p.accent.contrasting_foreground(),
            ))
    });
    let pressed = path.to_owned();
    body.hover_group()
        .py(0.5)
        .on_press_with(super::COMMAND, move |app: &mut AppState, tx: &mut Tx| {
            if let Some((_, line)) = anchor {
                app.is_mention(|| words::of_lines(&pressed, line, line), tx);
            }
        })
        .child(
            row()
                .w(theme.t.scaled(GUTTER))
                .shrink_by(0.0)
                .child(number(old))
                .child(number(new))
                .children(plus),
        )
        .child(
            mono(sign.to_owned(), ink)
                .w(theme.t.scaled(16.0))
                .shrink_by(0.0),
        )
        .child(
            mono(text, ink_of_text)
                .wrap_anywhere()
                .grow(1.0)
                .min_w(0.0)
                .pr(12.0)
                .selectable(true),
        )
}

impl AppState {
    /// Puts the arrow keys on a row. A longer selection keeps where it began.
    pub(super) fn move_in_diff(&mut self, path: &str, at: usize, is_longer: bool) {
        let Some(pr) = self.pull_on_show() else {
            return;
        };
        let pull = self.pull_mut(&pr);
        let before = pull.cursor.take().filter(|c| is_longer && c.path == path);
        pull.cursor = Some(Cursor {
            path: path.to_owned(),
            from: before.map_or(at, |cursor| cursor.from),
            at,
        });
        pull.show_row(path, at);
    }

    /// Opens the box for a comment on the lines the arrow keys are on. What was typed for other lines stays in it.
    pub(super) fn write_on_lines(&mut self, tx: &mut Tx) {
        let Some(pr) = self.pull_on_show() else {
            return;
        };
        let pull = self.pull_mut(&pr);
        let Some(lines) = pull.lines() else { return };
        let edit = pull
            .writing
            .take()
            .map_or_else(TextEdit::default, |(_, edit)| edit);
        pull.writing = Some((lines, edit));
        pull.note = None;
        tx.focus_when_shown(threads::LINE_FIELD, true);
    }

    fn diff_key(&mut self, path: &str, event: &KeyEvent, tx: &mut Tx) -> bool {
        let is_here = tx.focused() == Some(&rows_key(path));
        if !is_here || event.mods.ctrl || event.mods.alt || event.mods.cmd {
            return false;
        }
        let Some(pr) = self.pull_on_show() else {
            return false;
        };
        let pull = self.pull_mut(&pr);
        let Some(rows) = pull.diffs.get(path).cloned() else {
            return false;
        };
        let at = pull
            .cursor
            .as_ref()
            .filter(|c| c.path == path)
            .map(|c| c.at);
        let can_stop = |at: &usize| rows.get(*at).is_some_and(|row| row.anchor().is_some());
        let to = match event.key {
            Key::Down => (at.map_or(0, |at| at + 1)..rows.len()).find(can_stop),
            Key::Up => (0..at.unwrap_or(0)).rev().find(can_stop),
            Key::Home => (0..rows.len()).find(can_stop),
            Key::End => (0..rows.len()).rev().find(can_stop),
            Key::Enter => {
                self.write_on_lines(tx);
                return true;
            }
            Key::Escape if pull.cursor.is_some() => {
                pull.cursor = None;
                return true;
            }
            _ => return false,
        };
        if let Some(to) = to {
            self.move_in_diff(path, to, event.mods.shift);
            tx.scroll_into_view_in(DIFFS, row_key(path, to));
        }
        true
    }

    /// Keeps the comment for the next review, and closes its box.
    pub(super) fn keep_line_comment(&mut self) {
        let Some(pr) = self.pull_on_show() else {
            return;
        };
        let pull = self.pull_mut(&pr);
        if let Some(comment) = pull.line_comment() {
            pull.drafts.push(comment);
            pull.writing = None;
        }
    }

    pub(super) fn drop_draft(&mut self, at: usize) {
        let Some(pr) = self.pull_on_show() else {
            return;
        };
        let drafts = &mut self.pull_mut(&pr).drafts;
        if at < drafts.len() {
            drafts.remove(at);
        }
    }
}

impl Pull {
    /// The comment in the box, once there is one.
    pub fn line_comment(&self) -> Option<DraftComment> {
        let (lines, edit) = self.writing.as_ref()?;
        (!edit.text.trim().is_empty()).then(|| lines.comment(&edit.text))
    }
}
