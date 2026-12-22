//! The "Labels" submenu of a pull request: its repo's labels, with a check on those it has. Picking one adds it on
//! GitHub or takes it off, through the engine's gate.

use std::collections::{HashMap, HashSet};

use clawban_domain::pr::ids::{PrId, RepoId};
use clawban_domain::pr::labels::{self, Label};
use clawban_engine::services::Desk;
use clawban_integrations::github::labels::{LabelError, LabelSource};
use rune::{PopupItem, PopupMenu, Tx};

use super::state::Prs;
use crate::screens::bridge::act::Sent;
use crate::shell::state::AppState;

/// Before the name of a label, in the id of its entry.
pub const PICK: &str = "label:";

#[derive(Default)]
pub struct Labels {
    repos: HashMap<RepoId, OfRepo>,
    /// The links of the pull requests that are being changed.
    changing: HashSet<String>,
}

#[derive(Default)]
struct OfRepo {
    is_reading: bool,
    read: Option<Result<Vec<Label>, LabelError>>,
}

impl Prs {
    /// The names of the labels a pull request has, as far as known.
    fn labels_on(&self, url: &str) -> Vec<String> {
        let details = self.details(url);
        let labels = details.map_or(&[][..], |details| &details.labels);
        labels.iter().map(|label| label.name.clone()).collect()
    }

    /// Shows a change at once, before GitHub is read again.
    fn relabel(&mut self, url: &str, label: &Label, is_on: bool) {
        for details in self.details_mut(url) {
            details
                .labels
                .retain(|has| !labels::is_picked(&has.name, std::slice::from_ref(&label.name)));
            if is_on {
                details.labels.push(label.clone());
            }
        }
    }
}

impl AppState {
    /// Reads the labels of a pull request's repo, so its menu has them. The engine keeps what it read for a while.
    pub fn read_pull_labels(&mut self, url: &str, tx: &mut Tx) {
        let Some((pr, lookups)) = PrId::parse(url).zip(self.lookups()) else {
            return;
        };
        let of = self
            .prs_mut()
            .labels
            .repos
            .entry(pr.repo.clone())
            .or_default();
        if of.is_reading {
            return;
        }
        of.is_reading = true;
        let source = LabelSource::Repo(pr.repo.clone());
        let done = move |app: &mut Self, read: Result<Vec<Label>, LabelError>, _: &mut Tx| {
            let of = app.prs_mut().labels.repos.entry(pr.repo).or_default();
            of.is_reading = false;
            of.read = Some(read);
        };
        self.in_background(move || lookups.labels(&source, false), done, tx);
    }

    /// `None` for a link that is no pull request on GitHub.
    pub(super) fn labels_menu(&self, url: &str) -> Option<PopupMenu> {
        let repo = PrId::parse(url)?.repo;
        let prs = self.prs()?;
        let says = |words: String| {
            PopupMenu::new().item(PopupItem::new("labels-say", words).enabled(false))
        };
        let read = prs.labels.repos.get(&repo).and_then(|of| of.read.as_ref());
        Some(match read {
            None => says("Loading labels…".to_owned()),
            Some(Err(why)) => says(format!("Couldn't read the labels: {why}")),
            Some(Ok(all)) if all.is_empty() => says("No labels in this repo".to_owned()),
            Some(Ok(all)) => {
                let on = prs.labels_on(url);
                let is_idle = !prs.labels.changing.contains(url);
                PopupMenu::new().items(all.iter().map(|label| {
                    PopupItem::new(format!("{PICK}{}", label.name), label.name.clone())
                        .checked(labels::is_picked(&label.name, &on))
                        .enabled(is_idle)
                }))
            }
        })
    }

    /// Puts a label on a pull request, or takes it off when it has it.
    pub(super) fn toggle_pull_label(&mut self, url: &str, name: &str, tx: &mut Tx) {
        let Some(pr) = PrId::parse(url) else { return };
        let prs = self.prs_mut();
        let read = prs
            .labels
            .repos
            .get(&pr.repo)
            .and_then(|of| of.read.as_ref());
        let mut all = read
            .and_then(|read| read.as_ref().ok())
            .into_iter()
            .flatten();
        let Some(label) = all.find(|label| label.name == name).cloned() else {
            return;
        };
        let is_on = !labels::is_picked(name, &prs.labels_on(url));
        if !prs.labels.changing.insert(url.to_owned()) {
            return;
        }
        let would_have = if is_on {
            format!("add the label “{name}” to {pr}")
        } else {
            format!("remove the label “{name}” from {pr}")
        };
        let (to, names) = (url.to_owned(), vec![label.name.clone()]);
        let act = move |desk: &Desk| {
            if is_on {
                desk.tools.out.add_labels(&to, &names)
            } else {
                desk.tools.out.remove_labels(&to, &names)
            }
        };
        let url = url.to_owned();
        let done = move |app: &mut Self, sent: Sent<()>, tx: &mut Tx| {
            let prs = app.prs_mut();
            prs.labels.changing.remove(&url);
            if matches!(sent, Sent::Done(())) {
                prs.relabel(&url, &label, is_on);
                app.refresh_pulls(tx);
            }
        };
        self.act_outside(would_have, act, done, tx);
    }
}
