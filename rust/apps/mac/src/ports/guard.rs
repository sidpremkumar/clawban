//! Keeps a copy that isn't live from acting on agents: what is on this Mac can be read and shown, never started or
//! changed. A live one is asked before each act whether it still may, as the installed app can be opened at any time.

use std::collections::BTreeSet;
use std::sync::Arc;

use clawban_domain::agent_runtime::{
    AgentRuntime, AgentSnapshot, Capability, ReadRequest, RuntimeError, RuntimeKind, SendRequest,
    SettleRequest, StartRequest, Started, ThreadMessage,
};
use clawban_domain::card::agent::CardAgent;
use clawban_engine::outbound::live::Permit;

pub struct Guarded {
    pub runtime: Arc<dyn AgentRuntime>,
    /// Leave to act. `None` in a copy that isn't live.
    pub permit: Option<Permit>,
}

impl Guarded {
    fn to_act(&self) -> Result<&dyn AgentRuntime, RuntimeError> {
        let Some(permit) = &self.permit else {
            return Err(RuntimeError::Failed(
                "This copy of Clawban only looks at agents. Start it with --live to let it act on them."
                    .to_owned(),
            ));
        };
        let may = permit.check();
        may.map_err(|why| RuntimeError::Failed(why.to_string()))?;
        Ok(&*self.runtime)
    }
}

impl AgentRuntime for Guarded {
    fn kind(&self) -> RuntimeKind {
        self.runtime.kind()
    }

    fn capabilities(&self) -> BTreeSet<Capability> {
        self.runtime.capabilities()
    }

    fn is_installed(&self) -> bool {
        self.runtime.is_installed()
    }

    fn start(&self, request: &StartRequest) -> Result<Started, RuntimeError> {
        self.to_act()?.start(request)
    }

    fn send(&self, agent: &CardAgent, request: &SendRequest) -> Result<(), RuntimeError> {
        self.to_act()?.send(agent, request)
    }

    fn read(
        &self,
        agent: &CardAgent,
        request: ReadRequest,
    ) -> Result<Vec<ThreadMessage>, RuntimeError> {
        self.runtime.read(agent, request)
    }

    fn status(&self, agent: &CardAgent) -> Result<AgentSnapshot, RuntimeError> {
        self.runtime.status(agent)
    }

    fn focus(&self, agent: &CardAgent) -> Result<Option<String>, RuntimeError> {
        self.runtime.focus(agent)
    }

    fn settle(&self, agent: &CardAgent, request: SettleRequest) -> Result<(), RuntimeError> {
        self.to_act()?.settle(agent, request)
    }
}
