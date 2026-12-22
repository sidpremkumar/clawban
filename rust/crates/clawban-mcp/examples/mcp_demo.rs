//! The MCP server on the demo's boards, in a temporary folder, with nothing real behind it. It runs until it is killed:
//!
//! ```sh
//! cargo run -p clawban-mcp --example mcp_demo
//! ```

use std::error::Error;
use std::sync::Arc;

use clawban_domain::board::link::DeepLink;
use clawban_domain::card::agent::CardAgent;
use clawban_domain::ids::BoardId;
use clawban_engine::demo;
use clawban_engine::engine::Engine;
use clawban_engine::ports::fakes::Fakes;
use clawban_mcp::wiring::Window;
use clawban_mcp::{McpProfile, Wiring};

/// There is no window, so it says what it would show.
struct Said;

impl Window for Said {
    fn open(&self, link: DeepLink) {
        println!("would open {link}");
    }

    fn board(&self) -> Option<BoardId> {
        None
    }
}

/// The thread of an agent Clawban started on a card. As this, a call is held to what a card's agent may do.
fn card_agent(engine: &Engine) -> Option<String> {
    let view = engine.view();
    let agents = view
        .workspace()
        .cards
        .iter()
        .filter_map(|c| c.agent.as_ref());
    let mut ours = agents.filter(|a| CardAgent::is_clawban_launched_t3(a));
    ours.next().map(|a| a.thread_id.to_string())
}

fn main() -> Result<(), Box<dyn Error>> {
    let folder = tempfile::tempdir()?;
    let root = folder.path().canonicalize()?;
    let engine = demo::open(&root, &Fakes::at(demo::NOW))?;
    let bridge = std::env::current_exe()?.with_file_name("clawban-mcp-bridge");
    let wiring = Wiring {
        window: Some(Arc::new(Said)),
        ..Wiring::default()
    };
    let server = clawban_mcp::serve(&engine, McpProfile::dev(engine.root(), bridge), wiring)?;
    if let Some(why) = server.trouble() {
        return Err(why.to_string().into());
    }
    println!("port {}", server.port());
    println!("CLAWBAN_HOME={}", root.display());
    if let Some(thread) = card_agent(&engine) {
        println!("a card agent's thread: T3CODE_THREAD_ID={thread}");
    }
    loop {
        std::thread::park();
    }
}
