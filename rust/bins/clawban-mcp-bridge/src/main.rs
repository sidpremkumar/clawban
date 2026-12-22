//! A stdio MCP server that forwards to the running app's local HTTP server: newline-delimited JSON-RPC 2.0 on stdin and
//! stdout. It is installed as `clawban-mcp` too, and is the same under either name.
//!
//! Must not import any other workspace crate: agents start one of these each, so it stays small.

mod app;
mod config;
mod launch;
mod rpc;

use std::io::{self, BufRead as _, Write as _};
use std::process::ExitCode;

use app::{App, AskTheUser, Launcher, RealPause};
use config::{Build, Env, Finder};
use launch::{Installed, MacOpen, OpenInstalled};
use rpc::Bridge;

/// Everything the bridge takes from its environment.
#[expect(
    clippy::disallowed_methods,
    reason = "the bridge can't import clawban-store, so it reads its environment itself"
)]
fn environment() -> Env {
    let path = |name| std::env::var_os(name).map(Into::into);
    let text = |name| std::env::var(name).ok();
    Env {
        home: path("HOME"),
        root: path("CLAWBAN_HOME"),
        config: path("CLAWBAN_MCP_CONFIG"),
        token_file: path("CLAWBAN_TOKEN_FILE"),
        thread: text("T3CODE_THREAD_ID"),
        agent: text("CLAWBAN_AGENT_ID"),
        block: text("REX_BLOCK"),
    }
}

fn serve(bridge: &mut Bridge<'_>) -> io::Result<()> {
    let mut input = io::stdin().lock();
    let mut line = Vec::new();
    while input.read_until(b'\n', &mut line)? > 0 {
        for answer in bridge.answers(&line) {
            // stdout carries protocol messages only.
            let mut output = io::stdout().lock();
            writeln!(output, "{answer}")?;
            output.flush()?;
        }
        line.clear();
    }
    Ok(())
}

fn main() -> ExitCode {
    if std::env::args().any(|arg| arg == "--version") {
        println!("clawban-mcp {}", rpc::VERSION);
        return ExitCode::SUCCESS;
    }
    let env = environment();
    let exe = std::env::current_exe().and_then(|exe| exe.canonicalize());
    let installed = exe.ok().and_then(|exe| Installed::around(&exe));
    let (build, launcher): (_, Box<dyn Launcher>) = match installed {
        Some(installed) => {
            let with = MacOpen;
            (Build::Release, Box::new(OpenInstalled { installed, with }))
        }
        None => (Build::Dev, Box::new(AskTheUser)),
    };
    let finder = match Finder::new(build, &env) {
        Ok(finder) => finder,
        Err(why) => {
            eprintln!("clawban-mcp: {why}");
            return ExitCode::FAILURE;
        }
    };
    let mut bridge = Bridge {
        app: App::new(finder, launcher.as_ref(), &RealPause),
        context: rpc::context(&env),
    };
    match serve(&mut bridge) {
        Ok(()) => ExitCode::SUCCESS,
        // The client is gone.
        Err(why) if why.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("clawban-mcp: {why}");
            ExitCode::FAILURE
        }
    }
}
