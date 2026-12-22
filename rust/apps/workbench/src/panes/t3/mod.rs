//! T3 Code: whether its database still fits, its threads, and one's transcript with what it asks. Only reads.
//! Sample is an invented T3 home; Live is this Mac's `~/.t3`.

mod detail;
mod source;

use std::collections::HashMap;
use std::sync::Arc;

use clawban_domain::card::agent::AgentStatus;
use clawban_domain::ids::ThreadId;
use clawban_integrations::t3::db::DbError;
use clawban_integrations::t3::db::threads::ThreadRow;
use clawban_integrations::t3::server::Connection;
use rune::{Cx, El, ScrollSpec, Tx, col, row, text};
use rune_kit::{Badge, BadgeVariant, Button, Kit, ListRow, SegmentedControl};

use crate::command::{Command, Outcome};
use crate::empty_state::empty_state;
use crate::pane::{Pane, Workbench};
use source::{Opened, Overview, Sample, Source, Trouble};

pub const PANE: Pane = Pane {
    id: "t3",
    title: "T3 Code",
    init: |states| states.insert(T3Pane::sample(Sample::Working)),
    view,
    scenes: &[
        ("t3", |w| show(w, Sample::Working, None)),
        ("t3/transcript", |w| {
            show(w, Sample::Working, Some("thread-maps"));
        }),
        ("t3/approval", |w| {
            show(w, Sample::Working, Some("thread-cleanup"));
        }),
        ("t3/secret", |w| {
            show(w, Sample::Working, Some("thread-weather"));
        }),
        ("schema-drift", |w| show(w, Sample::Drifted, None)),
        ("t3/server-down", |w| show(w, Sample::ServerDown, None)),
        ("t3/no-database", |w| show(w, Sample::NoDatabase, None)),
        ("t3/not-installed", |w| show(w, Sample::NotInstalled, None)),
    ],
    commands: &[Command {
        name: "t3",
        about: "t3 [--cli]: checks ~/.t3's database and counts its threads; --cli counts them with the t3 command too",
        run: check_live,
    }],
};

enum Load<T, E> {
    Loading,
    Done(Result<T, E>),
}

/// The thread on the right.
struct Selected {
    thread: ThreadRow,
    opened: Load<Opened, DbError>,
}

struct T3Pane {
    is_live: bool,
    /// `None` when the sample couldn't be built.
    source: Option<Arc<Source>>,
    overview: Load<Overview, Trouble>,
    selected: Option<Selected>,
    /// Counts what was asked, so an answer to an earlier question is dropped.
    asked: u64,
}

impl T3Pane {
    /// Read at once: it is small and in the system's temporary folder.
    fn sample(sample: Sample) -> Self {
        let (source, overview) = match Source::sample(sample) {
            Ok(source) => {
                let overview = source.overview();
                (Some(Arc::new(source)), overview)
            }
            Err(trouble) => (None, Err(trouble)),
        };
        Self {
            is_live: false,
            source,
            overview: Load::Done(overview),
            selected: None,
            asked: 0,
        }
    }

    fn live() -> Self {
        Self {
            is_live: true,
            source: Some(Arc::new(Source::live())),
            overview: Load::Loading,
            selected: None,
            asked: 0,
        }
    }
}

/// Opens the pane on an invented T3, with `thread` open.
fn show(w: &mut Workbench, sample: Sample, thread: Option<&str>) {
    w.open("t3");
    w.states.insert(T3Pane::sample(sample));
    if let Some(thread) = thread {
        select(w, &ThreadId::new(thread));
    }
}

/// Asks on a background thread when live, where the database can be large. The sample answers at once.
fn ask<T: Send + 'static>(
    w: &mut Workbench,
    question: impl FnOnce(&Source) -> T + Send + 'static,
    answered: impl FnOnce(&mut T3Pane, T) + Send + 'static,
) {
    let handle = w.handle.clone();
    let Some(pane) = w.states.get_mut::<T3Pane>() else {
        return;
    };
    let Some(source) = pane.source.clone() else {
        return;
    };
    pane.asked += 1;
    let asked = pane.asked;
    let Some(handle) = handle.filter(|_| pane.is_live) else {
        answered(pane, question(&source));
        return;
    };
    let work = move || {
        let answer = question(&source);
        handle.update(move |w, _| {
            let pane = w.states.get_mut::<T3Pane>();
            if let Some(pane) = pane.filter(|pane| pane.is_live && pane.asked == asked) {
                answered(pane, answer);
            }
        });
    };
    if let Err(error) = rune::task::spawn("t3", work) {
        let error = DbError::Unreadable(error.to_string());
        pane.overview = Load::Done(Err(error.into()));
    }
}

fn load(w: &mut Workbench) {
    if let Some(pane) = w.states.get_mut::<T3Pane>() {
        pane.overview = Load::Loading;
        pane.selected = None;
    }
    ask(w, Source::overview, |pane, overview| {
        pane.overview = Load::Done(overview);
    });
}

fn select(w: &mut Workbench, id: &ThreadId) {
    let Some(pane) = w.states.get_mut::<T3Pane>() else {
        return;
    };
    let Load::Done(Ok(overview)) = &pane.overview else {
        return;
    };
    let Some(thread) = overview.threads.iter().find(|thread| thread.id == *id) else {
        return;
    };
    pane.selected = Some(Selected {
        thread: thread.clone(),
        opened: Load::Loading,
    });
    let id = id.clone();
    ask(
        w,
        move |source| source.open(&id),
        |pane, opened| {
            if let Some(selected) = &mut pane.selected {
                selected.opened = Load::Done(opened);
            }
        },
    );
}

fn switch(w: &mut Workbench, is_live: bool) {
    let pane = w.states.get::<T3Pane>();
    if pane.is_none_or(|pane| pane.is_live == is_live) {
        return;
    }
    if is_live {
        w.states.insert(T3Pane::live());
        load(w);
    } else {
        w.states.insert(T3Pane::sample(Sample::Working));
    }
}

fn view(w: &Workbench, _: &mut Cx<Workbench>, k: &Kit) -> El {
    let Some(pane) = w.states.get::<T3Pane>() else {
        return empty_state(k, "Nothing to show", "The pane has no state.", None);
    };
    let body = match &pane.overview {
        Load::Loading => empty_state(k, "Loading", "Reading T3's database.", None),
        Load::Done(Err(trouble)) => failure(trouble, retry(k, load), k),
        Load::Done(Ok(overview)) if overview.threads.is_empty() => empty_state(
            k,
            "No threads yet",
            "Start one in T3 Code, then read again.",
            Some(retry(k, load)),
        ),
        Load::Done(Ok(overview)) => row()
            .key("body")
            .w_full()
            .grow(1.0)
            .min_h(0.0)
            .gap(20.0)
            .child(threads(overview, pane.selected.as_ref(), k))
            .child(right(overview, pane.selected.as_ref(), k)),
    };
    col()
        .key("t3-pane")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .px(24.0)
        .gap(14.0)
        .child(status(pane, k))
        .child(body)
}

/// The source switch, and how the database and the server are.
fn status(pane: &T3Pane, k: &Kit) -> El {
    let mode = SegmentedControl::new(&["Sample", "Live"], Some(usize::from(pane.is_live)))
        .segment_key(0, "sample")
        .segment_key(1, "live")
        .label("Source")
        .fit()
        .on_pick(|w: &mut Workbench, i, _| switch(w, i == 1))
        .build(k);
    let badge = |key, label, variant| Badge::new(label).variant(variant).build(k).key(key);
    let badges = match &pane.overview {
        Load::Done(Ok(overview)) => {
            let (label, variant) = if is_up(overview.server) {
                ("Server running", BadgeVariant::Success)
            } else {
                ("Server not running", BadgeVariant::Warning)
            };
            vec![
                badge("schema", "Schema check OK", BadgeVariant::Success),
                badge("server", label, variant),
            ]
        }
        Load::Done(Err(Trouble::Database(DbError::SchemaDrift(_)))) => {
            vec![badge("schema", "Schema check failed", BadgeVariant::Danger)]
        }
        Load::Loading | Load::Done(Err(_)) => Vec::new(),
    };
    row()
        .key("status")
        .w_full()
        .gap(10.0)
        .center_y()
        .child(mode)
        .children(badges)
}

/// It answered, if only to turn the Workbench's token down.
fn is_up(server: Connection) -> bool {
    server != Connection::NotRunning
}

fn threads(overview: &Overview, selected: Option<&Selected>, k: &Kit) -> El {
    let rows = overview.threads.iter().map(|thread| {
        let is_selected = selected.is_some_and(|s| s.thread.id == thread.id);
        let id = thread.id.clone();
        ListRow::new(thread.title.as_str())
            .key(thread.id.to_string())
            .description(about(thread, overview))
            .leading(status_badge(thread.status, k))
            .selected(is_selected)
            .on_press(move |w: &mut Workbench| select(w, &id))
            .build(k)
    });
    let count = match overview.threads.len() {
        1 => "1 thread".to_owned(),
        count => format!("{count} threads"),
    };
    scrolling("threads")
        .w(330.0)
        .gap(4.0)
        .child(faint(count, k).key("count"))
        .children(rows)
}

/// When it was last active, its branch and its project.
fn about(thread: &ThreadRow, overview: &Overview) -> String {
    let active = thread.updated_at.map(|at| overview.now.since(at).ago());
    let project = overview.projects.get(&thread.project).cloned();
    let settled = thread.settled.then(|| "settled".to_owned());
    let branch = thread.branch.clone();
    let parts: Vec<_> = [active, settled, branch, project]
        .into_iter()
        .flatten()
        .collect();
    parts.join(" · ")
}

fn status_badge(status: AgentStatus, k: &Kit) -> El {
    let variant = match status {
        AgentStatus::Waiting => BadgeVariant::Warning,
        AgentStatus::Completed => BadgeVariant::Success,
        status if status.is_active() => BadgeVariant::Accent,
        status if status.is_finished_badly() => BadgeVariant::Danger,
        _ => BadgeVariant::Subtle,
    };
    let badge = Badge::new(status.as_str()).variant(variant).build(k);
    row().w(82.0).child(badge.key("thread-status"))
}

fn right(overview: &Overview, selected: Option<&Selected>, k: &Kit) -> El {
    let Some(selected) = selected else {
        return if is_up(overview.server) {
            empty_state(k, "No thread selected", "Pick one on the left.", None)
        } else {
            empty_state(
                k,
                "T3 Code isn't running",
                "Open it to answer or start threads.\nReading works without it.",
                Some(retry(k, load)),
            )
        };
    };
    match &selected.opened {
        Load::Loading => empty_state(k, "Loading", "Reading the thread.", None),
        Load::Done(Err(error)) => {
            let id = selected.thread.id.clone();
            let (title, next) = explain_database(error);
            empty_state(k, title, next, Some(retry(k, move |w| select(w, &id))))
        }
        Load::Done(Ok(opened)) => detail::view(
            &selected.thread,
            &about(&selected.thread, overview),
            opened,
            k,
        ),
    }
}

fn retry(k: &Kit, again: impl Fn(&mut Workbench) + 'static) -> El {
    Button::new("Try again")
        .on_press(move |w: &mut Workbench, _: &mut Tx| again(w))
        .build(k)
        .key("retry")
}

fn failure(trouble: &Trouble, retry: El, k: &Kit) -> El {
    let (title, next) = explain(trouble);
    empty_state(k, title, next, Some(retry))
}

/// What went wrong, and what to do next.
fn explain(trouble: &Trouble) -> (&'static str, String) {
    match trouble {
        Trouble::NotInstalled => (
            "T3 Code isn't installed",
            "There is no `~/.t3/bin/t3`. Install T3 Code and open it once.".to_owned(),
        ),
        Trouble::Database(error) => explain_database(error),
        Trouble::Sample(error) => ("The sample can't be built", error.to_string()),
    }
}

fn explain_database(error: &DbError) -> (&'static str, String) {
    match error {
        DbError::Missing(_) => (
            "T3 Code has no database yet",
            "Open T3 Code and start a thread, then try again.".to_owned(),
        ),
        DbError::SchemaDrift(drift) => {
            let missing: Vec<_> = drift.missing.iter().map(|m| format!("• {m}")).collect();
            let next =
                "T3 Code changed its database, and Clawban needs an update to read it. Missing:";
            (
                "Clawban can't read this T3 Code",
                format!("{next}\n{}", missing.join("\n")),
            )
        }
        DbError::Unreadable(reason) => (
            "T3's database can't be read",
            format!("{reason}. Close other programs that use it, then try again."),
        ),
    }
}

fn faint(words: impl Into<String>, k: &Kit) -> El {
    text(words.into()).font(k.ty.small).color(k.c.text_faint)
}

fn scrolling(key: &'static str) -> El {
    col()
        .key(key)
        .h_full()
        .min_h(0.0)
        .scroll(ScrollSpec::default())
        .pb(24.0)
}

/// Prints counts only: the threads are the user's own.
fn check_live(args: &[String]) -> Outcome {
    let with_cli = match args {
        [] => false,
        [flag] if flag == "--cli" => true,
        _ => return Err("usage: t3 [--cli]".into()),
    };
    let source = Source::live();
    let overview = source.overview().map_err(|trouble| {
        let (title, next) = explain(&trouble);
        format!("{title}. {next}")
    })?;
    println!("schema check: OK");
    println!(
        "server: {}",
        if is_up(overview.server) {
            "running"
        } else {
            "not running"
        }
    );
    println!("threads: {}", overview.threads.len());
    if !with_cli {
        return Ok(());
    }
    let listing = source.cli().all_threads(&source.database().projects()?);
    let mut counts: HashMap<_, (usize, usize)> = HashMap::new();
    for thread in &overview.threads {
        counts.entry(Some(thread.project.clone())).or_default().0 += 1;
    }
    for thread in &listing.threads {
        counts.entry(thread.project.clone()).or_default().1 += 1;
    }
    let same = counts.values().filter(|(ours, cli)| ours == cli).count();
    println!("threads by the t3 command: {}", listing.threads.len());
    println!("projects with the same count: {same} of {}", counts.len());
    println!(
        "projects the t3 command couldn't list: {}",
        listing.errors.len()
    );
    Ok(())
}

#[cfg(test)]
mod tests;
