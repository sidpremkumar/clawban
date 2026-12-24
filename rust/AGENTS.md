# Clawban in Rust: rules for agents

`rust/` is Clawban for the Mac and iPhone, written in Rust and [Rune](https://github.com/anomalyco/rune). It replaced a
SwiftUI app, which is gone from the repo. Comments and docs here that say "the Swift app", or name one of its files, mean that
one: `git show v0.1.509:Sources/Clawban/…` has it.

**A merge to `main` ships a beta.** Until the cutover PR has brought the port to `main`, its work lands on the integration
branch `feat/rune-port` and no port PR is opened against `main`.

```sh
cd rust
scripts/check.sh                                   # format, lints, tests, layout: what CI runs
cargo run -p clawban-workbench                     # the dev app that shows each stage's work
cargo run -p clawban-workbench -- --snap /tmp/about.png --scene about
```

You need [rustup](https://rustup.rs); `rust-toolchain.toml` picks the toolchain.

## Layers

`scripts/check-layout.sh` fails on any dependency edge between workspace crates that is not in this table, dev
dependencies included.

| Crate | Owns | May import |
| --- | --- | --- |
| `crates/clawban-domain` | types and rules, no I/O | nothing |
| `crates/clawban-rex-protocol` | the JSON the Rex hook writes | nothing; third-party: `serde`, `serde_json` only |
| `crates/clawban-store` | files on disk | domain |
| `crates/clawban-integrations` | processes, network, other tools | domain, rex-protocol; **never store** |
| `crates/clawban-engine` | runs the rules against store and integrations | domain, store, integrations |
| `crates/clawban-mcp` | MCP tools and their server | domain, engine |
| `crates/clawban-kit` | shared Rune components, test snapshots | `rune`, `rune-kit`; no workspace crate |
| `apps/mac`, `apps/ios`, `apps/workbench` | wiring and views | any |
| `bins/clawban-mcp-bridge` | the stdio MCP bridge | nothing |
| `bins/clawban-rex-hook` | the Rex hook | rex-protocol |
| `xtask` | CI, layout, test-map and release tooling | nothing |

Only the kit and the apps use Rune. Integrations get secrets through the `SecretSource` trait in
`clawban_domain::secrets`, which the store implements.

Limits, also checked: 800 lines in a source file, 1,000 in a test file (`tests.rs`, `*_tests.rs` or under `tests/`), 40
source files in a folder. Split by responsibility before you reach them.

## Code

- **State and views.** One state struct per screen, plus functions that turn it into elements. Views don't change
  state; handlers do.
- **Timed or modal behaviour** is an `enum State` and a pure `fn step(state, event) -> Effects`. The caller runs the
  effects. No flags that can contradict each other.
- **No I/O on the UI thread.** Start it on a background task and post the result back through an `AppHandle`.
- **Typed errors**, one enum per module with `thiserror`. Parse JSON into types at the edge: no `serde_json::Value`
  passes between modules.
- **Inject the world.** Clocks (`clawban_domain::time::Clock`), process spawning, secrets and file roots come in
  through traits or parameters, so tests are hermetic: no real home folder, network, time or processes.
- **No test may fail for being slow.** Wait until something has happened, without a limit (CI's job has one), and use a
  clock that only the test moves. A test that measures time is `#[ignore]`d and run by hand.
- `unwrap`, `todo!` and `dbg!` are errors outside tests. Clippy exempts only `#[test]` functions and `#[cfg(test)]`
  modules, so a helper in a `tests/` file has to use `expect` or return a `Result`.

### Unsafe

`unsafe_code` is denied. Four modules may open with `#![allow(unsafe_code)]`, and every block in them needs a
`// SAFETY:` comment: `clawban-kit`'s `webview` and `effects/native/layers.rs`, `apps/ios/src/ffi.rs` (exported
functions) and `apps/mac/src/platform/`.

### Banned calls

`clippy.toml` bans `Instant::now`, `SystemTime::now`, `std::env::var`, `std::env::var_os` and `std::process::Command::new`
in the whole workspace, tests included. This is the closed list of places that may use them, each with
`#[expect(clippy::disallowed_methods, reason = "...")]` on the smallest item:

| Site | Why |
| --- | --- |
| `clawban-domain/src/time.rs` | `SystemClock`, the one real `Clock` |
| `clawban-store/src/paths.rs` | reads `CLAWBAN_HOME` |
| `clawban-integrations/src/process/` | builds the child environment allow-list, and starts every process |
| `clawban-kit/src/webview/tests.rs` | runs its own test binary again, so WebKit gets a main thread |
| `bins/clawban-rex-hook/src/main.rs` | reads `CLAWBAN_AGENT_ID` and `REX_BLOCK` |
| `bins/clawban-mcp-bridge/src/main.rs` | reads `CLAWBAN_HOME`, since it can't import the store |
| `bins/clawban-mcp-bridge/src/launch.rs` | opens the installed app it is a part of |
| `main` of `apps/mac`, `apps/workbench` and `apps/ios` (`src/lib.rs`) | process start |
| `xtask/src/sys.rs` and `xtask/tests/` | CI and release tooling invokes external tools, reads env vars, and runs release script tests |

`check-layout.sh` rejects the attribute anywhere else. Don't get around it with another call that reads the same thing.

## Dependencies

- Stage S1 declared every third-party crate wave A needs, in `[workspace.dependencies]` and in the crates that use them.
- If a later stage still needs another, add it to **that stage's own crate's `Cargo.toml` only**.
- Never change `serde_json`'s features. `preserve_order` above all: Cargo unifies features, so it would change map
  ordering in every crate.
- Rune is pinned once, in `rust/Cargo.toml`. No crate names a rev, and no stage bumps it on the side.
- Before merge, rebase on `feat/rune-port` and regenerate `Cargo.lock` from its version (take theirs, then
  `cargo check --workspace`). `check.sh` runs with `--locked`, so commit the lock file.

## Names

Keep the role names the Swift app uses (at b0cd3ab). They are distinct roles and distinct types:

- the **captain** coordinates a board (`Captain`)
- the **mission mate** coordinates one mission (`MissionMate`)
- the **minion** reviews (`Minion`)

Don't merge them into one "coordinator" type with a kind. The retired name `master` must not appear in identifiers;
where old data still holds it, map it at the edge.

## Data folder

Dev builds use `~/Library/Application Support/Clawban-RuneDev`, or `$CLAWBAN_HOME` when set. They never write to
`~/Library/Application Support/Clawban` or to the preferences domain `com.sidpremkumar.clawban`: those are the user's
real boards. Reading them for an import is fine; open them read-only.

Only a bundle whose id is `com.sidpremkumar.clawban` is a release (`apps/mac/src/profile.rs`): it works in the Swift app's
folder, on port 47821, live. On its first start there it backs the Swift app's data up and imports it
(`clawban-store/src/takeover`), and never changes `store.json` or the preferences. Test it with `Place::release` on a
temporary home, and never start a bundle with that id: it would take over the user's own Clawban.

What the Swift app left and this app goes on with keeps its form, because agents and hooks from before the update still use
it: `tokens/registry.json`, `secrets.json`, `mcp.json` and the hook's files in `rex-state/`.

Logs go in the data folder too, under `logs/`: `~/Library/Logs/Clawban` is the shipped app's.

`clawban-rex-hook` has no default folder outside the shipped app: without an absolute `--state-dir` it writes nothing. `HookInstaller` always passes one, and
changes only the entries that run its own `program`; those of the shipped app, or of any other copy, stay as they are.

## The Workbench

Every pane is registered in `apps/workbench/src/panes/mod.rs`. A new one adds its line there, like the others, and the
rest goes in **its own file**:

1. Define a full `Pane { id, title, init, view, scenes, commands }`. `panes/about.rs` is the example.
2. Keep the pane's state in its own struct. `init` inserts it (`states.insert(MyPane::default())`); the view reads it
   with `w.states.get::<MyPane>()` and handlers change it with `w.states.get_mut::<MyPane>()`.
3. The first scene has the pane's id and opens it. Add a scene for each state worth a snapshot; `--scene` takes the name.
4. For work off the UI thread, clone `w.handle`, run a `rune::task`, and post back with `handle.update(..)`.
5. `commands` adds `clawban-workbench <name> [args]`, for runs that need no window.
6. If the pane needs more than one file, make it a folder: `panes/<id>/mod.rs`.

Errors and "nothing here" go through `empty_state(k, title, reason, action)`. A pane with a Live mode shows its typed
errors there: never a blank list.

`--help` lists Rune's headless flags: `--snap out.png`, `--tree tree.json`, `--script events.json`, `--video clip.mp4`.

## Goldens

`clawban_kit::testing::assert_golden(app, &Golden { .. })` renders a scene without a window and compares it with
`rust/goldens/<area>/<name>.png`. The test in `panes/about.rs` is the example.

```sh
CLAWBAN_BLESS=1 cargo test -p clawban-workbench    # write the goldens instead of checking them
```

Look at every blessed picture before you commit it. A failure leaves the actual picture in `rust/target/goldens/`. Keep
system fonts (`k.ty.mono`), times and paths out of goldens: they differ between machines.

## Test map

Each Swift test is ported one for one or deferred with a reason, in the stage's own `docs/test-map/S<n>.md`. See
`docs/test-map/README.md`.

## Pull requests

- Base `feat/rune-port` until the cutover PR is merged, `main` after that. One subject per PR.
- **`## Proof`**: numbered steps to see the work, what you saw, and the output of
  `git diff --stat origin/feat/rune-port`, which must show only the stage's in-scope paths. This is acceptance AC-10: no
  shipped Swift app changed, and no real data written or committed.
- **`## Swift tests covered`**: the Swift files and tests this stage ports or defers, matching its test-map file.
- **This repo is public.** Commit at most three compressed PNG stills per stage, under `docs/proof/rune/`, made from
  fixtures or `--demo` data. Never commit video, or screenshots of the user's real boards, threads, tokens or paths.
  Report runs on real data as counts in the PR text, and give the exact command that reproduces any recording.
- CI: `ci.yml` runs `check.sh` on every PR, and `ios.yml` builds the iPhone app when a PR touches it. Neither can publish.
