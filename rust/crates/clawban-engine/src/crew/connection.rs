//! Spots an agent that lost its Clawban tools. Claude Code never tries a tool server again that failed at the start of a
//! session, so they stay gone until the session is restarted.

use clawban_domain::chat::transcript::ItemKind;
use clawban_domain::time::Timestamp;

use crate::monitor::eyes::Recent;

/// What the agent is told after Clawban restarted its session.
pub const RESTARTED: &str = "[Clawban] Your Clawban tools failed to load in your last session, so Clawban restarted \
    it. The clawban_* tools are back; pick up where you left off.";

const SERVER: &str = "mcp server \"clawban\"";
const FAILED_SERVERS: &str = "failed_mcp_servers";
/// How far behind the server's name its failure may stand, in characters.
const NEAR: usize = 160;

/// Whether `text` says that Clawban's own server failed. Other servers' failures and talk about Clawban don't count.
pub fn is_lost(text: &str) -> bool {
    // It is often quoted out of JSON.
    let text = text.replace("\\\"", "\"").to_lowercase();
    let is_near = |after: &str| {
        let near: String = after.chars().take(NEAR).collect();
        near.contains("timed out") || near.contains("failed")
    };
    let named = text.match_indices(SERVER);
    let mut after_name = named.map(|(at, name)| &text[at + name.len()..]);
    if after_name.any(is_near) {
        return true;
    }
    let list = text.split_once(FAILED_SERVERS).map(|(_, after)| after);
    let list = list.and_then(|after| after.split(']').next());
    list.is_some_and(|list| list.contains("\"clawban\""))
}

/// Whether a tool, a notice or the agent said so, after `since`. What the user wrote doesn't count.
pub fn is_lost_in(items: &[Recent], since: Option<Timestamp>) -> bool {
    let is_new =
        |recent: &&Recent| since.is_none_or(|since| recent.at.is_some_and(|at| at > since));
    let mut new = items.iter().filter(is_new);
    new.any(|recent| match &recent.item.kind {
        ItemKind::Tool(tool) => {
            let said = [&tool.output, &tool.input].into_iter().flatten();
            said.chain([&tool.summary]).any(|text| is_lost(text))
        }
        ItemKind::Message { is_user, text, .. } => !is_user && is_lost(text),
        ItemKind::Notice { text, .. } => is_lost(text),
        ItemKind::Reasoning(_) | ItemKind::Request(_) => false,
    })
}
