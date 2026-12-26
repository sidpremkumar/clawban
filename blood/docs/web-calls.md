# Every call the app makes over a network

For the `web` card of step 5: what Clawban calls today, read from `rust/` on `main` at 55b6b8fd, and what Apple's networking
gives for it. Addresses of the user's own servers are only described.

**In short: one socket, ten plain calls, one guarded download, and no HTTP answer that has to be read piece by piece.**

| Who | Call | Address | Kind | Limits | Apple gives |
| --- | --- | --- | --- | --- | --- |
| T3 Code | `GET` | `http://127.0.0.1:<port>/api/auth/session` | plain | 5 s | all of it |
| T3 Code | `Request`, `Ack`, `Ping` as JSON text | `ws://127.0.0.1:<port>/ws?orchestrationProtocol=2` | **socket** | 5 s to connect, 15 s for a call; asks after 10 s of silence, gives up after 30 s, connects again after 1 to 30 s | the socket and the token's header; the times, `Ack` and connecting again are `t3`'s |
| Linear, with a key | `POST` GraphQL | `https://api.linear.app/graphql` | plain | 30 s | all of it |
| Linear, signed in | `POST` JSON-RPC | `https://mcp.linear.app/mcp` | plain; the answer is JSON or an event stream, **read whole** | 60 s | all but taking the `data:` lines out |
| Linear's sign-in | `POST` | `https://mcp.linear.app/register`, `/token` | plain | 30 s | all of it |
| Linear's sign-in | the browser comes back | `http://127.0.0.1:<port>/callback` | **we listen**, up to 5 minutes | 16 KB, 16 callers | nothing. **Open: the `linear` card's**, with `std.net`: only on 127.0.0.1, one answer, a time limit |
| Grafana | `GET` | `<the user's address>/api/org`, `/api/datasources` | plain | 30 s | all but plain `http://` to a full name, see below |
| Grafana | `POST` JSON | `<the user's address>/api/ds/query` | plain | 30 s | the same |
| A board's icon | `GET` | any `https://` address | **guarded** | 15 s, 5 MB, no redirect, only pictures | **not usable**: URLSession looks the name up itself |
| Pictures in a pull request | `GET` | any `https://` address, in practice GitHub's | **guarded** | 30 s, 20 MB, 5 redirects, each checked, only pictures. **Written (`pr_image`), but nothing in the app calls it today** | the same |
| Updates | `GET` | the build's stable or beta feed, then the archive it names | plain, and one download | every 30 minutes; **both are redirected**, to GitHub's file host | all of it, a download to a file with its progress too |

Unless the table says otherwise an answer of a plain call may have 32 MB, and a redirect isn't followed.

## What isn't a call of ours

- **GitHub** goes only through the program `gh`, and its token never comes near Clawban.
- **Git and Clove** are programs too.
- **Rex** has a socket file and its own command, not the network.
- **Canvases** stay offline in Blood; that is 2e's and not `web`'s.
- **The MCP server** listens on `127.0.0.1`. That is step 7's own code and not `web`'s.
- **The MCP bridge** asks the server on `127.0.0.1` (`/health` 2 s, `/tools` 15 s, `/call` 280 s, up to 64 MB) with a small client
  of its own over `std.sys.Net`, as in the MCP trial. So that small program needs neither `web` nor URLSession.
- The links people click open in their browser.

## What `web` can leave out

The [HTTPS trial](go-no-go.md#https) proved more than the app needs:

- **No streaming over HTTP.** No caller reads an answer piece by piece, so `web` needs no stream, and none of holding up a
  fast server for a slow reader. `outside.Web.ask` gives the whole answer. Cancelling stays: a screen that closes, or a time
  that is up, ends a call.
- **No redirects for most calls.** Only the updater's need them, `https` to `https` and with no token along, and the guarded
  client's, which checks each.
- **Sockets only to `127.0.0.1`**, without TLS.

What it can't leave out: the size limit while reading, cancelling, no proxy from the environment,
errors that never name the address or the token, and the guarded client with its own reader of HTTP/1.1.

## What `outside.Web` lacks for this

`ask` has one kind of request. Before `web` is built, a request has to be able to say two things more, so that nobody goes
round `outside`:

- **that it is guarded**, with the kind of content it takes: for board icons;
- **how many redirects it may follow**, none unless it says so: for the updater, if it uses `web`.

## Decided, and still open

- **Grafana behind `http://`** is decided in `PLAN.md`: as in the Rust app for this Mac and the local network, with a warning in
  Settings for a full name. `Request.user_typed` carries it. A full name also needs `NSAllowsArbitraryLoads` in the bundle.
- **Open: the updater** has its own card in step 10. Whether it uses `web`, or Sparkle for all of it, is decided there.
