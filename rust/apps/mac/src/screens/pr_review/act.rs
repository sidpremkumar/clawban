//! What the user does to a pull request on GitHub, and the review bar's own commands.
//!
//! All of it goes through [`AppState::act_on_pull`]. Without `--live` nothing is done and the user is told what would
//! have been.

use std::sync::Arc;

use clawban_domain::pr::ids::PrId;
use clawban_engine::engine::Engine;
use clawban_engine::outbound::{Answer, GitHubAct, GitHubDone, Outbound};
use clawban_engine::services::PANICKED;
use clawban_integrations::github::action;
use clawban_integrations::github::review::Verdict;
use rune::Tx;

use super::state::{Note, Outcome};
use crate::screens::bridge::act::Sent;
use crate::shell::after_panic::AfterPanic;
use crate::shell::state::AppState;

/// One thing to do, and the user's own button behind it, if it was one.
pub struct Asked {
    act: GitHubAct,
    button: Option<OwnButton>,
}

/// A button of the user's in the review bar. Its command holds no value of the pull request: those are in its variables.
pub struct OwnButton {
    pub id: String,
    pub title: String,
}

impl From<GitHubAct> for Asked {
    fn from(act: GitHubAct) -> Self {
        Self { act, button: None }
    }
}

impl Asked {
    pub fn of_button(button: OwnButton, act: GitHubAct) -> Self {
        Self {
            act,
            button: Some(button),
        }
    }

    fn title(&self) -> &str {
        self.button.as_ref().map_or("", |button| &button.title)
    }

    /// "Clawban would …"
    fn would_have(&self, on: &PrId) -> String {
        match &self.act {
            GitHubAct::Comment { .. } | GitHubAct::LineComment { .. } => format!("comment on {on}"),
            GitHubAct::PostImage { .. } => format!("put a picture on {on}"),
            GitHubAct::SubmitReview { verdict, .. } => match verdict {
                Verdict::Approve => format!("approve {on}"),
                Verdict::RequestChanges => format!("request changes on {on}"),
                Verdict::Comment => format!("post a review on {on}"),
            },
            GitHubAct::Reply { .. } => format!("reply to a review thread on {on}"),
            GitHubAct::SetResolved { resolved: true, .. } => {
                format!("resolve a review thread on {on}")
            }
            GitHubAct::SetResolved { .. } => format!("reopen a review thread on {on}"),
            GitHubAct::Merge { .. } => format!("merge {on}"),
            GitHubAct::RequestReviewers { logins, .. } => {
                format!("ask {} to review {on}", logins.join(", "))
            }
            GitHubAct::RemoveReviewers { logins, .. } => {
                format!("take back the request to {} on {on}", logins.join(", "))
            }
            GitHubAct::RerunFailed(_) => format!("rerun the failed jobs of {on}"),
            GitHubAct::RunAction { .. } => format!("run “{}” for {on}", self.title()),
        }
    }

    /// What it says once it worked.
    fn done(&self) -> String {
        let words = match &self.act {
            GitHubAct::Comment { .. } | GitHubAct::LineComment { .. } => "Comment posted.",
            GitHubAct::PostImage { .. } => "Picture posted.",
            GitHubAct::SubmitReview { verdict, .. } => match verdict {
                Verdict::Approve => "Approved.",
                Verdict::RequestChanges => "Requested changes.",
                Verdict::Comment => "Review posted.",
            },
            GitHubAct::Reply { .. } => "Reply posted.",
            GitHubAct::SetResolved { resolved: true, .. } => "Thread resolved.",
            GitHubAct::SetResolved { .. } => "Thread reopened.",
            GitHubAct::Merge { .. } => "Merged.",
            GitHubAct::RequestReviewers { logins, .. } => match logins.as_slice() {
                [only] => return format!("Review requested from {only}."),
                _ => "Review requested.",
            },
            GitHubAct::RemoveReviewers { logins, .. } => {
                return format!("Removed the request to {}.", logins.join(", "));
            }
            GitHubAct::RerunFailed(_) => "Rerunning the failed jobs.",
            GitHubAct::RunAction { .. } => return format!("{}: done", self.title()),
        };
        words.to_owned()
    }
}

/// Why it wasn't done.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum ActError {
    #[error("Clawban's services aren't running, so nothing can be sent. Restart Clawban.")]
    Closed,
    /// GitHub or the gate said no.
    #[error("{0}")]
    Refused(String),
    /// A command of the user's ended badly. `output` is the end of what it printed.
    #[error("{why}")]
    Ended { why: String, output: String },
}

impl AfterPanic for ActError {
    fn after_panic() -> Self {
        Self::Refused(PANICKED.to_owned())
    }
}

/// Does one of them. What comes back is what a command printed.
pub trait Hands: Send + Sync {
    fn act(&self, act: &GitHubAct) -> Result<Answer<String>, ActError>;
}

/// The engine's gate, which writes each act down first and does it only in a live app.
impl Hands for Outbound {
    fn act(&self, act: &GitHubAct) -> Result<Answer<String>, ActError> {
        match self.change_github(act) {
            Ok(Answer::DryRun) => Ok(Answer::DryRun),
            Ok(Answer::Done(GitHubDone::Sent | GitHubDone::Posted(_))) => {
                Ok(Answer::Done(String::new()))
            }
            Ok(Answer::Done(GitHubDone::Ran(ended))) => heard(ended),
            Err(why) => Err(ActError::Refused(why.to_string())),
        }
    }
}

fn heard(ended: action::Outcome) -> Result<Answer<String>, ActError> {
    let output = ended.output;
    match ended.failure {
        None => Ok(Answer::Done(output)),
        Some(why) => Err(ActError::Ended { why, output }),
    }
}

/// While the services aren't there. Nothing would be sent without `--live` either way.
struct Closed {
    is_live: bool,
}

impl Hands for Closed {
    fn act(&self, _: &GitHubAct) -> Result<Answer<String>, ActError> {
        if self.is_live {
            Err(ActError::Closed)
        } else {
            Ok(Answer::DryRun)
        }
    }
}

impl AppState {
    fn review_hands(&self) -> Arc<dyn Hands> {
        let own = self.reviews().and_then(|reviews| reviews.hands.clone());
        if let Some(own) = own {
            return own;
        }
        match self.engine().and_then(Engine::services) {
            Some(desk) => Arc::new(desk.tools.out.clone()),
            None => Arc::new(Closed {
                is_live: self.is_live(),
            }),
        }
    }

    /// Does `what` to a pull request. `done` runs once it worked, before the pull request is read again.
    pub(super) fn act_on_pull(
        &mut self,
        pr: &PrId,
        what: impl Into<Asked>,
        done: impl FnOnce(&mut Self, &mut Tx) + Send + 'static,
        tx: &mut Tx,
    ) {
        let what: Asked = what.into();
        let hands = self.review_hands();
        let state = self.pull_mut(pr);
        let running = what.button.as_ref().map(|button| button.id.clone());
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
        let pr = pr.clone();
        let act = what.act.clone();
        let work = move || match hands.act(&act) {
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
                    let title = what.title();
                    let (text, output) = match why {
                        ActError::Ended { ref output, .. } => {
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
