//! What a board's captain, its minion and the mates of its missions tell each other, and what a chat with the user asks
//! them.

use std::collections::HashSet;
use std::thread;

use clawban_domain::agent_runtime::{RuntimeKind, ThreadMessage};
use clawban_domain::board::Board;
use clawban_domain::board::link::DeepLink;
use clawban_domain::card::agent::AgentStatus;
use clawban_domain::chat::text::{cap, flatten};
use clawban_domain::coordinator::{CoordinatorThread, CrewMember, CrewMessage};
use clawban_domain::ids::{MessageId, MissionId};
use clawban_domain::inbox::messages::Responder;
use clawban_domain::inbox::settled_item_ids;
use clawban_domain::mission::model::{Mission, find};
use clawban_domain::time::Timestamp;
use clawban_engine::command::{CoordinatorCommand, InboxCommand};
use clawban_engine::outbound;
use serde::{Deserialize, Serialize};

use super::lookup::given;
use super::messages::{automated, cut};
use super::refusal::Refusal;
use super::{Answer, Ask, Tool, ToolError, dry_run, needed, reason};
use crate::auth;
use crate::authz::Who;

/// How many of a thread's last messages are looked at for an answer.
const LOOKED_AT: usize = 12;
/// Most characters of what the captain told the minion that an item it settles keeps.
const SETTLED_WITH: usize = 160;

fn limited(text: &str) -> String {
    text.chars().take(CrewMessage::TEXT_LIMIT).collect()
}

impl Ask<'_> {
    /// Sends it to a coordinator's thread or pane.
    pub(super) fn tell(
        &self,
        to: &CoordinatorThread,
        message: &str,
    ) -> Result<outbound::Answer<()>, String> {
        let desk = self.desk().map_err(|why| why.to_string())?;
        let sent = desk.tools.out.send_to_coordinator(to, &automated(message));
        sent.map_err(|why| reason(&why))
    }

    fn post(
        &self,
        board: &Board,
        mission: &Mission,
        from: CrewMember,
        to: CrewMember,
        text: &str,
    ) -> Result<(), ToolError> {
        let message = CrewMessage {
            id: MessageId::random_from(auth::random()?),
            from,
            mission_id: Some(mission.id),
            to: Some(to),
            text: text.to_owned(),
            created_at: self.engine.now(),
        };
        let post = CoordinatorCommand::Post(board.id, Box::new(message));
        self.engine.apply(post)?;
        Ok(())
    }
}

pub(super) struct TellMinion;

#[derive(Deserialize)]
pub(super) struct MinionArgs {
    board: Option<String>,
    message: Option<String>,
}

#[derive(Serialize)]
pub(super) struct Told {
    board: String,
    thread_id: String,
}

impl Tool for TellMinion {
    type Args = MinionArgs;
    type Output = Told;

    fn run(args: MinionArgs, ask: &Ask<'_>) -> Result<Answer<Told>, ToolError> {
        let board = ask.board_of_caller(args.board.as_deref())?;
        let message = needed(args.message.as_deref(), "message")?;
        match ask.guard.caller.who {
            Who::Minion { .. } => return Err(Refusal::MinionTellsMinion.into()),
            Who::MissionMate { .. } => return Err(Refusal::MateTellsMinion.into()),
            Who::User | Who::Card { .. } | Who::Captain { .. } => {}
        }
        let name = &board.name;
        let minion = board.minion.as_ref();
        let minion = &minion
            .ok_or_else(|| Refusal::NoMinion(name.clone()))?
            .thread;
        // The captain passes on what the user wants, so this isn't fenced.
        let text = format!(
            "[Captain] {message} (Do it; put only what the user needs in their inbox with clawban_tell_mate.)"
        );
        let sent = ask.tell(minion, &text);
        let sent = sent.map_err(|why| Refusal::NotSent {
            thread: minion.thread_id.clone(),
            why,
            hint: "",
        })?;
        let told = Told {
            board: board.id.to_string(),
            thread_id: minion.thread_id.to_string(),
        };
        if sent == outbound::Answer::DryRun {
            let would = format!("the message would have been sent to the minion of \"{name}\"");
            return Ok(Answer::Plain(dry_run(&would), told));
        }
        // "Re: ib-1a2b3c …" settles that item, so the user isn't asked about it any more.
        for item in settled_item_ids(message) {
            let settle = InboxCommand::Answer {
                board: board.id,
                item,
                answer: cap(&flatten(message), SETTLED_WITH),
                by: Responder::Captain,
            };
            // One that is settled already, or is another board's, stays as it is.
            let _ = ask.engine.apply(settle);
        }
        let thread = &minion.thread_id;
        let said = format!("Sent to the minion of \"{name}\" (thread {thread}).");
        Ok(Answer::Plain(said, told))
    }
}

pub(super) struct PostToBoard;

#[derive(Deserialize)]
pub(super) struct PostArgs {
    board: Option<String>,
    text: Option<String>,
}

#[derive(Serialize)]
pub(super) struct Posted {
    mission: String,
    delivered: bool,
}

impl Tool for PostToBoard {
    type Args = PostArgs;
    type Output = Posted;

    fn run(args: PostArgs, ask: &Ask<'_>) -> Result<Answer<Posted>, ToolError> {
        let board = ask.board_of_caller(args.board.as_deref())?;
        let own = match ask.guard.caller.who {
            Who::MissionMate { mission, .. } => ask.view.mission(mission),
            _ => None,
        };
        let own = own.filter(|(on, _)| on.id == board.id);
        let (_, mission) = own.ok_or(Refusal::NotAMate)?;
        let text = limited(needed(args.text.as_deref(), "text")?);
        let title = &mission.title;
        let from = CrewMember::MissionMate(title.clone());
        ask.post(board, mission, from, CrewMember::Captain, &text)?;
        let posted = |said: String, delivered| {
            let mission = title.clone();
            Ok(Answer::Plain(said, Posted { mission, delivered }))
        };
        let Some(captain) = &board.captain else {
            let said = "Posted to the board. It has no captain to tell, so the user sees it on the message board.";
            return posted(said.to_owned(), false);
        };
        let fence = ask.fence()?;
        let message = format!(
            "[Clawban] Mission mate for \"{title}\": {}\n{}",
            fence.inline(&text),
            fence.instruction()
        );
        match ask.tell(&captain.thread, &message) {
            Ok(outbound::Answer::Done(())) => posted(
                "Posted to the board and told the board's captain.".to_owned(),
                true,
            ),
            Ok(outbound::Answer::DryRun) => {
                let told = dry_run("the board's captain would have been told");
                posted(format!("Posted to the board. {told}"), false)
            }
            Err(why) => posted(
                format!(
                    "Posted to the board, but couldn't reach the board's captain ({why}); it will see the post in \
                     clawban_board_status."
                ),
                false,
            ),
        }
    }
}

pub(super) struct TellMissionMate;

#[derive(Deserialize)]
pub(super) struct MateArgs {
    board: Option<String>,
    mission: Option<String>,
    text: Option<String>,
}

#[derive(Serialize)]
pub(super) struct ToldMate {
    mission: String,
    thread_id: String,
}

impl Tool for TellMissionMate {
    type Args = MateArgs;
    type Output = ToldMate;

    fn run(args: MateArgs, ask: &Ask<'_>) -> Result<Answer<ToldMate>, ToolError> {
        let board = ask.board_of_caller(args.board.as_deref())?;
        match ask.guard.caller.who {
            Who::Captain { board: own } if own == board.id => {}
            Who::Captain { .. } => return Err(Refusal::OtherCaptain(board.name.clone()).into()),
            _ => return Err(Refusal::NotTheCaptain.into()),
        }
        let text = limited(needed(args.text.as_deref(), "text")?);
        let missions = ask.view.missions_on(board.id).iter();
        let open: Vec<_> = missions.filter(|m| m.phase.is_open()).cloned().collect();
        let named = given(args.mission.as_deref()).and_then(|name| find(Some(name), &open, None));
        let mission = named.ok_or_else(|| {
            let names: Vec<_> = open.iter().map(|m| format!("\"{}\"", m.title)).collect();
            if names.is_empty() {
                Refusal::NoOpenMission(board.name.clone())
            } else {
                Refusal::WhichMission(names.join(", "))
            }
        })?;
        let title = &mission.title;
        let mate = mission.mate.as_ref();
        let mate = &mate
            .ok_or_else(|| Refusal::NoMateYet(title.clone()))?
            .thread;
        let to = CrewMember::MissionMate(title.clone());
        ask.post(board, mission, CrewMember::Captain, to, &text)?;
        let message = format!(
            "[Board captain] {text}\n(Reply to the board's captain with clawban_post_to_board; ask the user with \
             clawban_mission_ask.)"
        );
        let sent = ask.tell(mate, &message);
        let sent = sent.map_err(|why| Refusal::MateUnreached(title.clone(), why))?;
        let said = match sent {
            outbound::Answer::Done(()) => {
                format!("Sent to the mate of \"{title}\" and kept on the message board.")
            }
            outbound::Answer::DryRun => {
                let would = format!("the mate of \"{title}\" would have been told");
                format!("Kept on the message board. {}", dry_run(&would))
            }
        };
        let told = ToldMate {
            mission: title.clone(),
            thread_id: mate.thread_id.to_string(),
        };
        Ok(Answer::Plain(said, told))
    }
}

pub(super) struct AskBoardMate;

#[derive(Deserialize)]
pub(super) struct QuestionArgs {
    board: Option<String>,
    mission: Option<String>,
    question: Option<String>,
}

#[derive(Serialize)]
pub(super) struct Heard {
    board: String,
    board_link: String,
    thread_id: String,
    /// "captain" or "mate".
    asked: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    mission_link: Option<String>,
    answered: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    still_working: Option<bool>,
    /// Fenced already.
    #[serde(skip_serializing_if = "Option::is_none")]
    reply: Option<String>,
}

/// Who is asked.
struct Expert<'a> {
    board: &'a Board,
    thread: &'a CoordinatorThread,
    name: String,
    role: &'static str,
    mission: Option<MissionId>,
}

impl Expert<'_> {
    /// Where its answers are when they can't be passed on.
    fn chat(&self) -> String {
        let link = match self.mission {
            Some(mission) => DeepLink::Mission(mission),
            None => DeepLink::Captain(self.board.id),
        };
        link.to_string()
    }

    fn unheard(&self) -> Heard {
        Heard {
            board: self.board.name.clone(),
            board_link: DeepLink::Board(self.board.id).to_string(),
            thread_id: self.thread.thread_id.to_string(),
            asked: self.role,
            mission_link: self.mission.map(|_| self.chat()),
            answered: false,
            still_working: None,
            reply: None,
        }
    }
}

/// Tells messages apart.
fn key(message: &ThreadMessage) -> (Option<Timestamp>, String) {
    (message.at, message.text.clone())
}

impl Ask<'_> {
    /// The open mission `text` means, on `board` or else on any.
    fn open_mission(
        &self,
        text: &str,
        board: Option<&Board>,
    ) -> Result<(&Board, &Mission), Refusal> {
        let id = match DeepLink::parse(text) {
            Some(DeepLink::Mission(id)) => Some(id.to_string()),
            _ => None,
        };
        let name = id.as_deref().unwrap_or(text);
        let boards = self.view.workspace().boards.iter();
        let boards = boards.filter(|b| board.is_none_or(|board| board.id == b.id));
        let hits: Vec<_> = boards
            .filter_map(|b| {
                let missions = self.view.missions_on(b.id);
                let open: Vec<_> = missions.iter().filter(|m| m.phase.is_open()).collect();
                let copies: Vec<_> = open.iter().map(|m| (*m).clone()).collect();
                let found = find(Some(name), &copies, None)?.id;
                Some((b, open.into_iter().find(|m| m.id == found)?))
            })
            .collect();
        match hits.as_slice() {
            [hit] => Ok(*hit),
            [] => Err(Refusal::UnknownMission(
                name.to_owned(),
                board.map_or_else(String::new, |b| format!(" on \"{}\"", b.name)),
            )),
            several => {
                let all = several
                    .iter()
                    .map(|(_, m)| format!("{} = {}", m.title, m.id));
                let all = all.collect::<Vec<_>>().join(", ");
                Err(Refusal::SeveralMissions(name.to_owned(), all))
            }
        }
    }

    fn expert(&self, args: &QuestionArgs) -> Result<Expert<'_>, ToolError> {
        let Some(text) = given(args.mission.as_deref()) else {
            let board = self.board_in_scope(args.board.as_deref())?;
            let captain = board.captain.as_ref();
            let captain = captain.ok_or_else(|| Refusal::NobodyToAsk(board.name.clone()))?;
            return Ok(Expert {
                board,
                thread: &captain.thread,
                name: format!("\"{}\"'s captain", board.name),
                role: "captain",
                mission: None,
            });
        };
        // A mission's id is enough, so a board that can't be found is no trouble.
        let board = given(args.board.as_deref());
        let board = board.and_then(|text| self.board_in_scope(Some(text)).ok());
        let (board, mission) = self.open_mission(text, board)?;
        let title = &mission.title;
        let mate = mission.mate.as_ref();
        let mate = mate.ok_or_else(|| Refusal::NoMateToAsk(title.clone()))?;
        Ok(Expert {
            board,
            thread: &mate.thread,
            name: format!("the mate of mission \"{title}\" on \"{}\"", board.name),
            role: "mate",
            mission: Some(mission.id),
        })
    }

    /// Waits for what `expert` says that isn't in `before`. Says too whether it has finished.
    fn wait_for_reply(
        &self,
        expert: &Expert<'_>,
        before: &HashSet<(Option<Timestamp>, String)>,
    ) -> (Vec<String>, bool) {
        let patience = self.wiring.patience;
        let lookups = &self.engine.ports().lookups;
        let end = self.engine.now() + patience.whole();
        let (mut said, mut is_done) = (Vec::new(), false);
        for look in 0..=patience.looks {
            if look > 0 {
                thread::sleep(patience.pause);
            }
            let read = lookups.t3_conversation(&expert.thread.thread_id, LOOKED_AT);
            if let Ok((now, messages)) = read {
                let new = messages
                    .into_iter()
                    .filter(|m| m.by_agent && !m.text.is_empty() && !before.contains(&key(m)));
                said = new.map(|m| m.text).collect();
                is_done = !now.status.is_active() && now.status != AgentStatus::Waiting;
                if is_done && !said.is_empty() {
                    break;
                }
            }
            // Looking takes time as well.
            if self.engine.now() >= end {
                break;
            }
        }
        (said, is_done)
    }
}

impl Tool for AskBoardMate {
    type Args = QuestionArgs;
    type Output = Heard;

    fn run(args: QuestionArgs, ask: &Ask<'_>) -> Result<Answer<Heard>, ToolError> {
        if ask.guard.caller.who != Who::User {
            return Err(Refusal::OnlyForChats.into());
        }
        let question = limited(needed(args.question.as_deref(), "question")?);
        let expert = ask.expert(&args)?;
        let (name, thread) = (&expert.name, &expert.thread.thread_id);
        if ask.thread == Some(thread) {
            return Err(Refusal::AsksItself.into());
        }
        let is_t3 = expert.thread.effective_runtime() == RuntimeKind::T3;
        let desk = ask.desk()?;
        let unreached = |why: String| Refusal::Unreached(name.clone(), why);
        let before: HashSet<_> = if is_t3 && desk.tools.out.is_live() {
            // Without it an old message could pass for the answer.
            let lookups = &ask.engine.ports().lookups;
            let read = lookups.t3_conversation(thread, LOOKED_AT);
            let (_, messages) = read.map_err(|why| unreached(reason(&why)))?;
            let theirs = messages.iter().filter(|m| m.by_agent);
            theirs.map(key).collect()
        } else {
            HashSet::new()
        };
        let fence = ask.fence()?;
        let message = format!(
            "[Clawban] The user is in a PR review chat and its review agent asks {name}:\n\n{}\n{}\n\n(Answer here in \
             plain text, concisely; your reply is passed back to that chat. Don't change anything for this.)",
            fence.instruction(),
            fence.block(&question)
        );
        let sent = ask.tell(expert.thread, &message).map_err(unreached)?;
        let (chat, unheard) = (expert.chat(), expert.unheard());
        if sent == outbound::Answer::DryRun {
            let would = format!("{name} would have been asked");
            return Ok(Answer::Plain(dry_run(&would), unheard));
        }
        if !is_t3 {
            let said = format!(
                "Asked {name}. It runs on Rex, whose replies can't be read from here, so the answer will be in its chat \
                 ({chat}); tell the user."
            );
            return Ok(Answer::Plain(said, unheard));
        }
        let (said, is_done) = ask.wait_for_reply(&expert, &before);
        if said.is_empty() {
            let seconds = ask.wiring.patience.whole().as_seconds();
            let said = format!(
                "Asked {name}, but it hasn't answered within {seconds} seconds (it may be busy). The question is \
                 delivered; its answer will be in its chat ({chat}). Tell the user and carry on without it."
            );
            return Ok(Answer::Plain(said, unheard));
        }
        let fence = ask.fence()?;
        let mut letters = name.chars();
        let first = letters.next().map(char::to_uppercase);
        let name: String = first.into_iter().flatten().chain(letters).collect();
        let how = if is_done {
            "."
        } else {
            " (partly; it was still writing)."
        };
        let summary = format!("{}\n{name} answered{how}", fence.instruction());
        let heard = Heard {
            answered: true,
            still_working: Some(!is_done),
            reply: Some(fence.block(&cut(&said.join("\n\n")))),
            ..unheard
        };
        Ok(Answer::Plain(summary, heard))
    }
}
