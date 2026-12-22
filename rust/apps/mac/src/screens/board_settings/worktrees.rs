//! The worktrees agents left in the repo: which can go and why the others stay, and removing the ones the user picks.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use clawban_integrations::worktree::SweepResult;
use clawban_kit::theme::Theme;
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::{Button, Chip, icons, mono_badge};
use rune::{El, Tx, col, el, row};

use super::{Settings, Sheet, divider, state};
use crate::screens::settings::form;
use crate::screens::settings::outside::{Outside, Refused};
use crate::screens::settings::repos::Tree;
use crate::shell::state::AppState;

#[derive(Default)]
pub(super) struct Trees {
    /// `None` until the repo was looked at.
    pub found: Option<Vec<Tree>>,
    pub picked: BTreeSet<PathBuf>,
    pub allows_untracked: bool,
    pub scanning: bool,
    pub sweeping: bool,
    pub refused: Option<Refused>,
    pub done: Option<String>,
    pub warning: Option<String>,
}

impl Trees {
    /// The user picks from these; the ones Clawban made whose pull request is merged are picked already.
    pub fn take(&mut self, found: Vec<Tree>) {
        let own = found.iter().filter(|t| t.is_tracked && t.kept.is_none());
        self.picked = own.map(|tree| tree.path.clone()).collect();
        self.found = Some(found);
    }

    pub fn can_pick(&self, tree: &Tree) -> bool {
        tree.kept.is_none() && (tree.is_tracked || self.allows_untracked)
    }

    pub fn chosen(&self) -> Vec<Tree> {
        let found = self.found.iter().flatten();
        let chosen = found.filter(|t| self.picked.contains(&t.path) && self.can_pick(t));
        chosen.cloned().collect()
    }

    pub fn allow_untracked(&mut self, on: bool) {
        self.allows_untracked = on;
        if !on {
            let untracked = self.found.iter().flatten().filter(|t| !t.is_tracked);
            for tree in untracked {
                self.picked.remove(&tree.path);
            }
        }
    }

    /// What the sweep did: gone ones leave the list, and the first few that stayed are named.
    pub fn swept(&mut self, result: &SweepResult) {
        let count = result.removed.len();
        self.done = (count > 0).then(|| {
            let size = match result.freed_bytes {
                0 => String::new(),
                bytes => format!(" ({} reclaimed)", size(Some(bytes))),
            };
            format!("Removed {count} clean worktree{}{size}.", plural(count))
        });
        let stayed: Vec<_> = result.skipped.iter().chain(&result.failed).collect();
        self.warning = (!stayed.is_empty()).then(|| {
            let named = stayed.iter().take(3).map(|issue| {
                let folder = issue.path.file_name().unwrap_or_default().to_string_lossy();
                let name = issue.branch.as_deref().unwrap_or(&folder);
                format!("{name}: {}", issue.reason)
            });
            let named: Vec<_> = named.collect();
            let count = stayed.len();
            format!(
                "Kept {count} worktree{} after revalidation: {}",
                plural(count),
                named.join(" · ")
            )
        });
        if let Some(found) = &mut self.found {
            found.retain(|tree| !result.removed.contains(&tree.path));
        }
        self.picked.retain(|path| !result.removed.contains(path));
    }

    fn summary(&self) -> String {
        let Some(found) = &self.found else {
            return "7-rule safe worktree guard (Clove + git)".to_owned();
        };
        if found.is_empty() {
            return "0 worktrees detected".to_owned();
        }
        let removable = found.iter().filter(|t| t.kept.is_none());
        let own = removable.clone().filter(|t| t.is_tracked).count();
        format!(
            "{} worktree{} · {own} tracked & clean · {} removable",
            found.len(),
            plural(found.len()),
            removable.count()
        )
    }
}

const fn plural(count: usize) -> &'static str {
    if count == 1 { "" } else { "s" }
}

/// As the Finder says it: "88 MB", "1.2 GB".
pub(super) fn size(bytes: Option<u64>) -> String {
    let Some(bytes) = bytes else {
        return "—".to_owned();
    };
    #[expect(clippy::cast_precision_loss, reason = "one decimal is shown")]
    let size = bytes as f64;
    match bytes {
        0..1_000 => format!("{bytes} bytes"),
        1_000..1_000_000 => format!("{:.0} KB", size / 1e3),
        1_000_000..1_000_000_000 => {
            let shown = format!("{:.1}", size / 1e6);
            format!("{} MB", shown.trim_end_matches(".0"))
        }
        _ => {
            let shown = format!("{:.2}", size / 1e9);
            let shown = shown.trim_end_matches('0').trim_end_matches('.');
            format!("{shown} GB")
        }
    }
}

/// The repo whose worktrees show: only a board that is there has any.
fn repo(state: &Settings) -> Option<String> {
    let folder = state.draft.agents.folder()?;
    (!state.draft.is_new()).then(|| folder.to_owned())
}

/// The worktrees of every card's agent, with the cards' titles.
fn tracked(app: &AppState) -> BTreeMap<String, Option<String>> {
    let view = app.view();
    let cards = view.iter().flat_map(|view| view.all_cards().iter());
    let worktree = |card: &clawban_domain::card::Card| {
        let path = card.agent.as_ref()?.worktree_path.clone()?;
        (!path.is_empty()).then(|| (path, Some(card.title.clone())))
    };
    cards.filter_map(worktree).collect()
}

pub(super) fn scan(app: &mut AppState, tx: &mut Tx) {
    let tracked = tracked(app);
    let outside = Outside::of(app);
    let settings = state(app);
    let Some(repo) = repo(settings) else {
        settings.trees = Trees::default();
        return;
    };
    settings.trees = Trees {
        allows_untracked: settings.trees.allows_untracked,
        scanning: true,
        ..Trees::default()
    };
    let asked = settings.ask();
    let of = repo.clone();
    app.in_background(
        move || outside.trees(&repo, &tracked),
        move |app, found, _| {
            let state = state(app);
            if !state.is_current(asked) || self::repo(state).as_ref() != Some(&of) {
                return;
            }
            state.trees.scanning = false;
            match found {
                Ok(found) => state.trees.take(found),
                Err(why) => state.trees.refused = Some(why),
            }
        },
        tx,
    );
}

fn sweep(app: &mut AppState, tx: &mut Tx) {
    let Some(engine) = app.engine().cloned() else {
        return;
    };
    let outside = Outside::of(app);
    let settings = state(app);
    let chosen = settings.trees.chosen();
    let Some(repo) = repo(settings).filter(|_| !chosen.is_empty()) else {
        return;
    };
    if settings.trees.sweeping {
        return;
    }
    let agents = &settings.draft.agents;
    let approve =
        agents.approves_steps && agents.runtime == clawban_domain::agent_runtime::RuntimeKind::Rex;
    let trees = &mut settings.trees;
    (trees.sweeping, trees.done, trees.warning, trees.refused) = (true, None, None, None);
    let asked = settings.ask();
    app.in_background(
        move || outside.sweep(&engine, &repo, &chosen, approve),
        move |app, result, _| {
            let state = state(app);
            if !state.is_current(asked) {
                return;
            }
            state.trees.sweeping = false;
            match result {
                Ok(result) => state.trees.swept(&result),
                Err(why) => state.trees.refused = Some(why),
            }
        },
        tx,
    );
}

pub(super) fn card(sheet: &Sheet<'_>) -> Option<El> {
    let theme = sheet.theme;
    let trees = &sheet.state.trees;
    repo(sheet.state)?;
    let is_busy = trees.scanning || trees.sweeping;
    let scan = Button::secondary("Scan")
        .key("scan-worktrees")
        .help("Scan worktrees")
        .busy(trees.scanning)
        .disabled(is_busy)
        .on_press(self::scan);
    let head = row()
        .w_full()
        .center_y()
        .gap(8.0)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(form::note(theme, trees.summary())),
        )
        .child(scan.build(theme));
    let mut rows = vec![head];
    match &trees.found {
        None if trees.scanning => rows.push(form::note(
            theme,
            "Scanning git worktrees and Clove clones against the 7-rule safety guard…",
        )),
        Some(found) if found.is_empty() => rows.push(form::note(
            theme,
            "No secondary git worktrees or Clove clones found for this repository.",
        )),
        None => {}
        Some(found) => {
            for (at, tree) in found.iter().enumerate() {
                rows.extend((at > 0).then(|| divider(theme)));
                rows.push(line(theme, trees, tree));
            }
        }
    }
    let mut found = trees.found.iter().flatten();
    if found.any(|tree| !tree.is_tracked && tree.kept.is_none()) {
        let on = trees.allows_untracked;
        let flip = move |app: &mut AppState, _: &mut Tx| state(app).trees.allow_untracked(!on);
        let label = "Allow selecting untracked clean worktrees";
        rows.push(form::toggle(theme, "allow-untracked", label, on, flip));
    }
    rows.push(sweep_row(theme, trees, is_busy));
    let p = &theme.p;
    let done = trees.done.as_deref();
    let mark = icons::named("checkmark.circle.fill");
    rows.extend(done.map(|done| form::marked(theme, mark, done, p.green).role("status")));
    let warning = trees.warning.as_deref();
    rows.extend(warning.map(|warning| form::trouble(theme, warning)));
    rows.extend(trees.refused.as_ref().map(|why| form::refusal(theme, why)));
    let footer = "Manual sweep only. Pre-selects only Clawban-tracked worktrees whose PR is strictly merged (HEAD \
                  matches merged SHA) and passes all 7 safety rules. Untracked trees and closed-unmerged PRs stay \
                  unchecked; safety is revalidated immediately before deletion.";
    Some(form::card(theme, "Worktrees", Some(footer), rows))
}

fn sweep_row(theme: &Theme, trees: &Trees, is_busy: bool) -> El {
    let chosen = trees.chosen();
    let label = match chosen.len() {
        0 => "Sweep clean worktrees".to_owned(),
        count => format!("Sweep clean worktrees ({count})"),
    };
    let button = Button::secondary(label)
        .key("sweep-worktrees")
        .leading(icons::named("trash"))
        .tint(theme.p.red_text)
        .busy(trees.sweeping)
        .disabled(chosen.is_empty() || is_busy)
        .on_press(sweep);
    let bytes = chosen.iter().filter_map(|tree| tree.bytes).sum();
    let room = (!chosen.is_empty())
        .then(|| mono_badge(theme, format!("{} reclaimable", size(Some(bytes))), None));
    row()
        .w_full()
        .center_y()
        .gap(10.0)
        .child(button.build(theme))
        .children(room)
}

fn line(theme: &Theme, trees: &Trees, tree: &Tree) -> El {
    let p = &theme.p;
    let name = tree.name();
    let (kind, tint) = if tree.is_clove {
        ("clove", Some(p.accent))
    } else {
        ("git", None)
    };
    let owner = if tree.is_tracked {
        Chip::new("Tracked").tint(p.blue)
    } else {
        Chip::new("Untracked")
    };
    let title = row()
        .w_full()
        .center_y()
        .gap(5.0)
        .child(
            theme
                .strong(&name, TypeRole::Mono, p.text)
                .truncate()
                .shrink()
                .min_w(0.0),
        )
        .child(mono_badge(theme, kind, tint))
        .child(owner.build(theme))
        .child(el().grow(1.0).min_w(4.0))
        .child(theme.text(size(tree.bytes), TypeRole::Mono, p.text_dim));
    let (mark, words, color) = match (&tree.kept, &tree.head) {
        (Some(why), _) => (
            "checkmark.shield.fill",
            format!("Kept: {why}"),
            p.amber_text,
        ),
        (None, _) if !tree.is_tracked && !trees.allows_untracked => (
            "checkmark.circle.fill",
            "Removable · untracked (unchecked by default)".to_owned(),
            p.text_dim,
        ),
        (None, head) => {
            let words = match head {
                Some(head) => {
                    let head = head.get(..7).unwrap_or(head);
                    format!("Removable · PR merged, HEAD {head} verified")
                }
                None => "Removable · all 7 rules passed".to_owned(),
            };
            let color = if tree.is_tracked { p.green } else { p.text_dim };
            ("checkmark.circle.fill", words, color)
        }
    };
    let face = col().w_full().gap(3.0).child(title).child(form::marked(
        theme,
        icons::named(mark),
        &words,
        color,
    ));
    let can_pick = trees.can_pick(tree) && !trees.sweeping;
    let is_on = trees.picked.contains(&tree.path);
    let path = tree.path.clone();
    let key = format!("tree-{name}");
    let label = format!("Select worktree {name}, {words}");
    form::tick_if(
        theme,
        (&key, &label),
        (is_on, can_pick),
        face,
        move |app, _| {
            let picked = &mut state(app).trees.picked;
            if !picked.remove(&path) {
                picked.insert(path.clone());
            }
        },
    )
}
