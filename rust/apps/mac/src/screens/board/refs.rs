//! The cards behind a count of the next bar: working, open or done ones, of the board or of one mission.

#[cfg(test)]
use std::cell::Cell;
use std::cell::OnceCell;
use std::rc::Rc;

use clawban_domain::board::BoardContext;
use clawban_domain::board::card_refs::{self, CardRefs, Counts, Filter};
use clawban_domain::board::column::Column;
use clawban_domain::board::mission_facts::MissionFacts;
use clawban_domain::card::Card;
use clawban_domain::card::needs_you::NeedsYou;
use clawban_domain::ids::{BoardId, CardId, MissionId};
use clawban_domain::pr::{PrDetails, PrState};
use clawban_domain::time::Timestamp;
use clawban_engine::query::View;
use clawban_kit::effects::spinner;
use clawban_kit::theme::{Theme, ThemeColor};
use clawban_kit::tokens::TypeRole;
use clawban_kit::ui::icons::{self, glyph};
use clawban_kit::ui::{Button, Chip, status_dot};
use clawban_store::settings::Settings;
use rune::{El, PointerPress, Tx, col, el, memo, row};

use super::columns::accent;
use super::listing::{Heading, Listing, Tab, line, tabs};
use super::menus;
use super::state::Popover;
use crate::shell::command::Command;
use crate::shell::kept::{Kept, Same};
use crate::shell::open;
use crate::shell::state::AppState;
use crate::shell::views::ring;

const FILTERS: [Filter; 3] = [Filter::Working, Filter::Open, Filter::Done];

fn name(filter: Filter) -> &'static str {
    match filter {
        Filter::Working => "Working",
        Filter::Open => "Open",
        Filter::Done => "Done",
    }
}

fn nothing(filter: Filter, in_mission: bool) -> &'static str {
    match (filter, in_mission) {
        (Filter::Working, _) => "No agents working right now.",
        (Filter::Open, false) => "No open cards on this board.",
        (Filter::Open, true) => "No open cards in this mission.",
        (Filter::Done, false) => "No done cards yet.",
        (Filter::Done, true) => "No done cards in this mission yet.",
    }
}

/// What was made of the cards in the popover last.
#[derive(Default)]
pub struct Lists {
    all: Kept<Sources, Listed>,
    /// By the revision of all and the filter.
    grouped: Kept<(u64, Filter), Grouped>,
    /// How many lines were built.
    #[cfg(test)]
    pub built: Cell<usize>,
}

/// What the lists are put together from. The time isn't here: it only decides whether a card awaits the user, which each
/// row is asked for as it is drawn.
#[derive(PartialEq)]
struct Sources {
    /// The boards and cards as they were.
    view: Same<View>,
    board: BoardId,
    mission: Option<MissionId>,
    /// As GitHub last told of them.
    read: Option<Rc<[PrDetails]>>,
    starting: Vec<CardId>,
    /// The colours of the columns.
    settings: Same<Settings>,
}

struct Listed {
    facts: Vec<MissionFacts>,
    counts: Counts,
    /// The mission's.
    title: Option<String>,
}

/// What the filter keeps, top to bottom.
struct Grouped {
    lines: Vec<Line>,
    headers: usize,
    /// The cards' own, without the columns between them.
    keys: Rc<[Rc<str>]>,
    ids: Vec<CardId>,
}

enum Line {
    Column {
        /// By its place, as if it had none: then the same names fade in and out when the filter changes.
        key: Rc<str>,
        /// Its place on the board, unless it is gone.
        column: Option<usize>,
        count: usize,
        is_first: bool,
    },
    /// The place of its card.
    Card(usize),
}

impl Lists {
    /// How often each was made: what is known of the board, and what the filter keeps of it.
    #[cfg(test)]
    pub fn counts(&self) -> [u64; 2] {
        [self.all.count(), self.grouped.count()]
    }
}

impl Grouped {
    fn of(refs: &CardRefs<'_>, filter: Filter) -> Self {
        let groups = refs.groups(filter);
        let has_headers = filter != Filter::Working;
        let (mut lines, mut ids) = (Vec::new(), Vec::new());
        for (nth, group) in groups.iter().enumerate() {
            if has_headers {
                let is_it = |c: &Column| group.column.is_some_and(|column| column.id == c.id);
                lines.push(Line::Column {
                    key: format!("refs-head-{}", lines.len()).into(),
                    column: refs.board.columns.iter().position(is_it),
                    count: group.cards.len(),
                    is_first: nth == 0,
                });
            }
            for card in &group.cards {
                lines.push(Line::Card(ids.len()));
                ids.push(card.id);
            }
        }
        Self {
            lines,
            headers: if has_headers { groups.len() } else { 0 },
            keys: ids.iter().map(|id| format!("ref-{id}").into()).collect(),
            ids,
        }
    }
}

pub fn view(
    app: &AppState,
    (anchor, filter, mission): (&'static str, Filter, Option<MissionId>),
    picked: usize,
) -> Option<El> {
    let look = app.look();
    let theme = &*look;
    let view = app.view()?;
    let board = app.board(&view)?;
    let lists = &app.board_screen()?.refs;
    let (seen, settings) = (app.seen_here(), app.settings());
    let sources = Sources {
        view: Same::of(&view),
        board: board.id,
        mission,
        read: app.agents().map(|agents| Rc::clone(&agents.pulls)),
        starting: seen.starting.to_vec(),
        settings: Same::of(&settings),
    };
    let cards: OnceCell<Vec<&Card>> = OnceCell::new();
    let refs = || CardRefs {
        board,
        cards: cards.get_or_init(|| view.cards_on(board.id).collect()),
        starting: seen.starting,
        mission,
    };
    let listed = lists.all.get(sources, |_| {
        let mut missions = view.missions_on(board.id).iter();
        let of = missions.find(|m| Some(m.id) == mission);
        Listed {
            facts: view.facts(board, seen),
            counts: refs().counts(),
            title: of.map(|m| m.title.clone()),
        }
    });
    let from = (listed.revision, filter);
    let shown = lists.grouped.get(from, |_| Grouped::of(&refs(), filter));
    let on = board.with(&listed.facts);
    let made = (shown.revision, look.revision);
    let build = |line: El| {
        #[cfg(test)]
        lists.built.set(lists.built.get() + 1);
        line
    };
    let body = shown.lines.iter().filter_map(|each| match each {
        Line::Column {
            key,
            column,
            count,
            is_first,
        } => Some(memo(key, made, || {
            let column = column.map(|at| &board.columns[at]);
            let color = column.map(|c| accent(c, &settings.appearance, theme));
            let name = column.map_or("Other", |c| c.name.as_str());
            build(header(theme, name, color, *count, *is_first))
        })),
        Line::Card(index) => {
            let (key, card) = (&shown.keys[*index], view.card(shown.ids[*index])?);
            let is_picked = *index == picked;
            let awaits = on.awaits_user(card, seen.now);
            Some(memo(key, (made, is_picked, awaits), || {
                let is_starting = seen.starting.contains(&card.id);
                let with_column = filter == Filter::Working;
                let said = card_refs::status_line(card, on, is_starting, with_column, seen.now);
                let site = (on, &*settings, seen.now);
                let shell = line(theme, key, is_picked);
                build(entry(theme, shell, card, site, said.as_ref(), is_starting))
            }))
        }
    });
    let body = body.collect();
    let (counts, title) = (&listed.counts, &listed.title);
    let heading = Heading {
        icon: if title.is_some() {
            &icons::FLAG
        } else {
            icons::named("rectangle.split.3x1")
        },
        title: title.clone().unwrap_or_else(|| "Board cards".to_owned()),
        said: counts.summary(),
        button: None,
    };
    let p = &theme.p;
    let tabs = tabs(
        theme,
        FILTERS.map(|tab| Tab {
            tab,
            name: name(tab),
            count: match tab {
                Filter::Working => counts.working,
                Filter::Open => counts.open,
                Filter::Done => counts.done,
            },
            tint: match tab {
                Filter::Working => p.working(),
                Filter::Open => p.blue,
                Filter::Done => p.green,
            },
        }),
        filter,
        pick_filter,
    );
    let copied = shown.clone();
    let listing = Listing {
        anchor: anchor.to_owned(),
        width: theme.t.scaled(480.0),
        heading,
        tabs,
        height: theme.t.scaled(list_height(shown.headers, shown.keys.len())),
        body,
        rows: Rc::clone(&shown.keys),
        empty: nothing(filter, mission.is_some()),
        note: Some("Click a card to show it on the board".to_owned()),
        keys: "↑↓ select · ↩ show · ⌘C copy link",
    };
    Some(listing.build(
        theme,
        picked,
        move |app, index, tx| show(app, shown.ids[index], tx),
        move |app, index, tx| {
            let view = app.view();
            if let Some(card) = view.as_ref().and_then(|v| v.card(copied.ids[index])) {
                tx.copy(card_refs::copied_reference(card));
            }
        },
    ))
}

/// As tall as its content, up to 420 points; then it scrolls.
#[expect(clippy::cast_precision_loss, reason = "a few hundred rows")]
fn list_height(headers: usize, rows: usize) -> f32 {
    (headers as f32 * 26.0 + rows as f32 * 40.0 + 16.0).min(420.0)
}

fn pick_filter(app: &mut AppState, to: Filter, _: &mut Tx) {
    if let Some(screen) = app.board_screen_mut()
        && let Some(Popover::Refs { filter, .. }) = &mut screen.popover
    {
        *filter = to;
        screen.picked = 0;
    }
}

fn show(app: &mut AppState, card: CardId, tx: &mut Tx) {
    app.close_popover();
    app.show_card(card, tx);
}

fn header(
    theme: &Theme,
    name: &str,
    color: Option<ThemeColor>,
    count: usize,
    is_first: bool,
) -> El {
    let p = &theme.p;
    row()
        .w_full()
        .shrink_by(0.0)
        .center_y()
        .gap(6.0)
        .px(8.0)
        .pt(if is_first { 2.0 } else { 9.0 })
        .pb(3.0)
        .children(color.map(|color| status_dot(color, 8.0)))
        .child(
            theme
                .strong(name, TypeRole::Meta, p.text_dim)
                .role("heading"),
        )
        .child(theme.text(count.to_string(), TypeRole::Mono, p.text_faint))
}

fn entry(
    theme: &Theme,
    shell: El,
    card: &Card,
    (on, settings, now): (BoardContext<'_>, &Settings, Timestamp),
    said: Option<&String>,
    is_starting: bool,
) -> El {
    let p = &theme.p;
    let id = card.id;
    let agent = card.agent.as_ref();
    let is_working = is_starting || agent.is_some_and(|a| a.status.is_active());
    let need = NeedsYou::of(card, on, now);
    let failed = need.as_ref().map(|n| n.failed);
    let ink = match failed {
        Some(true) => p.red_text,
        Some(false) => p.amber_text,
        None if is_working => p.working(),
        None => p.text_faint,
    };
    let mark = match failed {
        _ if is_working => spinner(p.working().color(), 10.0, 1.5),
        Some(true) => glyph(theme, &icons::XMARK_OCTAGON_FILL, TypeRole::Meta, p.red),
        Some(false) => glyph(theme, &icons::ALERT_CIRCLE_FILL, TypeRole::Meta, p.amber),
        None => {
            let column = on.board.columns.iter().find(|c| c.id == card.column_id);
            let color = column.map(|c| accent(c, &settings.appearance, theme));
            status_dot(color.map_or(p.text_faint, |c| c.with_alpha(0.75)), 6.0)
        }
    };
    let words = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(1.0)
        .child(theme.strong(&card.title, TypeRole::Body, p.text).truncate())
        .children(said.map(|said| theme.text(said, TypeRole::Meta, ink).truncate()));
    let label = match said {
        Some(said) => format!("{}, {said}", card.title),
        None => card.title.clone(),
    };
    shell
        .label(label)
        .py(5.0)
        .help(format!("Show \"{}\" on the board", card.title))
        .on_press(move |app: &mut AppState, tx: &mut Tx| show(app, id, tx))
        .on_secondary_press(move |app: &mut AppState, at: PointerPress, tx: &mut Tx| {
            menus::open_reference(app, id, at, tx);
        })
        .child(el().size(14.0, 14.0).center().shrink_by(0.0).child(mark))
        .child(words)
        .children(chips(theme, card))
        .children(agent_buttons(theme, card))
}

/// A small button that is a chip.
fn chip(theme: &Theme, key: String, help: String, face: Chip) -> El {
    ring(theme, row())
        .key(key)
        .role("button")
        .label(help.clone())
        .help(help)
        .shrink_by(0.0)
        .radius(4.0)
        .focusable(true)
        .press_on_return()
        .child(face.build(theme).a11y_hidden())
}

fn chips(theme: &Theme, card: &Card) -> Vec<El> {
    let p = &theme.p;
    let id = card.id;
    let issue = card.linear_issue().map(|issue| {
        let name = &issue.identifier;
        let help = format!("Open {name} in Linear");
        chip(
            theme,
            format!("ref-issue-{id}"),
            help,
            Chip::new(name).mono(),
        )
        .on_press(move |app: &mut AppState, tx: &mut Tx| app.open_issue(id, tx))
    });
    let prs = card_refs::shown_prs(card);
    let more = prs.len().saturating_sub(2);
    let shown = prs.into_iter().take(2).map(|pr| {
        let mut face = Chip::new(format!("#{}", pr.number)).mono();
        match pr.state {
            Some(PrState::Merged) => face = face.tint(p.purple),
            Some(PrState::Open) => face = face.tint(p.green),
            _ => {}
        }
        let help = format!("Open PR #{}", pr.number);
        let url = pr.url.clone();
        chip(theme, format!("ref-pr-{id}-{}", pr.number), help, face).on_press(
            move |app: &mut AppState, tx: &mut Tx| app.open_pull_request_by_settings(&url, tx),
        )
    });
    let more = (more > 0).then(|| Chip::new(format!("+{more}")).build(theme));
    issue.into_iter().chain(shown).chain(more).collect()
}

fn agent_buttons(theme: &Theme, card: &Card) -> Vec<El> {
    let id = card.id;
    let Some(agent) = &card.agent else {
        return Vec::new();
    };
    let chat = agent.can_chat().then(|| {
        Button::icon(&icons::BUBBLE, "Open agent chat")
            .key(format!("ref-chat-{id}"))
            .on_press(move |app: &mut AppState, tx| {
                app.close_popover();
                app.run(Command::OpenAgent(id), tx);
            })
            .build(theme)
    });
    let outside = open::can_open(agent).then(|| {
        Button::icon(&icons::OPEN_OUT, open::label(agent.effective_runtime()))
            .key(format!("ref-open-{id}"))
            .on_press(move |app: &mut AppState, tx| {
                app.close_popover();
                app.run(Command::OpenAgentApp(id), tx);
            })
            .build(theme)
    });
    chat.into_iter().chain(outside).collect()
}
