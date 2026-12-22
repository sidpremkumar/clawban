//! What the user does to a pull request on GitHub, and the review bar's own commands.
//!
//! All of it goes through [`AppState::act_on_pull`]. Without `--live` nothing is done and the user is told what would
//! have been.

use std::sync::Arc;

use clawban_domain::pr::action::ShellCommand;
use clawban_domain::pr::ids::PrId;
use clawban_engine::outbound::Answer;
use clawban_integrations::github::review::{DraftComment, MergeMethod, Verdict, WorkflowRun};
use rune::Tx;

use super::state::{Note, Outcome};
use crate::screens::bridge::act::Sent;
use crate::shell::state::AppState;

/// One thing done outside Clawban.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outward {
    Comment(String),
    LineComment {
        head_sha: String,
        comment: DraftComment,
    },
    Submit {
        head_sha: String,
        verdict: Verdict,
        summary: String,
        comments: Vec<DraftComment>,
    },
    Reply {
        thread: String,
        body: String,
    },
    Resolve {
        thread: String,
        resolved: bool,
    },
    Merge {
        method: MergeMethod,
        as_admin: bool,
    },
    /// Asks these people for a review.
    Ask(Vec<String>),
    TakeBack(String),
    Rerun(WorkflowRun),
    /// A button of the user's own. The command holds no value of the pull request: those are in its variables.
    Run {
        id: String,
        title: String,
        command: ShellCommand,
    },
}

impl Outward {
    /// "Clawban would …"
    pub fn would_have(&self, pr: &PrId) -> String {
        match self {
            Self::Comment(_) | Self::LineComment { .. } => format!("comment on {pr}"),
            Self::Submit { verdict, .. } => match verdict {
                Verdict::Approve => format!("approve {pr}"),
                Verdict::RequestChanges => format!("request changes on {pr}"),
                Verdict::Comment => format!("post a review on {pr}"),
            },
            Self::Reply { .. } => format!("reply to a review thread on {pr}"),
            Self::Resolve { resolved: true, .. } => format!("resolve a review thread on {pr}"),
            Self::Resolve { .. } => format!("reopen a review thread on {pr}"),
            Self::Merge { .. } => format!("merge {pr}"),
            Self::Ask(who) => format!("ask {} to review {pr}", who.join(", ")),
            Self::TakeBack(who) => format!("take back the request to {who} on {pr}"),
            Self::Rerun(_) => format!("rerun the failed jobs of {pr}"),
            Self::Run { title, .. } => format!("run “{title}” for {pr}"),
        }
    }

    /// What it says once it worked.
    fn done(&self) -> String {
        match self {
            Self::Comment(_) | Self::LineComment { .. } => "Comment posted.".to_owned(),
            Self::Submit { verdict, .. } => match verdict {
                Verdict::Approve => "Approved.",
                Verdict::RequestChanges => "Requested changes.",
                Verdict::Comment => "Review posted.",
            }
            .to_owned(),
            Self::Reply { .. } => "Reply posted.".to_owned(),
            Self::Resolve { resolved: true, .. } => "Thread resolved.".to_owned(),
            Self::Resolve { .. } => "Thread reopened.".to_owned(),
            Self::Merge { .. } => "Merged.".to_owned(),
            Self::Ask(who) => match who.as_slice() {
                [only] => format!("Review requested from {only}."),
                _ => "Review requested.".to_owned(),
            },
            Self::TakeBack(who) => format!("Removed the request to {who}."),
            Self::Rerun(_) => "Rerunning the failed jobs.".to_owned(),
            Self::Run { title, .. } => format!("{title}: done"),
        }
    }
}

/// Why it wasn't done.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ActError {
    /// The engine's gate has no act for it yet.
    #[error("This isn't available yet in this build. Do it on GitHub instead.")]
    NotYet,
    #[error("{0}")]
    #[cfg_attr(not(test), expect(dead_code, reason = "comes with the gate's acts"))]
    Refused(String),
    /// A command of the user's ended badly. `output` is the end of what it printed.
    #[error("exited with status {status}")]
    #[cfg_attr(not(test), expect(dead_code, reason = "comes with the gate's acts"))]
    Exited { status: i32, output: String },
}

/// Does one of them. What comes back is what a command printed.
pub trait Hands: Send + Sync {
    fn act(&self, pr: &PrId, what: &Outward) -> Result<Answer<String>, ActError>;
}

/// The app's own, until the engine's gate knows these acts.
pub struct Gate {
    pub is_live: bool,
}

impl Hands for Gate {
    fn act(&self, _: &PrId, _: &Outward) -> Result<Answer<String>, ActError> {
        if self.is_live {
            Err(ActError::NotYet)
        } else {
            Ok(Answer::DryRun)
        }
    }
}

impl AppState {
    fn review_hands(&self) -> Arc<dyn Hands> {
        let own = self.reviews().and_then(|reviews| reviews.hands.clone());
        own.unwrap_or_else(|| {
            Arc::new(Gate {
                is_live: self.is_live(),
            })
        })
    }

    /// Does `what` to a pull request. `done` runs once it worked, before the pull request is read again.
    pub(super) fn act_on_pull(
        &mut self,
        pr: &PrId,
        what: Outward,
        done: impl FnOnce(&mut Self, &mut Tx) + Send + 'static,
        tx: &mut Tx,
    ) {
        let hands = self.review_hands();
        let state = self.pull_mut(pr);
        let running = match &what {
            Outward::Run { id, .. } => Some(id.clone()),
            _ => None,
        };
        match &running {
            Some(id) if state.running.contains(id) => return,
            Some(id) => {
                state.running.insert(id.clone());
                state.outcomes.retain(|outcome| outcome.id != *id);
            }
            None if state.is_busy => return,
            None => {
                state.is_busy = true;
                state.note = None;
            }
        }
        let (to, pr) = (pr.clone(), pr.clone());
        let asked = what.clone();
        let work = move || match hands.act(&to, &asked) {
            Ok(Answer::Done(output)) => Ok(Sent::Done(output)),
            Ok(Answer::DryRun) => Ok(Sent::DryRun),
            Err(why) => Err(why),
        };
        let heard = move |app: &mut Self, sent: Result<Sent<String>, ActError>, tx: &mut Tx| {
            let state = app.pull_mut(&pr);
            match &running {
                Some(id) => {
                    state.running.remove(id);
                }
                None => state.is_busy = false,
            }
            let outcome = |id: &str, is_error, text: String, output: String| Outcome {
                id: id.to_owned(),
                note: Note { text, is_error },
                output,
            };
            match (sent, &running) {
                (Ok(Sent::Done(output)), running) => {
                    match running {
                        Some(id) => {
                            state.outcomes.push(outcome(id, false, what.done(), output));
                        }
                        None => state.note = Some(Note::ok(what.done())),
                    }
                    done(app, tx);
                    app.read_pull(&pr, tx);
                }
                (Ok(_), _) => app.say_withheld(what.would_have(&pr), tx),
                (Err(why), Some(id)) => {
                    let title = match &what {
                        Outward::Run { title, .. } => title.as_str(),
                        _ => "",
                    };
                    let (text, output) = match why {
                        ActError::Exited { ref output, .. } => {
                            (format!("{title} {why}"), output.clone())
                        }
                        why => (format!("{title} failed"), why.to_string()),
                    };
                    state.outcomes.push(outcome(id, true, text, output));
                }
                (Err(why), None) => state.note = Some(Note::error(why.to_string())),
            }
        };
        self.in_background(work, heard, tx);
    }
}
