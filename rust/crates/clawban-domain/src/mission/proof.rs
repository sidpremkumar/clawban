//! Proof that a stage works: what an agent wrote in its pull request, or what the coordinator recorded, tied to the
//! commit it was seen on.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use super::acceptance::{AcceptanceStatus, is_id_char};
use super::build::pull_request;
use super::model::Mission;
use super::phase::MissionPhase;
use super::plan::{MissionStage, stage_tag};
use super::site::Site;
use super::strings::refusals::ProofError;
use super::text;
use crate::card::Card;
use crate::ids::CardId;
use crate::pr::PrState;
use crate::time::Timestamp;

/// Most characters kept of a pull request's Proof section.
pub const SECTION_LIMIT: usize = 1500;
const RECORDED_LIMIT: usize = 4000;
const EVIDENCE_LIMIT: usize = 1000;
const SHA_LIMIT: usize = 64;

named_enum! {
    /// Where a stage's proof came from.
    pub enum ProofSource {
        /// The pull request's description. It follows later edits.
        PullRequest = "pr",
        /// The coordinator recorded it. It is never replaced.
        Coordinator = "mate",
    }
}

/// What was shown working in the running app for one stage.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct StageProof {
    #[serde(rename = "proof")]
    pub text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proved_at: Option<Timestamp>,
    /// Proof from before the source was saved is the coordinator's.
    #[serde(rename = "proofSource", default = "coordinator")]
    pub source: ProofSource,
    /// The commit it was seen on, when known.
    #[serde(
        rename = "proofHeadSHA",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub head_sha: Option<String>,
    #[serde(
        rename = "proofPRURL",
        default,
        skip_serializing_if = "Option::is_none"
    )]
    pub pr_url: Option<String>,
}

const fn coordinator() -> ProofSource {
    ProofSource::Coordinator
}

/// A commit id with something in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Sha(String);

impl Sha {
    fn new(raw: &str) -> Option<Self> {
        let sha = text::trimmed(raw, SHA_LIMIT);
        (!sha.is_empty()).then_some(Self(sha))
    }

    pub(super) fn as_str(&self) -> &str {
        &self.0
    }
}

/// The first seven characters of a commit id.
pub fn short_sha(sha: &str) -> String {
    text::trimmed(sha, 7)
}

/// Whether two commit ids name the same commit; either may be cut short, to seven characters at least.
pub fn shas_match(a: &str, b: &str) -> bool {
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let (short, long) = if a.len() <= b.len() { (a, b) } else { (b, a) };
    short == long || (short.len() >= 7 && long.starts_with(&short))
}

/// "abc1234 → def5678" when `head` has moved past `recorded`. An unknown commit is never stale.
pub(super) fn stale_diff(recorded: Option<&str>, head: Option<&str>) -> Option<String> {
    let known = |sha: Option<&str>| {
        sha.map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let (recorded, head) = (known(recorded)?, known(head)?);
    (!shas_match(&recorded, &head))
        .then(|| format!("{} → {}", short_sha(&recorded), short_sha(&head)))
}

impl MissionStage {
    /// Its proof, unless saved data holds an empty one.
    pub fn shown_proof(&self) -> Option<&StageProof> {
        self.proof.as_ref().filter(|p| !p.text.is_empty())
    }

    /// Its proof follows the pull request's description.
    pub fn proof_from_pr(&self) -> bool {
        self.shown_proof()
            .is_some_and(|p| p.source == ProofSource::PullRequest)
    }

    /// The commit its proof was seen on.
    pub fn proof_sha(&self) -> Option<&str> {
        self.proof.as_ref()?.head_sha.as_deref()
    }

    /// "abc1234 → def5678" when commits were pushed after the proof was recorded. `open_head` is the head of its pull
    /// request while that is open: once merged or closed, proof is never stale.
    pub fn stale_diff(&self, open_head: Option<&str>) -> Option<String> {
        stale_diff(self.shown_proof()?.head_sha.as_deref(), open_head)
    }
}

/// The head of the pull request a stage's proof is about, while that is open.
pub fn open_head<'a>(
    stage: &MissionStage,
    card: Option<&'a Card>,
    site: &Site<'a>,
) -> Option<&'a str> {
    let proved_on = stage.proof.as_ref().and_then(|p| p.pr_url.as_deref());
    let pulls = card
        .and_then(|c| c.agent.as_ref())
        .map_or(&[][..], |a| &a.pull_requests);
    let pull = proved_on
        .and_then(|url| pulls.iter().find(|p| p.url == url))
        .or_else(|| pull_request(card));
    let url = match pull {
        Some(pull) => &pull.url,
        None => proved_on?,
    };
    let details = site.pull(url)?;
    (details.state == PrState::Open)
        .then_some(details.head_sha.as_deref())
        .flatten()
}

/// The passing criteria whose pull request has moved on since, by uppercased id: "abc1234 → def5678".
pub fn stale_acceptance(mission: &Mission, site: &Site<'_>) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    for (i, stage) in mission.stages.iter().enumerate() {
        let head = open_head(stage, stage.card_id.and_then(|id| site.card(id)), site);
        let tag = stage_tag(i);
        for item in &mission.acceptance {
            if text::same(&item.stage_tag, &tag)
                && let Some(diff) = item.stale_diff(stage.proof_sha(), head)
            {
                out.insert(item.id.to_uppercase(), diff);
            }
        }
    }
    out
}

/// The proofs to take from the stages' pull requests, by stage index. A stage without proof gets its pull request's
/// Proof section; one whose proof came from there gets it again only when the words changed, so a new commit is never
/// put on old proof. What the coordinator recorded stays.
pub fn captured(mission: &Mission, site: &Site<'_>) -> Vec<(usize, StageProof)> {
    if mission.phase != MissionPhase::Build {
        return Vec::new();
    }
    let mut out = Vec::new();
    for (i, stage) in mission.stages.iter().enumerate() {
        if stage.shown_proof().is_some() && !stage.proof_from_pr() {
            continue;
        }
        let Some(card) = stage.card_id.and_then(|id| site.card(id)) else {
            continue;
        };
        // The pull request the Build card shows, then the others, newest first.
        let shown = pull_request(Some(card));
        let others = card.agent.iter().flat_map(|a| a.pull_requests.iter().rev());
        let hit = shown.into_iter().chain(others).find_map(|pr| {
            let details = site.pull(&pr.url)?;
            let text = details.proof_text.as_deref().filter(|t| !t.is_empty())?;
            Some((pr, details, text))
        });
        let Some((pr, details, text)) = hit else {
            continue;
        };
        if stage.proof.as_ref().is_some_and(|p| p.text == text) {
            continue;
        }
        let proof = StageProof {
            text: text.to_owned(),
            proved_at: Some(site.now),
            source: ProofSource::PullRequest,
            head_sha: details.head_sha.clone(),
            pr_url: Some(pr.url.clone()),
        };
        out.push((i, proof));
    }
    out
}

/// What the coordinator saw working in one stage.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProofDraft {
    /// "S2". Wins over `card`.
    pub stage: Option<String>,
    pub card: Option<CardId>,
    pub proof: String,
    /// The commit it was seen on; the pull request's head when not given.
    pub head_sha: Option<String>,
    /// The criteria it shows met. `None` takes them from the proof's own `- [x] AC-1: …` lines.
    pub passing: Option<Vec<PassingDraft>>,
}

/// A criterion a proof shows met.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PassingDraft {
    pub id: String,
    /// `None` takes it from the proof's line for this criterion.
    pub evidence: Option<String>,
    pub head_sha: Option<String>,
}

/// A proof that was recorded: its stage, and the criteria it turned passing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RecordedProof {
    pub stage: usize,
    pub passed: Vec<String>,
}

impl Mission {
    /// Takes the proofs that are due from the stages' pull requests. Returns how many stages changed.
    pub(super) fn capture_proofs(&mut self, site: &Site<'_>) -> usize {
        let found = captured(self, site);
        for (i, proof) in &found {
            if let Some(sha) = proof.head_sha.as_deref().and_then(Sha::new) {
                for entry in evidence(&proof.text) {
                    self.pass(*i, &entry.id, &entry.evidence, &sha, site.now);
                }
            }
            self.stages[*i].proof = Some(proof.clone());
        }
        if !found.is_empty() {
            self.updated_at = site.now;
        }
        found.len()
    }

    /// Records the coordinator's own proof for a stage, and the criteria it shows met.
    pub(super) fn record_proof(
        &mut self,
        draft: &ProofDraft,
        site: &Site<'_>,
    ) -> Result<RecordedProof, ProofError> {
        if self.phase != MissionPhase::Build {
            return Err(ProofError::NotBuilding {
                title: self.title.clone(),
                phase: self.phase,
            });
        }
        let proof = draft.proof.trim();
        if proof.is_empty() {
            return Err(ProofError::NoProof);
        }
        let stage = self.proved_stage(draft, site)?;
        let pull = pull_request(self.stages[stage].card_id.and_then(|id| site.card(id)));
        let sha = draft.head_sha.as_deref().and_then(Sha::new).or_else(|| {
            site.pull(&pull?.url)?
                .head_sha
                .as_deref()
                .and_then(Sha::new)
        });
        let passed = self.shown_met(stage, draft, sha.as_ref())?;
        self.stages[stage].proof = Some(StageProof {
            text: text::first(proof, RECORDED_LIMIT),
            proved_at: Some(site.now),
            source: ProofSource::Coordinator,
            head_sha: sha.as_ref().map(|s| s.as_str().to_owned()),
            pr_url: pull.map(|p| p.url.clone()),
        });
        for (id, evidence, sha) in &passed {
            self.pass(stage, id, evidence, sha, site.now);
        }
        self.updated_at = site.now;
        Ok(RecordedProof {
            stage,
            passed: passed.into_iter().map(|(id, _, _)| id).collect(),
        })
    }

    fn proved_stage(&self, draft: &ProofDraft, site: &Site<'_>) -> Result<usize, ProofError> {
        if let Some(name) = text::filled(draft.stage.as_deref()) {
            return (0..self.stages.len())
                .find(|i| text::same(&stage_tag(*i), &name))
                .ok_or_else(|| ProofError::NoSuchStage {
                    title: self.title.clone(),
                    stage: name,
                    count: self.stages.len(),
                });
        }
        let card = draft.card.ok_or(ProofError::WhichStage)?;
        self.stages
            .iter()
            .position(|s| s.card_id == Some(card))
            .ok_or_else(|| ProofError::NotAStage {
                card: site
                    .card(card)
                    .map_or_else(String::new, |c| c.title.clone()),
                title: self.title.clone(),
            })
    }

    /// The criteria of `stage` the draft shows met, with their evidence and commit.
    fn shown_met(
        &self,
        stage: usize,
        draft: &ProofDraft,
        sha: Option<&Sha>,
    ) -> Result<Vec<(String, String, Sha)>, ProofError> {
        let tag = stage_tag(stage);
        let written = evidence(&draft.proof);
        let mut out: Vec<(String, String, Sha)> = Vec::new();
        let Some(passing) = &draft.passing else {
            if let Some(sha) = sha {
                out.extend(written.into_iter().filter_map(|entry| {
                    let item = self.open_item(stage, &entry.id)?;
                    Some((item.id.clone(), entry.evidence, sha.clone()))
                }));
            }
            return Ok(out);
        };
        for entry in passing {
            let id = entry.id.trim();
            let item = self
                .acceptance
                .iter()
                .find(|a| a.is(id))
                .ok_or_else(|| ProofError::UnknownCriterion(id.to_owned()))?;
            if !text::same(&item.stage_tag, &tag) {
                return Err(ProofError::OtherStage {
                    id: item.id.clone(),
                    owner: item.stage_tag.clone(),
                    stage: tag,
                });
            }
            if item.status == AcceptanceStatus::Superseded {
                return Err(ProofError::Superseded {
                    id: item.id.clone(),
                    by: item.superseded_by.clone(),
                });
            }
            let evidence = match &entry.evidence {
                Some(own) => own.trim().to_owned(),
                None => written
                    .iter()
                    .find(|w| text::same(&w.id, id))
                    .map_or_else(String::new, |w| w.evidence.clone()),
            };
            if evidence.is_empty() {
                return Err(ProofError::NoEvidence(item.id.clone()));
            }
            let own = entry.head_sha.as_deref().and_then(Sha::new);
            let Some(sha) = own.or_else(|| sha.cloned()) else {
                return Err(ProofError::NoCommit(item.id.clone()));
            };
            if !out.iter().any(|(id, _, _)| item.is(id)) {
                out.push((item.id.clone(), evidence, sha));
            }
        }
        Ok(out)
    }

    /// The criterion `id` of `stage`, unless another took its place.
    fn open_item(&self, stage: usize, id: &str) -> Option<&super::acceptance::AcceptanceItem> {
        let tag = stage_tag(stage);
        self.acceptance.iter().find(|a| {
            a.is(id) && text::same(&a.stage_tag, &tag) && a.status != AcceptanceStatus::Superseded
        })
    }

    fn pass(&mut self, stage: usize, id: &str, evidence: &str, sha: &Sha, now: Timestamp) {
        let tag = stage_tag(stage);
        let item = self.acceptance.iter_mut().find(|a| {
            a.is(id) && text::same(&a.stage_tag, &tag) && a.status != AcceptanceStatus::Superseded
        });
        if let Some(item) = item {
            item.pass(&text::first(evidence, EVIDENCE_LIMIT), sha, now);
        }
    }
}

// MARK: Reading a pull request's description

const HEADINGS: [&str; 5] = [
    "proof",
    "proof of work",
    "verification",
    "verified",
    "screenshots",
];

/// The Proof section of a pull request's description: the text under the first heading that names proof, up to the
/// next heading of the same or a higher level. Links are kept as written. It is the agent's own claim.
pub fn section(body: Option<&str>) -> Option<String> {
    let body = without_comments(&text::unix_lines(body?));
    let mut fence: Option<&str> = None;
    let mut level: Option<usize> = None;
    let mut lines: Vec<&str> = Vec::new();
    for line in body.split('\n') {
        let trimmed = line.trim();
        if let Some(marker) = fence_marker(trimmed) {
            match fence {
                None => fence = Some(marker),
                Some(open) if trimmed.starts_with(open) => fence = None,
                Some(_) => {}
            }
        } else if fence.is_none()
            && let Some((depth, title)) = heading(line)
        {
            let names_proof = HEADINGS.contains(&title.as_str());
            match level {
                Some(open) if depth <= open => {
                    if let Some(out) = finished(&lines) {
                        return Some(out);
                    }
                    lines.clear();
                    level = names_proof.then_some(depth);
                    continue;
                }
                None if names_proof => {
                    level = Some(depth);
                    continue;
                }
                _ => {}
            }
        }
        if level.is_some() {
            lines.push(line);
        }
    }
    finished(&lines)
}

fn finished(lines: &[&str]) -> Option<String> {
    let all = lines.join("\n");
    let all = all.trim();
    if all.chars().count() > SECTION_LIMIT {
        return Some(format!("{}…", text::first(all, SECTION_LIMIT).trim()));
    }
    (!all.is_empty()).then(|| all.to_owned())
}

/// A Markdown heading's level, and its title in lowercase without decoration.
fn heading(line: &str) -> Option<(usize, String)> {
    let rest = line.trim_start_matches(' ');
    let after = rest.trim_start_matches('#');
    let level = rest.len() - after.len();
    if line.len() - rest.len() > 3 || !(1..=6).contains(&level) {
        return None;
    }
    if !after.is_empty() && !after.starts_with([' ', '\t']) {
        return None;
    }
    let title = after.trim().trim_end_matches('#');
    let title = title.trim_matches(|c: char| c.is_whitespace() || "*_:`".contains(c));
    Some((level, title.to_lowercase()))
}

/// The backticks or tildes that open or close a code block.
fn fence_marker(line: &str) -> Option<&str> {
    ['`', '~'].into_iter().find_map(|c| {
        let length = line.len() - line.trim_start_matches(c).len();
        (length >= 3).then(|| &line[..length])
    })
}

/// Drops `<!-- … -->`, which pull request templates are full of: a hint isn't proof.
pub fn without_comments(body: &str) -> String {
    let mut out = String::with_capacity(body.len());
    let mut rest = body;
    while let Some((before, tail)) = rest.split_once("<!--") {
        let Some((_, after)) = tail.split_once("-->") else {
            break;
        };
        out.push_str(before);
        rest = after;
    }
    out.push_str(rest);
    out
}

/// What a proof says about one criterion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Evidence {
    pub id: String,
    pub evidence: String,
}

/// The criteria a proof explicitly marks as met: `- [x] AC-1: …`, `AC-1 (PASS): …`, `AC-1 [PASS] - …` or
/// `AC-1: PASS — …`, each once. Prose that only mentions a criterion doesn't count, nor does an unchecked box.
pub fn evidence(proof: &str) -> Vec<Evidence> {
    let proof = text::unix_lines(proof);
    let mut out: Vec<Evidence> = Vec::new();
    let mut in_code = false;
    for line in proof.split('\n') {
        if fence_marker(line.trim()).is_some() {
            in_code = !in_code;
            continue;
        }
        if in_code {
            continue;
        }
        if let Some((id, words)) = ticked(line).or_else(|| passed(line))
            && !out.iter().any(|e| text::same(&e.id, id))
        {
            out.push(Evidence {
                id: id.to_owned(),
                evidence: words.trim().to_owned(),
            });
        }
    }
    out
}

/// What follows a list bullet.
fn after_bullet(line: &str) -> Option<&str> {
    let rest = line.trim_start().strip_prefix(['-', '*', '+'])?;
    rest.starts_with(char::is_whitespace)
        .then(|| rest.trim_start())
}

/// `- [x] AC-1: evidence`.
fn ticked(line: &str) -> Option<(&str, &str)> {
    let rest = after_bullet(line)?;
    let rest = rest
        .strip_prefix("[x]")
        .or_else(|| rest.strip_prefix("[X]"))?;
    let item = rest
        .starts_with(char::is_whitespace)
        .then(|| rest.trim_start())
        .filter(|r| r.starts_with("AC-"))?;
    let longest = id_length(item)?;
    // A dash can belong to the id or part it from the evidence: the longest id with evidence after it wins.
    (4..=longest)
        .rev()
        .find_map(|end| Some((&item[..end], after_separator(&item[end..])?)))
}

/// `AC-1 (PASS): evidence`, `AC-1 [PASS] - evidence` or `AC-1: PASS — evidence`, in any case.
fn passed(line: &str) -> Option<(&str, &str)> {
    let item = after_bullet(line).unwrap_or_else(|| line.trim_start());
    let end = id_length(item)?;
    let rest = item[end..].trim_start();
    let mark = rest.chars().next().filter(|c| "([:".contains(*c))?;
    let (word, after) = rest[1..].trim_start().split_at_checked(4)?;
    if !word.eq_ignore_ascii_case("pass") {
        return None;
    }
    let after = match mark {
        '(' => after.trim_start().strip_prefix(')')?,
        '[' => after.trim_start().strip_prefix(']')?,
        _ => after,
    };
    Some((&item[..end], after_separator(after)?))
}

/// How long the criterion id at the start of `item` is.
fn id_length(item: &str) -> Option<usize> {
    let name = item.get(3..)?;
    let is_id = item[..3].eq_ignore_ascii_case("AC-")
        && name.starts_with(|c: char| c.is_ascii_alphanumeric());
    is_id.then(|| 3 + name.len() - name.trim_start_matches(is_id_char).len())
}

/// The evidence after a colon, a dash or a space.
fn after_separator(rest: &str) -> Option<&str> {
    let words = rest.trim_start();
    let marked = words
        .strip_prefix([':', '—', '–', '-'])
        .map(str::trim_start)
        .filter(|w| !w.is_empty());
    marked.or_else(|| {
        rest.starts_with(char::is_whitespace)
            .then_some(words)
            .filter(|w| !w.is_empty())
    })
}
