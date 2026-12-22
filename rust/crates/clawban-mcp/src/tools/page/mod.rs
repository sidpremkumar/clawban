//! A board as a page the user can see in a chat, on any device T3 runs on: a still, without scripts or anything from
//! the network. Its colours are T3's own. T3 opens only web links from a page, so it has no `clawban://` ones.

#[cfg(test)]
mod tests;

use clawban_domain::board::column::Column;
use clawban_domain::board::{Board, BoardContext};
use clawban_domain::card::{Card, Priority};
use clawban_domain::chat::text::one_line;
use clawban_domain::pr::{PrChecks, PrDetails, PrReview, PrState, PullRequestRef};
use clawban_domain::time::Timestamp;
use clawban_engine::for_mcp::{Day, private_files};
use clawban_engine::query::Seen;
use serde::{Deserialize, Serialize};

use super::refusal::Refusal;
use super::{Answer, Ask, Tool, ToolError};

/// Cards a column shows before the rest fold away.
const IN_COLUMN: usize = 8;
/// The latest closed cards it lists.
const CLOSED: usize = 10;
/// The tallest frame T3 gives a page. It measures the page and shrinks the frame to fit.
const HEIGHT: u32 = 2000;
const STYLE: &str = include_str!("page.css");

/// What the page needs besides the board.
struct Shown<'a> {
    on: BoardContext<'a>,
    now: Timestamp,
    today: Day,
    /// The time of day, as the user's clock has it.
    clock: String,
    day_of: &'a dyn Fn(Timestamp) -> Day,
    pulls: &'a [PrDetails],
}

fn escaped(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

fn pill(text: &str, tone: &str) -> String {
    format!("<span class=\"pill {tone}\">{}</span>", escaped(text))
}

fn dim(text: &str) -> String {
    format!("<span class=\"dim\">{}</span>", escaped(text))
}

/// A link when the address is one of the web, else only the text.
fn link(text: &str, address: Option<&str>, class: &str) -> String {
    let is_web = |a: &&str| {
        let a = a.to_ascii_lowercase();
        a.starts_with("https://") || a.starts_with("http://")
    };
    let text = escaped(text);
    match address.filter(is_web) {
        Some(to) => format!("<a class=\"{class}\" href=\"{}\">{text}</a>", escaped(to)),
        None => format!("<span class=\"{class}\">{text}</span>"),
    }
}

/// "Dec 10".
fn short(day: Day) -> String {
    let text = day.short();
    text.split_once(", ")
        .map_or(text.clone(), |(_, date)| date.to_owned())
}

/// "#31 · checks failing · approved".
fn pull_link(pull: &PullRequestRef, known: Option<&PrDetails>) -> String {
    let mut parts = vec![format!("#{}", pull.number)];
    let state = known.map(|d| d.state).or(pull.state);
    match state {
        Some(state) if state != PrState::Open => parts.push(state.as_str().to_owned()),
        _ if known.is_some_and(|d| d.is_draft) => parts.push("draft".to_owned()),
        _ => {}
    }
    let mut class = "pr";
    if let Some(d) = known.filter(|d| d.state == PrState::Open) {
        let checks = match d.checks {
            PrChecks::Passing => Some("checks passing"),
            PrChecks::Failing => Some("checks failing"),
            PrChecks::Pending => Some("checks running"),
            PrChecks::None => None,
        };
        let review = match d.review {
            PrReview::Approved => Some("approved"),
            PrReview::ChangesRequested => Some("changes requested"),
            PrReview::ReviewRequired | PrReview::None => None,
        };
        parts.extend(checks.into_iter().chain(review).map(str::to_owned));
        if d.checks == PrChecks::Failing || d.review == PrReview::ChangesRequested {
            class = "pr bad";
        }
    }
    link(&parts.join(" · "), Some(&pull.url), class)
}

/// The title. It opens the agent's thread when there is one, else the card's issue.
fn title(card: &Card) -> String {
    let thread = card.agent.as_ref().and_then(|a| a.link.as_deref());
    let issue = card.linear_issue().map(|l| l.url.as_str());
    link(&card.title, thread.or(issue), "title")
}

impl Shown<'_> {
    /// How the card's agent is doing, as the app says it.
    fn state(&self, card: &Card) -> Option<String> {
        let agent = card.agent.as_ref()?;
        let is_turn = self.on.awaits_user(card, self.now);
        let text = agent.display_state(is_turn);
        let tone = if agent.needs_input() || is_turn {
            "warn"
        } else if self.on.board.has_failed_agent(card) {
            "bad"
        } else if agent.is_working() {
            "info"
        } else if agent.open_pr_count() > 0 || agent.all_prs_done() {
            "good"
        } else {
            ""
        };
        Some(pill(&text, tone))
    }

    fn card(&self, card: &Card) -> String {
        const PULLS: usize = 4;
        let mut about = Vec::new();
        if let Some(issue) = card.linear_issue() {
            about.push(link(&issue.identifier, Some(&issue.url), "id"));
        }
        match card.priority {
            Priority::Urgent => about.push(pill("Urgent", "bad")),
            Priority::High => about.push(pill("High", "warn")),
            _ => {}
        }
        if let Some(day) = card.due_date.map(self.day_of) {
            let is_late = day < self.today && !self.on.board.is_closed_column(card.column_id);
            about.push(if is_late {
                pill(&format!("Overdue {}", short(day)), "bad")
            } else {
                dim(&format!("Due {}", short(day)))
            });
        }
        if card.hands_off {
            about.push(dim("Hands-off"));
        }
        let mut work: Vec<_> = self.state(card).into_iter().collect();
        let pulls = card.agent.as_ref().map_or(&[][..], |a| &a.pull_requests);
        let known = |p: &PullRequestRef| self.pulls.iter().find(|d| d.url == p.url);
        work.extend(pulls.iter().take(PULLS).map(|p| pull_link(p, known(p))));
        if pulls.len() > PULLS {
            work.push(dim(&format!("+{} PRs", pulls.len() - PULLS)));
        }
        let rows = [about, work].into_iter().filter(|row| !row.is_empty());
        let rows = rows.map(|row| format!("<div class=\"row\">{}</div>", row.join(" ")));
        format!(
            "<article>{}{}</article>",
            title(card),
            rows.collect::<String>()
        )
    }

    fn cards<'c>(&self, cards: impl IntoIterator<Item = &'c Card>) -> String {
        cards.into_iter().map(|c| self.card(c)).collect()
    }

    fn header(&self, cards: &[Card]) -> String {
        let runs = |c: &&Card| {
            let agent = c.agent.as_ref();
            agent.is_some_and(|a| a.is_working() && !a.needs_input())
        };
        let running = cards.iter().filter(runs).count();
        let s = if running == 1 { "" } else { "s" };
        format!(
            "<header><h1>{}</h1><p class=\"dim\">{running} agent{s} running · Snapshot from {} at {}</p></header>",
            escaped(&self.on.board.name),
            self.today.short(),
            self.clock
        )
    }

    /// The cards whose agent waits on the user, then the inbox items that wait on them and on nobody else.
    fn needs_you(&self, cards: &[Card]) -> String {
        let board = self.on.board;
        let waiting = self.on.cards_needing_user(cards, self.now);
        let inbox = board.open_inbox();
        let inbox: Vec<_> = inbox
            .filter(|i| !i.is_held() && !board.is_pending_captain_review(i))
            .collect();
        if waiting.is_empty() && inbox.is_empty() {
            return "<p class=\"clear\">Nothing needs you right now.</p>".to_owned();
        }
        let mut out = format!(
            "<section class=\"need\"><h2>Needs you <span class=\"n\">{}</span></h2><ul>",
            waiting.len() + inbox.len()
        );
        for card in waiting {
            let why = card.agent.as_ref().and_then(|a| {
                if a.needs_input() {
                    a.waiting_request.as_ref()
                } else {
                    a.failure.as_ref()
                }
            });
            let why = why.map(|w| format!("<p>{}</p>", escaped(&one_line(w, 200))));
            out += &format!(
                "<li><div class=\"row\">{}{}</div>{}</li>",
                self.state(card).unwrap_or_default(),
                title(card),
                why.unwrap_or_default()
            );
        }
        for item in inbox {
            let tone = if item.kind.needs_user() { "warn" } else { "" };
            out += &format!(
                "<li><div class=\"row\">{}<strong>{}</strong> {}</div>",
                pill(item.kind.label(), tone),
                escaped(item.display_summary()),
                dim(&format!(
                    "{} old",
                    self.now.since(item.created_at).compact()
                ))
            );
            let options = item.options.iter().enumerate().map(|(at, option)| {
                let label = escaped(&option.label);
                if item.pick == Some(at) {
                    format!("<b>{label} (recommended)</b>")
                } else {
                    label
                }
            });
            let options = options.collect::<Vec<_>>().join(" · ");
            if !options.is_empty() {
                out += &format!("<p>{options}</p>");
            }
            out += "</li>";
        }
        out + "</ul></section>"
    }

    fn open_column(&self, column: &Column, cards: &[&Card]) -> String {
        let (first, rest) = cards.split_at(cards.len().min(IN_COLUMN));
        let rest = if rest.is_empty() {
            String::new()
        } else {
            let hidden = self.cards(rest.iter().copied());
            let count = rest.len();
            format!("<details><summary>Show {count} more</summary>{hidden}</details>")
        };
        format!(
            "<section><h2>{} <span class=\"n\">{}</span></h2>{}{rest}</section>",
            escaped(&column.name),
            cards.len(),
            self.cards(first.iter().copied())
        )
    }

    fn closed_column(&self, column: &Column, mut cards: Vec<&Card>) -> String {
        cards.sort_by_key(|c| std::cmp::Reverse(c.updated_at));
        let count = cards.len();
        let note = if count > CLOSED {
            format!("<p class=\"dim\">The {CLOSED} most recent of {count}.</p>")
        } else {
            String::new()
        };
        format!(
            "<details><summary>{} <span class=\"n\">{count}</span></summary><div class=\"cols\">{}</div>{note}</details>",
            escaped(&column.name),
            self.cards(cards.into_iter().take(CLOSED))
        )
    }

    /// `cards` are the board's.
    fn page(&self, cards: &[Card]) -> String {
        let board = self.on.board;
        let cards: Vec<Card> = {
            let mut there: Vec<_> = cards
                .iter()
                .filter(|c| !c.pending_archive)
                .cloned()
                .collect();
            there.sort_by(|a, b| a.sort_order.total_cmp(&b.sort_order));
            there
        };
        let columns = board.columns.iter().filter(|c| !c.hidden).map(|column| {
            let there = cards.iter().filter(|c| c.column_id == column.id);
            (column, there.collect::<Vec<_>>())
        });
        let (closed, open): (Vec<_>, Vec<_>) =
            columns.partition(|(column, _)| board.is_closed_column(column.id));
        let (empty, filled): (Vec<_>, Vec<_>) =
            open.into_iter().partition(|(_, cards)| cards.is_empty());

        let mut out = format!(
            "<!doctype html><html><head><meta charset=\"utf-8\"><meta name=\"viewport\" \
             content=\"width=device-width, initial-scale=1\"><title>{}</title><style>{STYLE}</style></head><body><main>",
            escaped(&board.name)
        );
        out += &self.header(&cards);
        out += &self.needs_you(&cards);
        if !filled.is_empty() {
            let filled = filled
                .iter()
                .map(|(column, cards)| self.open_column(column, cards));
            out += &format!("<div class=\"cols\">{}</div>", filled.collect::<String>());
        }
        if !empty.is_empty() {
            let names = empty.iter().map(|(column, _)| escaped(&column.name));
            let names = names.collect::<Vec<_>>().join(", ");
            out += &format!("<p class=\"dim\">Empty: {names}</p>");
        }
        for (column, cards) in closed.into_iter().filter(|(_, cards)| !cards.is_empty()) {
            out += &self.closed_column(column, cards);
        }
        out + "</main></body></html>"
    }
}

impl Ask<'_> {
    fn page_of(&self, board: &Board) -> String {
        let (now, zone) = (self.engine.now(), &*self.engine.ports().zone);
        let missions = self.view.facts(board, Seen::at(now));
        let clock = (now + zone.utc_offset(now)).to_string();
        let desk = self.engine.services();
        let cards = self.view.cards_on(board.id);
        let urls = cards.flat_map(|c| c.agent.iter().flat_map(|a| &a.pull_requests));
        let known = urls.filter_map(|p| desk.as_ref()?.tools.eyes.pull(&p.url));
        let pulls: Vec<_> = known.collect();
        let shown = Shown {
            on: board.with(&missions),
            now,
            today: Day::of(now, zone),
            clock: clock.get(11..16).unwrap_or_default().to_owned(),
            day_of: &|at| Day::of(at, zone),
            pulls: &pulls,
        };
        shown.page(self.view.all_cards().on(board.id))
    }
}

pub(super) struct ShowBoard;

#[derive(Deserialize)]
pub(super) struct ShowArgs {
    board: Option<String>,
}

#[derive(Serialize)]
pub(super) struct PageFile {
    path: String,
    title: String,
    height: u32,
}

impl Tool for ShowBoard {
    type Args = ShowArgs;
    type Output = PageFile;

    fn run(args: ShowArgs, ask: &Ask<'_>) -> Result<Answer<PageFile>, ToolError> {
        let board = ask.board_of_caller(args.board.as_deref())?;
        let folder = ask.engine.root().path().join("board-pages");
        let file = folder.join(format!("{}.html", board.id));
        private_files::write(&file, ask.page_of(board).as_bytes())
            .map_err(|why| Refusal::Page(why.to_string()))?;
        let name: String = board.name.chars().take(180).collect();
        let said = "The page is ready but the user can't see it yet. Show it now: call T3's `html_render` with the \
                    `path`, `title` and `height` below, as they are. Skip `html_preview` and don't rewrite the page. \
                    Then reply in one sentence at most, without repeating what the page shows.";
        let data = PageFile {
            path: file.display().to_string(),
            title: format!("{name} board"),
            height: HEIGHT,
        };
        Ok(Answer::Plain(said.to_owned(), data))
    }
}
