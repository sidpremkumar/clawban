//! Clawban for Mac: wires the engine, the MCP server and the Rune views together. Not built yet.
//!
//! May import any workspace crate. Holds no rules of its own: those belong in the domain or the engine.

mod platform;

#[expect(
    clippy::disallowed_methods,
    reason = "launch time is measured from main"
)]
fn main() {
    let launched = std::time::Instant::now();
    println!("Clawban (Rune) is not built yet; run `cargo run -p clawban-workbench`.");
    eprintln!("exited after {:?}", launched.elapsed());
}
