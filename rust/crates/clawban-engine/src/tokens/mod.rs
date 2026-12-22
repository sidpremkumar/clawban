//! The tokens Clawban keeps: the one for T3's server, and one for each Rex pane that may call Clawban's own tools.
//!
//! They are in `tokens/` under the data folder, in files only the user can read. The list of pane tokens holds hashes,
//! so it gives nothing away. It is written as the Swift app writes it, so either app can take the folder over from the
//! other without ending the agents that run.

mod listed;

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use clawban_domain::ids::{AgentId, BoardId, CardId, RexBlockId};
use clawban_domain::secrets::Redacted;
use clawban_domain::time::{Clock, Timestamp};
use clawban_integrations::rex::redact::Redactor;
use clawban_integrations::rex::runtime::{PaneRole, PaneTokens, TokenOwner};
use clawban_integrations::t3::server::TokenStore;
use clawban_store::atomic::{self, ReadError, WriteError};
use clawban_store::paths::DataRoot;
use clawban_store::seed::Seed;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

/// Why a token couldn't be kept.
#[derive(Debug, thiserror::Error)]
pub enum TokenError {
    #[error(transparent)]
    Read(#[from] ReadError),
    #[error("couldn't save the token: {0}")]
    Write(#[from] WriteError),
    #[error("couldn't delete the token in {}: {source}", path.display())]
    Delete {
        path: PathBuf,
        source: std::io::Error,
    },
    #[error("the list of tokens in {} can't be read: {reason}", path.display())]
    Broken { path: PathBuf, reason: String },
    /// Its content isn't shown, since it may still be most of a token.
    #[error("the token in {} isn't text. Delete the file, then connect again.", .0.display())]
    NotText(PathBuf),
    #[error("\"{0}\" is no agent id")]
    BadAgent(AgentId),
    #[error("no token was made for agent \"{0}\"")]
    Unknown(AgentId),
    #[error("a card agent's token must name its card")]
    NoCard,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
enum Role {
    Card,
    Mate,
    Minion,
}

impl From<PaneRole> for Role {
    fn from(role: PaneRole) -> Self {
        match role {
            PaneRole::Card => Self::Card,
            PaneRole::Captain => Self::Mate,
            PaneRole::Minion => Self::Minion,
        }
    }
}

impl From<Role> for PaneRole {
    fn from(role: Role) -> Self {
        match role {
            Role::Card => Self::Card,
            Role::Mate => Self::Captain,
            Role::Minion => Self::Minion,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "listed::Record", into = "listed::Record")]
struct Record {
    token_hash: String,
    role: Role,
    board: BoardId,
    card: Option<CardId>,
    agent: AgentId,
    /// The pane it works for. Without one the token does nothing yet.
    block: Option<RexBlockId>,
    created_at: Timestamp,
}

/// Whose token somebody showed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Bearer {
    /// This agent, in this pane.
    Pane {
        owner: TokenOwner,
        block: RexBlockId,
    },
    /// An agent whose pane hasn't started yet.
    NotYet,
    Nobody,
}

#[derive(Debug)]
struct Kept {
    panes: BTreeMap<AgentId, Record>,
    seed: Seed,
}

/// Hears that Clawban got leave to ask T3's server for things, or gave it up.
type OnT3Change = Box<dyn Fn() + Send + Sync>;

/// The tokens of one data folder. It backs both [`TokenStore`] and [`PaneTokens`].
pub struct Tokens {
    folder: PathBuf,
    t3_file: PathBuf,
    kept: Mutex<Kept>,
    /// Told every token, so none is ever shown.
    redactor: Arc<Redactor>,
    clock: Arc<dyn Clock>,
    on_t3_change: OnceLock<OnT3Change>,
}

fn hash(token: &str) -> String {
    let hash = Sha256::digest(token.as_bytes());
    hash.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// It names a file, so it holds nothing but what Clawban's own ids do.
fn checked(agent: &AgentId) -> Result<&str, TokenError> {
    let text = agent.as_str();
    let is_plain = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    if text.starts_with("cb_") && text.len() <= 64 && text.chars().all(is_plain) {
        Ok(text)
    } else {
        Err(TokenError::BadAgent(agent.clone()))
    }
}

/// The token in a file, or `None` when there is none.
fn read_token(path: &Path) -> Result<Option<String>, TokenError> {
    let Some(bytes) = atomic::read(path)? else {
        return Ok(None);
    };
    let text = std::str::from_utf8(&bytes).map_err(|_| TokenError::NotText(path.to_owned()))?;
    let text = text.trim();
    Ok((!text.is_empty()).then(|| text.to_owned()))
}

impl Tokens {
    /// Reads the tokens that are there. Those whose pane never started are ended. `seed` makes the new ones, so it must
    /// be random outside of tests. A single token that can't be read doesn't stop the others: see [`Self::troubles`].
    pub fn open(
        root: &DataRoot,
        seed: Seed,
        redactor: Arc<Redactor>,
        clock: Arc<dyn Clock>,
    ) -> Result<Self, TokenError> {
        let folder = root.path().join("tokens");
        let list = folder.join("registry.json");
        let records: Vec<Record> = match atomic::read(&list)? {
            Some(bytes) => serde_json::from_slice(&bytes).map_err(|e| TokenError::Broken {
                path: list,
                reason: e.to_string(),
            })?,
            None => Vec::new(),
        };
        let (live, never_started): (Vec<_>, Vec<_>) =
            records.into_iter().partition(|r| r.block.is_some());
        let panes = live.into_iter().map(|r| (r.agent.clone(), r)).collect();
        let tokens = Self {
            folder,
            t3_file: root.t3_token(),
            kept: Mutex::new(Kept { panes, seed }),
            redactor,
            clock,
            on_t3_change: OnceLock::new(),
        };
        if let Some(token) = tokens.load() {
            tokens.redactor.register(token.expose());
        }
        for agent in tokens.lock().panes.keys() {
            if let Ok(Some(token)) = tokens.file(agent).and_then(|file| read_token(&file)) {
                tokens.redactor.register(&token);
            }
        }
        if !never_started.is_empty() {
            for record in &never_started {
                tokens.forget_file(&record.agent);
            }
            tokens.save_list(&tokens.lock().panes)?;
        }
        Ok(tokens)
    }

    fn lock(&self) -> MutexGuard<'_, Kept> {
        // The list is only changed once the file is written, so one that panicked left nothing half done.
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn file(&self, agent: &AgentId) -> Result<PathBuf, TokenError> {
        Ok(self.folder.join(format!("{}.token", checked(agent)?)))
    }

    fn t3_file(&self) -> PathBuf {
        self.t3_file.clone()
    }

    fn save_list(&self, panes: &BTreeMap<AgentId, Record>) -> Result<(), TokenError> {
        let list = self.folder.join("registry.json");
        let records: Vec<&Record> = panes.values().collect();
        let bytes = serde_json::to_vec_pretty(&records).map_err(|e| TokenError::Broken {
            path: list.clone(),
            reason: e.to_string(),
        })?;
        atomic::create_private_dir(&self.folder)?;
        Ok(atomic::write(&list, &bytes)?)
    }

    /// Changes the list, on disk first.
    fn change<T>(
        &self,
        kept: &mut Kept,
        change: impl FnOnce(&mut BTreeMap<AgentId, Record>) -> Result<T, TokenError>,
    ) -> Result<T, TokenError> {
        let mut panes = kept.panes.clone();
        let made = change(&mut panes)?;
        self.save_list(&panes)?;
        kept.panes = panes;
        Ok(made)
    }

    /// Deletes an agent's token file and lets its text be shown again.
    fn forget_file(&self, agent: &AgentId) {
        let Ok(file) = self.file(agent) else { return };
        if let Ok(Some(token)) = read_token(&file) {
            self.redactor.unregister(&token);
        }
        // The hash is off the list, so a file that stays opens nothing.
        let _ = std::fs::remove_file(file);
    }

    /// The token for T3's server, or `None` until Clawban has been connected. [`TokenStore::load`] can't say that the file
    /// is broken and reports no token then; this says why.
    pub fn t3_token(&self) -> Result<Option<Redacted<String>>, TokenError> {
        Ok(read_token(&self.t3_file())?.map(Redacted::new))
    }

    /// Everything that is wrong with the token files now, for the app to show. They are left as they are.
    pub fn troubles(&self) -> Vec<TokenError> {
        let agents: Vec<AgentId> = self.lock().panes.keys().cloned().collect();
        let panes = agents.iter().map(|agent| read_token(&self.file(agent)?));
        let read = std::iter::once(read_token(&self.t3_file())).chain(panes);
        read.filter_map(Result::err).collect()
    }

    /// One that can't be read is never replaced.
    fn save_t3_token(&self, token: &Redacted<String>) -> Result<(), TokenError> {
        self.t3_token()?;
        self.redactor.register(token.expose());
        atomic::create_private_dir(&self.folder)?;
        atomic::write(&self.t3_file(), token.expose().as_bytes())?;
        self.t3_changed();
        Ok(())
    }

    /// Forgets the token for T3's server: Settings' "Disconnect". T3 still honours it until the user revokes it there, so
    /// it stays hidden for as long as the app runs. One that can't be read is an error, and stays as it is.
    ///
    /// Subscribers hear [`Change::T3ConnectionChanged`](crate::events::Change::T3ConnectionChanged).
    pub fn forget_t3(&self) -> Result<(), TokenError> {
        if self.t3_token()?.is_none() {
            return Ok(());
        }
        let file = self.t3_file();
        std::fs::remove_file(&file).map_err(|source| TokenError::Delete { path: file, source })?;
        self.t3_changed();
        Ok(())
    }

    /// Has `told` hear of each new or forgotten token for T3's server. The first engine that asks is told.
    pub(crate) fn on_t3_change(&self, told: impl Fn() + Send + Sync + 'static) {
        let _ = self.on_t3_change.set(Box::new(told));
    }

    fn t3_changed(&self) {
        if let Some(told) = self.on_t3_change.get() {
            told();
        }
    }

    /// Whose `token` it is.
    pub fn whose(&self, token: &str) -> Bearer {
        // Comparing hashes gives away nothing about the token.
        let hash = hash(token);
        let kept = self.lock();
        let Some(record) = kept.panes.values().find(|r| r.token_hash == hash) else {
            return Bearer::Nobody;
        };
        match &record.block {
            None => Bearer::NotYet,
            Some(block) => Bearer::Pane {
                owner: TokenOwner {
                    role: record.role.into(),
                    board: record.board,
                    card: record.card,
                    agent: record.agent.clone(),
                },
                block: block.clone(),
            },
        }
    }

    /// Ends the tokens of panes that are gone. `live` are the panes Rex has.
    pub fn keep_only(&self, live: &[RexBlockId]) {
        let gone: Vec<AgentId> = {
            let kept = self.lock();
            let started = kept.panes.values().filter(|r| r.block.is_some());
            let gone = started.filter(|r| r.block.as_ref().is_some_and(|b| !live.contains(b)));
            gone.map(|r| r.agent.clone()).collect()
        };
        if !gone.is_empty() {
            self.revoke(&gone);
        }
    }

    /// Ends the tokens of everybody on these boards: coordinators and card agents.
    pub(crate) fn end_on(&self, boards: &[BoardId]) {
        let gone: Vec<AgentId> = {
            let kept = self.lock();
            let gone = kept.panes.values().filter(|r| boards.contains(&r.board));
            gone.map(|r| r.agent.clone()).collect()
        };
        if !gone.is_empty() {
            self.revoke(&gone);
        }
    }

    fn make(&self, owner: &TokenOwner) -> Result<PathBuf, TokenError> {
        if owner.role == PaneRole::Card && owner.card.is_none() {
            return Err(TokenError::NoCard);
        }
        let file = self.file(&owner.agent)?;
        let mut kept = self.lock();
        let token: String = kept
            .seed
            .bytes()
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        let record = Record {
            token_hash: hash(&token),
            role: owner.role.into(),
            board: owner.board,
            card: owner.card,
            agent: owner.agent.clone(),
            block: None,
            created_at: self.clock.now().into(),
        };
        self.redactor.register(&token);
        atomic::create_private_dir(&self.folder)?;
        atomic::write(&file, token.as_bytes())?;
        let listed = self.change(&mut kept, |panes| {
            panes.insert(record.agent.clone(), record);
            Ok(())
        });
        if listed.is_err() {
            self.forget_file(&owner.agent);
        }
        listed.map(|()| file)
    }

    fn start(&self, agent: &AgentId, block: &RexBlockId) -> Result<(), TokenError> {
        self.change(&mut self.lock(), |panes| {
            let record = panes.get_mut(agent);
            let record = record.ok_or_else(|| TokenError::Unknown(agent.clone()))?;
            record.block = Some(block.clone());
            Ok(())
        })
    }
}

impl std::fmt::Debug for Tokens {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let panes = self.lock().panes.len();
        f.debug_struct("Tokens").field("panes", &panes).finish()
    }
}

impl TokenStore for Tokens {
    fn load(&self) -> Option<Redacted<String>> {
        self.t3_token().ok().flatten()
    }

    fn save(&self, token: &Redacted<String>) -> Result<(), String> {
        self.save_t3_token(token).map_err(|error| error.to_string())
    }
}

impl PaneTokens for Tokens {
    fn issue(&self, owner: &TokenOwner) -> Result<PathBuf, String> {
        self.make(owner).map_err(|error| error.to_string())
    }

    fn activate(&self, agent: &AgentId, block: &RexBlockId) -> Result<(), String> {
        self.start(agent, block).map_err(|error| error.to_string())
    }

    fn revoke(&self, agents: &[AgentId]) {
        let mut kept = self.lock();
        for agent in agents {
            self.forget_file(agent);
            kept.panes.remove(agent);
        }
        // Off the list in memory they open nothing from now on. A list that couldn't be written names panes that are
        // gone, which `keep_only` finds after the next start.
        let _ = self.save_list(&kept.panes);
    }
}

#[cfg(test)]
mod tests;
