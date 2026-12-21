//! The circuit breaker that stops automated steering of a card whose agent or checks keep failing.
//!
//! Only distinct failed attempts count: the same failing commit or run seen again, or a message without a failure,
//! counts nothing. The third pauses the card. Passing checks, a message from the user or a reset clear it.

use serde::{Deserialize, Serialize};

use super::Card;
use crate::board::link::DeepLink;
use crate::chat::text::{cap, flatten};
use crate::ids::InboxItemId;
use crate::inbox::{InboxItem, InboxKind, SUMMARY_LIMIT};
use crate::time::Timestamp;

/// Distinct failures before the card is paused.
pub const BOUNCE_THRESHOLD: u32 = 3;
const MAX_SEEN_ATTEMPTS: usize = 24;
/// How the summary of the inbox item about a paused card begins.
pub const INBOX_SUMMARY_PREFIX: &str = "Loop paused: ";

/// What keeps failing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LoopKind {
    CiLoop,
    SteerLoop,
    AuthExpired,
    MissingExe,
    BadArgs,
}

impl LoopKind {
    /// Retrying can't fix it: something on the machine has to change.
    pub const fn is_environmental(self) -> bool {
        matches!(self, Self::AuthExpired | Self::MissingExe | Self::BadArgs)
    }

    /// Its name in files and messages.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::CiLoop => "ci_loop",
            Self::SteerLoop => "steer_loop",
            Self::AuthExpired => "auth_expired",
            Self::MissingExe => "missing_exe",
            Self::BadArgs => "bad_args",
        }
    }

    /// The environmental blocker `text` describes, else `fallback`.
    pub fn classify(text: Option<&str>, fallback: Self) -> Self {
        const AUTH: [&str; 7] = [
            "gh auth",
            "token expired",
            "expired token",
            "authentication failed",
            "not logged into any github hosts",
            "bad credentials",
            "unauthorized",
        ];
        const EXE: [&str; 4] = [
            "command not found",
            "no such file",
            "executable not found",
            "not recognized as an internal or external command",
        ];
        const ARGS: [&str; 6] = [
            "unknown flag",
            "invalid option",
            "unknown option",
            "unrecognized option",
            "unrecognized arguments",
            "unexpected argument",
        ];
        let lower = text.unwrap_or_default().to_lowercase();
        let says = |phrases: &[&str]| phrases.iter().any(|p| lower.contains(p));
        if says(&AUTH) || words(&lower).any(|w| w == "401") {
            Self::AuthExpired
        } else if says(&EXE) {
            Self::MissingExe
        } else if says(&ARGS) {
            Self::BadArgs
        } else {
            fallback
        }
    }
}

fn is_word(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn words(text: &str) -> impl Iterator<Item = &str> {
    text.split(|c| !is_word(c)).filter(|w| !w.is_empty())
}

/// A card's circuit breaker.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LoopState {
    pub kind: LoopKind,
    /// Distinct failed attempts so far.
    pub bounce_count: u32,
    /// The newest attempts already counted.
    pub seen_attempt_keys: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_failure_signature: Option<String>,
    /// Set once the breaker has tripped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub paused_at: Option<Timestamp>,
    /// The one inbox item filed about it.
    #[serde(
        rename = "inboxItemID",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub inbox_item_id: Option<InboxItemId>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub summary: Option<String>,
}

/// One failure to count.
#[derive(Clone, Copy, Debug)]
pub struct Failure<'a> {
    /// The run, or the commit whose checks failed.
    pub attempt: &'a str,
    pub text: Option<&'a str>,
    /// What to call it when the text names no environmental blocker.
    pub fallback: LoopKind,
    /// What to tell the user; the text when `None`.
    pub summary: Option<&'a str>,
}

/// What a failure did to the breaker.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Recorded {
    pub state: LoopState,
    /// It was a new attempt, and was counted.
    pub incremented: bool,
    /// It tripped the breaker.
    pub just_paused: bool,
}

impl LoopState {
    /// Automated steering is paused.
    pub const fn is_paused(&self) -> bool {
        self.paused_at.is_some()
    }

    /// "Loop paused · 3x CI", "Auth expired".
    pub fn badge_label(&self) -> String {
        let n = self.bounce_count;
        match (self.kind, self.is_paused()) {
            (LoopKind::CiLoop, true) => format!("Loop paused · {n}x CI"),
            (LoopKind::CiLoop, false) => format!("{n}x CI"),
            (LoopKind::SteerLoop, true) => format!("Loop paused · {n}x steer"),
            (LoopKind::SteerLoop, false) => format!("{n}x retry"),
            (LoopKind::AuthExpired, _) => "Auth expired".to_owned(),
            (LoopKind::MissingExe, _) => "Missing CLI".to_owned(),
            (LoopKind::BadArgs, _) => "Bad CLI args".to_owned(),
        }
    }

    /// The card shows the badge: it's paused, or retrying can't fix it.
    pub const fn shows_badge(&self) -> bool {
        self.is_paused() || self.kind.is_environmental()
    }

    /// The badge explained.
    pub fn help_text(&self) -> String {
        let mut parts = vec![self.badge_label()];
        parts.extend(self.summary.clone().filter(|s| !s.is_empty()));
        if self.is_paused() {
            parts.push(
                "Automated steering and nudges are paused until you reset the loop, checks pass, or you reply.".to_owned(),
            );
        }
        parts.join(" — ")
    }

    /// The breaker after `failure`. An attempt already counted changes nothing.
    pub fn after(current: Option<&Self>, failure: Failure<'_>, now: Timestamp) -> Recorded {
        let kind = LoopKind::classify(failure.text, failure.fallback);
        let signature = signature(failure.text, kind.as_str());
        let key = format!("{}|{signature}", failure.attempt.trim().to_lowercase());
        let mut state = current.cloned().unwrap_or(Self {
            kind,
            bounce_count: 0,
            seen_attempt_keys: Vec::new(),
            last_failure_signature: None,
            paused_at: None,
            inbox_item_id: None,
            summary: None,
        });
        if state.seen_attempt_keys.contains(&key) {
            return Recorded {
                state,
                incremented: false,
                just_paused: false,
            };
        }
        state.seen_attempt_keys.push(key);
        let extra = state
            .seen_attempt_keys
            .len()
            .saturating_sub(MAX_SEEN_ATTEMPTS);
        state.seen_attempt_keys.drain(..extra);
        state.bounce_count += 1;
        state.last_failure_signature = Some(signature);
        // Once the root cause is known to be environmental, only another environmental one replaces it.
        if kind.is_environmental() || !state.kind.is_environmental() {
            state.kind = kind;
        }
        let summary = flatten(failure.summary.or(failure.text).unwrap_or_default());
        if !summary.is_empty() {
            state.summary = Some(cap(&summary, 180));
        }
        let just_paused = !state.is_paused() && state.bounce_count >= BOUNCE_THRESHOLD;
        if just_paused {
            state.paused_at = Some(now);
        }
        Recorded {
            state,
            incremented: true,
            just_paused,
        }
    }

    /// What a coordinator is told when it messages the agent of a paused card.
    pub fn refusal(&self, card: &Card) -> String {
        let detail = self
            .summary
            .as_ref()
            .map_or_else(String::new, |s| format!(" ({s})"));
        format!(
            "Automated steering is paused for \"{}\" ({}){detail}. Resolve the underlying blocker first, or pass \
             `reset_loop: true` to clear the circuit breaker and resume (or click Reset Loop & Resume in Card Detail). {}",
            card.title,
            self.badge_label(),
            DeepLink::Card(card.id).markdown()
        )
    }

    /// The open inbox item already about this card's loop, so a second one isn't filed.
    pub fn open_inbox_item<'a>(
        &self,
        card: &Card,
        inbox: &'a [InboxItem],
    ) -> Option<&'a InboxItem> {
        let recorded = inbox
            .iter()
            .find(|i| i.is_open() && Some(&i.id) == self.inbox_item_id.as_ref());
        recorded.or_else(|| {
            inbox.iter().find(|i| {
                i.is_open()
                    && i.kind == InboxKind::Action
                    && i.linked_card_id() == Some(card.id)
                    && i.summary.starts_with(INBOX_SUMMARY_PREFIX)
            })
        })
    }

    /// The inbox item that tells the user the card is paused. Marked reviewed, so it doesn't wait for the captain.
    pub fn inbox_item(&self, id: InboxItemId, card: &Card, now: Timestamp) -> InboxItem {
        let name = card.linear_issue().map_or(&card.title, |l| &l.identifier);
        let summary = cap(
            &flatten(&format!(
                "{INBOX_SUMMARY_PREFIX}{name} — {}",
                self.badge_label()
            )),
            SUMMARY_LIMIT,
        );
        let mut lines = vec![format!(
            "Automated steering and nudges are paused for {} after **{}** distinct failed attempts (`{}`).",
            DeepLink::Card(card.id).markdown(),
            self.bounce_count,
            self.kind.as_str()
        )];
        lines.extend(
            self.summary
                .as_ref()
                .filter(|s| !s.is_empty())
                .map(|s| format!("Latest failure: {s}")),
        );
        lines.push(
            "Open the card to fix the blocker and click **Reset Loop & Resume** (or send with `reset_loop: true`)."
                .to_owned(),
        );
        let mut item = InboxItem::new(id, InboxKind::Action, summary, lines.join("\n\n"), now);
        item.card_id = Some(card.id);
        item.reviewed_at = Some(now);
        item
    }
}

/// `text` with everything that changes from one occurrence of an error to the next (times, ids, commits, durations,
/// spacing) replaced, so the same error always reads the same.
fn signature(text: Option<&str>, fallback: &str) -> String {
    let lower = text.unwrap_or_default().trim().to_lowercase();
    let mut out = String::with_capacity(lower.len());
    let mut rest = lower.as_str();
    let mut after_word = false;
    while let Some(next) = rest.chars().next() {
        if let Some((len, mark)) = volatile(rest, after_word) {
            out.push_str(mark);
            rest = &rest[len..];
            after_word = true;
            continue;
        }
        out.push(next);
        after_word = is_word(next);
        rest = &rest[next.len_utf8()..];
    }
    let out: String = flatten(&out).chars().take(160).collect();
    let out = out.trim();
    if out.is_empty() {
        fallback.to_owned()
    } else {
        out.to_owned()
    }
}

/// The volatile token `text` starts with: its length and what replaces it.
fn volatile(text: &str, after_word: bool) -> Option<(usize, &'static str)> {
    if let Some(len) = timestamp_len(text) {
        return Some((len, "<ts>"));
    }
    if after_word {
        return None;
    }
    let ends_word = |len: usize| !text[len..].starts_with(is_word);
    let uuid = text
        .get(..36)
        .filter(|t| t.parse::<crate::ids::CardId>().is_ok());
    if uuid.is_some() && ends_word(36) {
        return Some((36, "<uuid>"));
    }
    let word = text.find(|c| !is_word(c)).unwrap_or(text.len());
    if (7..=40).contains(&word) && text[..word].bytes().all(|b| b.is_ascii_hexdigit()) {
        return Some((word, "<sha>"));
    }
    duration_len(text)
        .filter(|len| ends_word(*len))
        .map(|len| (len, "<dur>"))
}

/// Matches `pattern`, where `0` is any digit, `t` is `t` or a space, and anything else is itself.
fn matches_shape(text: &str, pattern: &str) -> bool {
    text.len() >= pattern.len()
        && text.bytes().zip(pattern.bytes()).all(|(b, p)| match p {
            b'0' => b.is_ascii_digit(),
            b't' => b == b't' || b == b' ',
            _ => b == p,
        })
}

fn timestamp_len(text: &str) -> Option<usize> {
    const SHAPE: &str = "0000-00-00t00:00:00";
    if !matches_shape(text, SHAPE) {
        return None;
    }
    let mut len = SHAPE.len();
    if let Some(fraction) = text[len..].strip_prefix('.') {
        let digits = digits_len(fraction);
        len += if digits > 0 { digits + 1 } else { 0 };
    }
    let zone = &text[len..];
    let offset = zone.strip_prefix(['+', '-']).unwrap_or_default();
    len += if zone.starts_with('z') {
        1
    } else if matches_shape(offset, "00:00") {
        6
    } else if matches_shape(offset, "0000") {
        5
    } else {
        0
    };
    Some(len)
}

fn digits_len(text: &str) -> usize {
    text.bytes().take_while(u8::is_ascii_digit).count()
}

/// "4m12s", "12.4s", "350ms", "3h".
fn duration_len(text: &str) -> Option<usize> {
    let whole = digits_len(text);
    if whole == 0 {
        return None;
    }
    let mut len = whole;
    if let Some(fraction) = text[len..].strip_prefix('.') {
        let digits = digits_len(fraction);
        len += if digits > 0 { digits + 1 } else { return None };
    }
    let unit = &text[len..];
    if unit.starts_with("ms") {
        return Some(len + 2);
    }
    if let Some(after) = unit.strip_prefix('m') {
        let seconds = digits_len(after);
        let has_seconds = seconds > 0 && after[seconds..].starts_with('s');
        return Some(len + 1 + if has_seconds { seconds + 1 } else { 0 });
    }
    unit.starts_with(['s', 'h']).then_some(len + 1)
}
