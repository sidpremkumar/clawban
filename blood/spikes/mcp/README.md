# Trial: Blood runs the MCP server and the stdio bridge

**Bridge: yes. Server: yes for these three tools, partly for the whole of Clawban's.** Blood 0.0.19, as released, runs both
without a patch and without a line of C. Every answer that an agent would get is the same as Rust's, and bad input doesn't
stop the server. The "partly" is about faults in our own code: a Blood program that runs into one ends, where the Rust
server answers with an error and goes on.

Tried on 2026-12-22 on an Apple M3 Pro with macOS 26.5, against `feat/blood-port` at b4b36bda.

## Run it

```sh
export PATH="$HOME/.blood/bin:$PATH"   # blood --version: 0.0.19
export CARGO_TARGET_DIR="$HOME/Library/Caches/clawban-blood-trials/target"
(cd ../../../rust && cargo build --release -p clawban-mcp --example mcp_demo && cargo build --release -p clawban-mcp-bridge)
blood build --release && blood build mcp.server.main --release -o clawban-mcp-server

python3 trial.py compare   # the same requests to both servers, and through both bridges: 10 s
python3 trial.py bad       # bad input to both servers: 17 s
python3 trial.py measure   # size, start and memory: 10 s
python3 trial.py wait      # an app that is late, restarts or is slow: 5 minutes
python3 trial.py session   # what proof/session.txt shows
```

`compare` is the comparison; it ends with 0 when there is no difference beyond the two below. Each run makes its own
temporary folders, starts the Rust demo and gives Blood a copy of the demo's boards. The scripts refuse to print a token.

There are two packages because only a package's `entry` gets the system's services. `src/` is the bridge and what both
share, and `blood build` makes `./bridge` of it. `server/` is the server.

## Each part

| Part | Answer | What was seen |
| --- | --- | --- |
| Bridge: JSON-RPC, a message a line | Yes | 21 of 23 lines get the same bytes back as from Rust's bridge, with either server behind it. The other two are ids nobody sends, see below |
| Bridge: environment, token files, never the installed app | Yes | As `config.rs`. Unit tests |
| Bridge: waits for the app, long calls | Yes | `trial.py wait`: an app that starts 3 s later answers after 3.2 s, and without one the agent hears so after 12.1 s. A server that restarts with another token is found again. A tool that takes 275 s is answered; one that takes 290 s is given up at 280.0 s |
| Server: HTTP limits and refusals | Yes | 50 of 50 requests get the same status, headers and body |
| Server: token | Yes | 32 bytes from the system (`getentropy`), compared by macOS's `timingsafe_bcmp`. No Blood crypto |
| Server: the three tools | Yes | 186 of 186 calls get the same text, and `workspace.json` has the same content afterwards |
| Server: a card's agent is held to its card | Yes | The same refusals, word for word. Agents in Rex panes: unit tests only |
| Server: carries on after a fault in a tool | **No** | See the first gap |
| Server: tools that wait on an agent or a program | Not shown | These three answer from memory, on one thread. See the second gap |

## Compared with Rust

`trial.py compare` sends the same requests to both and compares everything, apart from what each run makes anew (token,
port, folder, process and the random name of the marks around outside text).

| What | The same |
| --- | --- |
| Definitions of the three tools, keys in order | 3 of 3 |
| HTTP requests: status, headers, body | 50 of 50 |
| Tool calls: status, JSON, text | 186 of 186 |
| `workspace.json` after them: boards, cards and the rest | 25 of 25 |
| Lines through both bridges to the Rust server | 21 of 23 |
| Lines through both bridges to the Blood server | 21 of 23 |

All the differences found:

1. **The id `-0`** comes back as `-0`, from Rust as `-0.0`.
2. **An id over 20 digits** comes back as it was. Rust makes a float of it: `1.2345678901234568e+29`.
3. **The Blood bridge waits up to 12 seconds** for an app that isn't there. Rust's development build says so at once, and its
   release build waits as long after opening the app. Opening the app is out of scope here.
4. **`tools/list`** has the 3 tools of this trial, not 55. Another tool's name gets Rust's answer for a tool that doesn't exist.

## Bad input

`trial.py bad`. Both servers did the same in every case, and both kept running.

| Case | Blood and Rust |
| --- | --- |
| Broken JSON, JSON nested 200 deep | 400 |
| Wrong token, no token | 401 |
| `Origin`, another `Host` | 403 |
| `Transfer-Encoding`, two lengths, a head of 64 KB and 1 byte, a head without end | 400 |
| A body over 8 MB, announced; 9 MB really sent | 413, and the answer arrives |
| A body of exactly 8 MB | 200 |
| A TLS hello; 1 KB of noise | 400; 403 |
| Half a request, then closed | Closed |
| Half a request, then silence | Closed after 15 s (Blood only: the Rust demo's clock stands still) |
| A byte at a time; the sender closes its side after a whole request | 200 |
| 200 clients that hang up at once | Nothing happens |
| 50 requests at once | 50 times 200, all the same answer |
| 100 connections held open | 64 stay open, 16 get 503, 20 are closed |

Afterwards the Blood server holds no socket but its listener.

## Measurements

Release builds; `blood build` makes one unless told otherwise. The middle of 100 starts of each bridge, taken in turns against the
Rust server, in two runs. The Mac was in use (load average about 8), so read the times as "about half", not to the tenth.

| Bridge | Blood | Rust |
| --- | --- | --- |
| File | 699,507 bytes | 4,720,016 bytes, 3,987,104 stripped |
| Start to the answer to `initialize` | 2.7 and 3.0 ms | 5.2 and 6.1 ms |
| Start to the answer of `clawban_list_boards` | 2.9 and 3.4 ms | 5.8 and 6.6 ms |
| Memory, idle after `initialize` (footprint / resident) | 1.0 / 2.0 MB | 1.6 / 6.2 MB |
| Memory, idle after 100 more calls | 2.7 to 2.8 / 3.7 to 3.8 MB | 4.1 to 4.3 / 9.2 to 9.4 MB |

The servers answer `clawban_get_board` in 0.34 to 0.38 ms (Blood) and 0.26 to 0.29 ms (Rust). Their sizes and memory don't compare:
the Rust demo has the whole engine in it.

## Tests

24 tests, 9 for the bridge and what both share, 15 for the server. They pass plain and with `--asan`, `--ubsan` and `--tsan`. `compare` and `bad` also
pass with both programs built with each of the three. There was no false race from issue 407: nothing here uses
`Shared` or a second thread, so `--tsan` had little to find.

## Gaps, and the smallest way round each without patching Blood

- **A trap ends the program.** An index past the end ends the process, also when it happens in a task of its own (tried:
  exit code 101). Rust catches a panic in a tool and answers "Something went wrong
  inside Clawban". With the server inside the app, one such fault in one tool would take the app with it. Way round: run
  the server as a small process of its own that the app starts again. The bridge copes with that already (tried: a server that comes
  back with another token). What was being asked is lost.
- **One thread does everything.** That is simple and fast here, but a tool that waits for minutes would hold up all others.
  Way round, not tried: give such calls a task and send the answer back to the loop over a pipe. A task can't borrow
  what holds a `Channel` or a `Mutex`, which is why the loop itself has no tasks.
- **Only a package's `entry` gets the system's services.** A second program in the package fails to build with
  "unsupported generics", which doesn't say so. Way round, done here: a package for each.
- **No file can be built into a program**, as `include_str!` does. Way round, done here: the tools' definitions are
  copied as text in `server/schemas.blood`. For 55 tools a script should make that file.
- **`std.json` keeps the last of two keys with the same name**, and refuses neither. serde refuses such a call. Way
  round, done here: 13 lines in `tools.blood`.
- **The `jsonrpc` package is stricter than our bridge**: it refuses a message without `jsonrpc` and an empty batch, which
  the Rust bridge takes. Way round, done here: `std.json` alone.
- **Three pieces are copies.** Dates and the installed-app check come from the storage trial, and the reader of HTTP answers is a
  second one beside the HTTPS trial's. Trials don't depend on each other, and those packages bring SQLite and Apple's
  frameworks along. For the port: small packages of plain Blood for time, the data folder and HTTP.
- **A wrong C declaration isn't noticed.** I first had the two pointers of `timingsafe_bcmp` in the wrong order. It passed
  `blood check` and crashed at the first request, as it would in any language. Way round: a test for each C function, which there is now.

## Not tried

- The other 52 tools, tokens for Rex panes, the log of refusals and the log of moves (`moves.log`).
- A board that syncs with Linear and a hands-off card, against Rust: the demo has neither board nor card like that. Unit tests cover them,
  but those only say what I read in the Rust code.
- The server inside an app with a window, beside the engine's own changes. This one owns its boards, and saves before it
  answers; Rust saves a moment later.
- A real agent as the client, a day's running, other Macs and versions of macOS.
- More than one user on the Mac, and anything that attacks from the same account.

## Draft issues for Blood (not filed)

1. A second `main` in a package that isn't its `entry`: `blood check` passes and `blood build x.main` says "unsupported
   generics". Naming the service and the rule would help; so would several entries in a package.
2. A way to contain a trap in a task, so that a server can answer 500 and carry on.
3. `std.json.ParseOptions`: an option to refuse a key that is there twice.
4. Building a file's text into a program.

## Size and time

3,568 lines of Blood: 752 for the bridge and what both share, 2,668 for the server, 95 of the tools' definitions as text and 53
that keep both away from the installed app's folder. 303 more of tests. 0 lines of C or Objective-C; one line declares macOS's
`timingsafe_bcmp`. Beside them the 702 lines of Python in `trial.py`, for this trial only.

It took an agent about an hour, 20 minutes of it waiting so that other trials could measure.
