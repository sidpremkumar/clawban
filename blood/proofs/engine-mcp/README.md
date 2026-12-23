# Proof: the engine and the MCP server as two processes

**It works.** The engine alone owns the boards, a second process answers agents, slow calls hold up nobody, and either process can
be killed at any moment without a change being lost or made twice. No native code, no patch.

Tried on 2026-12-22 with Blood 0.0.19 on an Apple M3 Pro with macOS 26.5. **Its speed, memory and rest
are still to be measured**, with all the other benchmarks at the end (steps 11 and 12); see [Still to measure](#still-to-measure).

## The design, written before the code and corrected after it

**Who owns the boards?** The engine, only it. It holds the folder's lock and is the only one that reads or writes
`workspace.json`. The server has no board in memory and never opens the file. It checks what an agent asks, puts the
answer into words, and asks the engine for a few small things: the boards, one change, a wait. So the code that agents'
input goes through is in the process that may end.

**How do they talk?** Over a Unix socket, `engine.sock` in the data folder, with one connection for each call: a line of
JSON there, a line back. Closing it takes the call back. One more connection stays open for as long as the server lives,
so each side learns at once when the other is gone.

| | Unix socket | Pipes |
| --- | --- | --- |
| The engine ends | The server keeps its callers, connects to the next engine and asks again | A pipe can't be joined again: the server and every waiting call end too |
| Many calls at once | A connection each; the system keeps them apart, and closing one cancels one | One stream: needs numbers for calls, a cancel message, and a rule against one large answer holding up the rest |
| Who may connect | Anyone who can reach the file, so it needs a check | Only the child: nothing to check |

The socket, because of its first two rows. The check: the folder is 0700, and the engine asks the system for the account
at the other end (`getpeereid`) and hangs up on any but its own. Agents never get there: they use HTTP on 127.0.0.1 with
the run's token.

**What does a caller get when an end is gone?**

- *The server ends:* the connection breaks, and the bridge says that the answer is lost. The engine starts another server,
  with a new port and token in `mcp.json`, and the bridge finds it at the next call.
- *The engine ends:* the server keeps the caller for 5 seconds and asks the next engine again. Without one, or when a
  second engine ends on the same call, the caller gets an error that says so. Whoever started the engine starts the next.
- *A change is made once.* Each has an id, `change_id`, from the caller or else from the server. The engine saves the id in
  `workspace.json` in the same write as the change, and answers after that write. An id it knows isn't acted on again.

Neither process has a way to end in good order. A quit is a kill, so there is one way back from both, and it is the one tested
below. A server without an engine ends after 10 seconds; one that is younger is taken over by the next engine.

## Run it

```sh
export PATH="$HOME/.blood/bin:$PATH"   # blood --version: 0.0.19
blood check && blood test && blood test --asan && blood test --ubsan
./proof.sh             # every case, about a minute after the builds
python3 proof.py kills # one case, once the programs are built
```

Each case has its own temporary folder with made-up boards, and the system picks the port. `proof.sh` also builds the MCP
trial's bridge, from a copy. With `CLAWBAN_FAULTS` set, a file called `trap-…` in the folder makes a process read past the end
of a list at that place, once.

## What was seen

[proof/session.txt](proof/session.txt) has the whole run, [proof/session.png](proof/session.png) a part of it. The run was on a busy Mac,
so what its `quick`, `extra` and `idle` cases say about time, CPU and memory doesn't count.

| Question | Seen |
| --- | --- |
| Quick calls while three slow ones wait | They are answered while the slow ones wait on. How fast is still to be measured |
| Cancelling | A caller that hangs up ends its wait in the engine too; the two others wait on |
| Too many at once | With 64 calls waiting, the 65th is told to try later, and quick calls work again once one is gone |
| The server traps with a change saved and unanswered | Both agents hear "Lost Clawban", another server answers 0.16 s later, and the same `change_id` gives "Added before, not again" |
| The engine traps before the save, and after it | Started again, it gets the same call from the server: "Added", and "Added before, not again". The note is there once. A waiting call and the server live on |
| A server says hello and is gone before the engine reads it | The engine notices and starts another |
| The engine ends after the server reached it and before it was asked | The server asks the next one again (unit test) |
| No engine comes back | The caller hears so after 5.0 s, the server ends after 10.1 s |
| 40 kills at random moments, three agents adding notes: 20 of the engine, 10 of the server, 10 of both | 675 notes, each there once; the rest of the file as it was after each kill. 9 kills left an unfinished file; 30 retries were of notes already saved |
| Who may connect | No token or a wrong one 401, a web page's `Origin` or another `Host` 403, a second engine and a second server turned away, a folder that others can read or that is another account's refused, another account's process refused (unit test) |

In all of these the script starts the engine again, as the app would.

## Still to measure

| Case | What it gives |
| --- | --- |
| `quick` | The time of a quick call, alone and while three slow ones wait |
| `extra` | The time of the extra step from the server to the engine, and of a change, which waits for the disk |
| `idle` | Both programs' memory at the start and after 1,000 calls, the CPU those took, and CPU and wake-ups in 20 s of rest |

1. Build first, with `./proof.sh`, and start only when `../../scripts/facts.py busy measurement` finds nothing. Build nothing
   and open no window during the measurement.
2. Take three rounds of `python3 proof.py quick`, `extra` and `idle`, one case at a time: about 75 seconds, up to 2.5 minutes
   with repeats.
3. For each case, note the load average and how much CPU everything except the proof's own programs used meanwhile. That is
   the whole Mac's busy time less that of `proof.py` and its children, over the case's time.
4. At **200% of one core or more** the case is spoiled. Repeat it once. Spoiled twice, it is reported as spoiled and its
   figures stay out of this file. The limit was set before the first figure and isn't moved afterwards.

## What the build should take from this

- **The bridge should make the `change_id`.** The server makes one when it is missing, which is enough when the engine ends.
  When the server ends, only an id that the agent or the bridge knows helps. With one, the bridge could also ask again by
  itself instead of saying "Lost Clawban".
- **One bridge does one thing at a time**, as the Rust one does: while it waits for a slow call it reads nothing, so the
  same agent's other calls wait, and MCP's `notifications/cancelled` isn't read. Here a call is cancelled when its HTTP
  connection closes, which the bridge does only by ending. Two agents have two bridges and don't notice each other.
- **Digits have to be checked before `std.num.parse_u64`** (steps 5 and 7), because it takes a sign: `+5` is 5. `request.blood` does
  so for `Content-Length`. The MCP trial's bridge doesn't, for the status and `Content-Length` in `src/bridge/client.blood`, so
  the HTTP reader that both ends will share must not be taken from there as it is.
- **What compares the token is macOS's `timingsafe_bcmp`**, through `ffi` and without C of our own, as in the MCP trial. Nothing
  written in Blood should protect the user where the system's code can.
- **A failed send has to reach whoever keeps the connection.** Here it once closed the connection without a word, and the engine
  kept a dead server for ever. Now each connection that ends, other than by its owner's own `drop`, gives a `Gone`.
- **A save holds up the engine.** It is on the engine's one thread and waits for the disk, so quick calls wait
  behind it. The real engine should save on another thread, and still answer only after the save.
- **A call that ends the engine is tried on one more engine, then given up**, so that one bad call can't end engine after engine.
- **An engine that hangs isn't noticed**, only one that ends. The same goes for the server.
- **An app update can meet the old server** for up to 10 seconds. The first line between the two should carry a version.
- **A socket's path has at most 103 bytes** on macOS. The usual folder is far below that; a deep `CLAWBAN_HOME` isn't, and
  the engine then says "File name too long" and ends.
- **The last 200 changes are remembered.** An older one that is asked for again would be made again.
- **`std.sys.AtomicFile.commit_durable_staged`** says whether a save failed before or after the rename, which decides whether
  the change was made. Its leftovers have `.blood-tmp-` in their names, which the Rust app doesn't clear.

## Not tried

- A second account on the Mac. The check is tested with a real socket and another owner's number; that the system reports a
  stranger's number is taken from its manual. A program of the same account gets in, as it can read the boards anyway.
- Pulling the plug, a full disk, sleep, another Mac or macOS version, a day's running.
- The other 52 tools, the rules on which agent may do what, and the marks around outside text.

## Size

As `blood/scripts/facts.py lines` counts, comments and blank lines included: 902 lines of product, all Blood, and 561 of tests, of
which 133 are Blood and 428 `proof.py` and `proof.sh`. Without comments and blank lines the product is 721 lines, 21 over the 700
this card had; about ten are only there to trap on request. No native code of our own. Both packages declare the system's
`lstat`, because Blood's `Stat` has no owner, and the server its `timingsafe_bcmp`.
