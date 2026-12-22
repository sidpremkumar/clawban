//! The user's Inbox: what a board's minion puts there, and what becomes of it.

use clawban_domain::board::link::DeepLink;
use clawban_domain::chat::text::{cap, flatten};
use clawban_domain::ids::InboxItemId;
use clawban_domain::inbox::messages::{self, Responder};
use clawban_domain::inbox::{
    HTML_LIMIT, InboxItem, InboxKind, InboxOption, SUMMARY_LIMIT, strip_kind_tag, summary_from,
};
use clawban_engine::command::InboxCommand;
use clawban_engine::outbound;
use serde::{Deserialize, Serialize};

use super::lookup::{given, is_same};
use super::refusal::Refusal;
use super::show::InboxInfo;
use super::sketch::Sketch;
use super::{Answer, Ask, Tool, ToolError, dry_run, needed};
use crate::auth;
use crate::authz::Who;

pub(super) struct TellMate;

#[derive(Deserialize)]
pub(super) struct TellArgs {
    board: Option<String>,
    message: Option<String>,
    kind: Option<String>,
    summary: Option<String>,
    card: Option<String>,
    options: Option<Vec<OptionArg>>,
    pick: Option<Pick>,
    html: Option<String>,
    sketch: Option<Sketch>,
}

#[derive(Deserialize)]
#[serde(untagged, expecting = "`options` must be a list of {label, detail?}")]
enum OptionArg {
    Label(String),
    Full {
        label: Option<String>,
        detail: Option<String>,
    },
}

impl OptionArg {
    fn read(self) -> Result<InboxOption, Refusal> {
        let (label, detail) = match self {
            Self::Label(label) => (Some(label), None),
            Self::Full { label, detail } => (label, detail),
        };
        let label = label.map(|label| flatten(&label)).unwrap_or_default();
        if label.is_empty() {
            return Err(Refusal::OptionWithoutLabel);
        }
        let detail = given(detail.as_deref()).map(str::to_owned);
        Ok(InboxOption { label, detail })
    }
}

/// The option the minion would take, by its place or its label.
#[derive(Deserialize)]
#[serde(
    untagged,
    expecting = "`pick` must be an option's 0-based index or its label"
)]
enum Pick {
    Place(i64),
    Label(String),
}

impl Pick {
    fn among(&self, options: &[InboxOption]) -> Result<usize, Refusal> {
        if options.is_empty() {
            return Err(Refusal::PickWithoutOptions);
        }
        let place = match self {
            Self::Place(place) => usize::try_from(*place).ok(),
            Self::Label(label) => {
                let label = label.trim();
                let place = || options.iter().position(|o| is_same(&o.label, label));
                label.parse().ok().or_else(place)
            }
        };
        let place = place.filter(|place| *place < options.len());
        place.ok_or(Refusal::NoSuchPick(options.len() - 1))
    }
}

fn kind(name: Option<&str>) -> Result<InboxKind, Refusal> {
    let Some(name) = name else {
        return Ok(InboxKind::Decision);
    };
    match name.trim().to_lowercase().as_str() {
        "decision" => Ok(InboxKind::Decision),
        "action" => Ok(InboxKind::Action),
        "fyi" => Ok(InboxKind::Fyi),
        _ => Err(Refusal::InboxKind),
    }
}

impl Tool for TellMate {
    type Args = TellArgs;
    type Output = InboxInfo;

    fn run(args: TellArgs, ask: &Ask<'_>) -> Result<Answer<InboxInfo>, ToolError> {
        let board = ask.board_or_own(args.board.as_deref())?;
        let message = needed(args.message.as_deref(), "message")?;
        if board.captain.is_none() {
            return Err(Refusal::NoCaptain(board.name.clone()).into());
        }
        if board.minion.is_none() {
            return Err(Refusal::NoMinionToTell(board.name.clone()).into());
        }
        if ask.guard.caller.who != (Who::Minion { board: board.id }) {
            return Err(Refusal::NotTheMinion.into());
        }
        let card = args.card.as_deref();
        let card = card.map(|text| ask.find_card(Some(text), Some(board)));
        let card = card.transpose()?.map(|card| card.id);
        let options = args.options.unwrap_or_default().into_iter();
        let options: Vec<_> = options.map(OptionArg::read).collect::<Result<_, _>>()?;
        let pick = args.pick.map(|pick| pick.among(&options)).transpose()?;
        let kind = kind(args.kind.as_deref())?;
        let html = match (args.html, &args.sketch) {
            (Some(html), _) => Some(html),
            (None, sketch) => sketch.as_ref().map(Sketch::html).transpose()?,
        };

        let detail = strip_kind_tag(message);
        let summary = flatten(args.summary.as_deref().unwrap_or_default());
        let summary = match strip_kind_tag(&summary) {
            "" => summary_from(detail),
            summary => cap(summary, SUMMARY_LIMIT),
        };
        let id = InboxItemId::random_from(auth::random()?);
        let mut item = InboxItem::new(id, kind, summary, detail, ask.engine.now());
        item.card_id = card;
        item.html = html.map(|html| html.chars().take(HTML_LIMIT).collect());
        (item.options, item.pick) = (options, pick);
        let said = format!(
            "Added {} ({}) to the user's inbox on \"{}\". Their answer comes back as a [User] Re: … message; carry on \
             with other work meanwhile.",
            item.id,
            kind.label().to_lowercase(),
            board.name
        );
        let info = InboxInfo::of(&item, ask);
        // The user isn't notified yet: the captain settles what it can first.
        ask.engine.apply(InboxCommand::Add {
            board: board.id,
            item: Box::new(item),
        })?;
        Ok(Answer::Under("inbox", said, info))
    }
}

pub(super) struct ReadInbox;

#[derive(Deserialize)]
pub(super) struct InboxArgs {
    board: Option<String>,
    include_resolved: Option<bool>,
}

#[derive(Serialize)]
pub(super) struct Items {
    board: String,
    link: String,
    open: Vec<InboxInfo>,
    #[serde(skip_serializing_if = "Option::is_none")]
    resolved: Option<Vec<InboxInfo>>,
}

impl Tool for ReadInbox {
    type Args = InboxArgs;
    type Output = Items;

    fn run(args: InboxArgs, ask: &Ask<'_>) -> Result<Answer<Items>, ToolError> {
        let board = ask.board_or_own(args.board.as_deref())?;
        let info = |item: &InboxItem| InboxInfo::of(item, ask);
        let open: Vec<_> = board.open_inbox().map(info).collect();
        let resolved = args.include_resolved == Some(true);
        let resolved: Option<Vec<_>> =
            resolved.then(|| board.resolved_inbox().into_iter().map(info).collect());
        let mut said = format!("{} open item(s) in \"{}\"'s inbox.", open.len(), board.name);
        if let Some(resolved) = &resolved {
            said += &format!(" {} resolved.", resolved.len());
        }
        let link = DeepLink::Inbox(board.id);
        let items = Items {
            board: board.name.clone(),
            link: link.to_string(),
            open,
            resolved,
        };
        Ok(Answer::Fenced(format!("{said} {}", link.markdown()), items))
    }
}

pub(super) struct ResolveItem;

#[derive(Deserialize)]
pub(super) struct ResolveArgs {
    item: Option<String>,
    answer: Option<String>,
    by: Option<By>,
    hold: Option<bool>,
}

#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum By {
    User,
    /// The captain, which older instructions call the mate.
    #[serde(alias = "captain")]
    Mate,
}

impl Tool for ResolveItem {
    type Args = ResolveArgs;
    type Output = InboxInfo;

    fn run(args: ResolveArgs, ask: &Ask<'_>) -> Result<Answer<InboxInfo>, ToolError> {
        let id = given(args.item.as_deref()).ok_or(Refusal::NoItem)?;
        let found = ask.view.inbox_item(id);
        let found = found.ok_or_else(|| Refusal::UnknownItem(id.to_owned()))?;
        let (board, item) = (found.board, found.item);
        ask.guard.board(board.id)?;
        let id = &item.id;
        if !item.is_open() {
            let how = item.resolution.as_deref().filter(|how| !how.is_empty());
            let how = how.map(|how| format!(" ({})", ask.quote(how)));
            return Err(Refusal::AlreadyResolved(id.clone(), how.unwrap_or_default()).into());
        }
        let now = |said: String| {
            let view = ask.engine.view();
            let now = view.inbox_item(id.as_str());
            let info = InboxInfo::of(now.map_or(item, |now| now.item), ask);
            Ok(Answer::Under("inbox", said, info))
        };
        let holds = args.hold == Some(true);
        let answer = flatten(args.answer.as_deref().unwrap_or_default());
        if matches!(ask.guard.caller.who, Who::Minion { .. }) {
            if holds || args.by.is_some() {
                return Err(ask.guard.minion_decides().into());
            }
            let why = if answer.is_empty() {
                "Withdrawn by the minion".to_owned()
            } else {
                format!("Withdrawn: {answer}")
            };
            let withdraw = InboxCommand::Withdraw {
                board: board.id,
                item: id.clone(),
                why,
            };
            ask.engine.apply(withdraw)?;
            return now(format!("Withdrew {id} from the user's inbox."));
        }
        if holds {
            let hold = InboxCommand::Hold {
                board: board.id,
                item: id.clone(),
                held: true,
            };
            ask.engine.apply(hold)?;
            return now(format!(
                "{id} is with you now: out of the user's inbox count and notifications. Resolve it with \
                 clawban_inbox_resolve once they've decided."
            ));
        }

        let by = match args.by {
            Some(By::Mate) => Responder::Captain,
            Some(By::User) | None => Responder::User,
        };
        let is_dismissed = answer.is_empty();
        // The minion has to have the answer before the item goes. It needn't hear that an FYI was dismissed.
        let is_told = !is_dismissed || item.kind.needs_user();
        if let Some(minion) = board.minion.as_ref().filter(|_| is_told) {
            let words = if is_dismissed { "dismissed" } else { &answer };
            let sent = ask.tell(&minion.thread, &messages::answer(item, words, by));
            if sent.map_err(Refusal::MinionUnreached)? == outbound::Answer::DryRun {
                let told = dry_run("the minion would have been told the answer");
                return now(format!("{told} {id} stays open."));
            }
        }
        let (board, item) = (board.id, id.clone());
        let said = if is_dismissed {
            ask.engine
                .apply(InboxCommand::Dismiss { board, item, by })?;
            format!("Dismissed {id}.")
        } else {
            let answer = InboxCommand::Answer {
                board,
                item,
                answer,
                by,
            };
            ask.engine.apply(answer)?;
            format!("Resolved {id}; the minion has the answer.")
        };
        now(said)
    }
}
