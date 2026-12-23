# Trial: HTTPS through Apple's URLSession

**Verdict: yes.** Blood 0.0.19, as released, can make Clawban's HTTPS requests through Apple's networking, streaming,
cancelling and errors included. It takes one Objective-C file behind a C interface.

| Part | Answer |
|---|---|
| HTTPS requests, streaming, limits, cancelling, errors | **Yes**, through URLSession |
| T3 Code's WebSocket | **Yes** for the transport, through `URLSessionWebSocketTask`. T3's own messages weren't part of this trial |
| Downloads that can't reach this machine or its network | **Yes, but not through URLSession**, which would lose the protection. It is kept with Network.framework |
| Tokens kept out of logs and errors | **Yes**, though Blood doesn't seal a secret as Rust does (see Gaps) |

## Run it

```sh
export PATH="$HOME/.blood/bin:$PATH"
cd blood/spikes/https
blood check && blood lint && blood test && blood test --asan && blood test --ubsan && blood test --tsan && blood build
blood build -o https-cases && ./https-cases    # every case, one entry each; about 15 seconds
```

Needs the Xcode Command Line Tools, which Blood needs too: the test server is `/usr/bin/python3` and
`/usr/bin/openssl`. The tests stay on this machine. Only the program goes outside, to `https://example.com/`.

## How it is built

- `client/native/https.m` drives URLSession and Network.framework. An exchange is a number, so no pointer reaches Blood.
- C never calls Blood. Events wait in a queue, and a pipe tells Blood's own poller that there is one. Cancelling a
  Blood scope (`with_timeout`, `race`) therefore cancels the request at once. Blocking in C instead would hold one of
  Blood's worker threads for each request: 20 such calls of 200 ms took 411 ms on 12 cores.
- `client/native.blood` is the only file that talks to C. It needs no `Ptr` and no `std.Unsafe`.
- `Https`, `Sockets`, `Names` and `Native` are services, so a test can replace each one. `testkit/fake.blood` does.
- The normal client has no code for trusting another certificate. The test kit compiles the same file a second time, as
  `cwt_*`, with that code in it. `nm https-get` (the normal client alone) shows none of it.
- The test build trusts one CA, by its SHA-256, and still checks dates and names. So each bad certificate has one fault.
- Linking the test kit locks both clients to this machine, `example.com` and `.invalid`, redirects included.

## Cases

"Case" is the start of the name `./https-cases` prints. The test is the one in `cases_tests.blood`
(`blood test -k 'NAME'`). All passed, plain and under `--asan`, `--ubsan` and `--tsan`.

| Step | Case | Result | Test |
|---|---|---|---|
| 5 | GET JSON, POST JSON | works | requests |
| 5 | headers | ours arrive; name, macOS version and languages, which URLSession adds by itself, don't | requests |
| 5 | a header with a line break or a NUL | refused | requests |
| 5 | HTTP 401 and 500 with a body | the body arrives | requests |
| 5 | 20 requests at once | all 20 at the server together | requests |
| 5 | a stream, piece by piece | 5 pieces, 125 ms apart | streams |
| 5 | a short `text/plain` stream | **held back until 512 bytes or the end** (see Gaps) | streams |
| 5 | a slow reader, 100 MB | the server is held up after 1 to 3 MB, then all of it arrives | streams |
| 5 | over the size limit, announced or not; exactly at it | refused, refused, allowed | streams |
| 5 | a timeout, server silent or still sending | within 10 ms of the limit | streams |
| 5 | cancelled before the first byte | at once; the server saw it go | cancelling |
| 5 | cancelled half way through a stream | nothing but "cancelled" afterwards | cancelling |
| 5 | the server hangs up: no answer, on a POST, half way | an error each time; the POST is sent once | servers that fail |
| 5 | no such name; nobody listens | two different errors | servers that fail |
| 5 | a redirect, handed back | works | redirects |
| 5 | a redirect followed, same host or another | arrives without `Authorization` | redirects |
| 5 | a redirect away from https; too many | refused | redirects |
| 6 | expired, wrong name, untrusted, by the test client | refused, each for its own reason | certificates |
| 6 | the same three, by the normal client | refused | the normal client |
| 6 | `https://example.com/` by the normal client | HTTP 200 | program only |
| 7 | WebSocket: token, messages, ping | works, plain to 127.0.0.1 and over TLS | WebSockets |
| 7 | WebSocket: token refused | reported as HTTP 401 | WebSockets |
| 7 | WebSocket: too large, closed, vanished | three different endings | WebSockets |
| 7 | WebSocket: cancelled while waiting, connected again | works; the server saw it go | WebSockets |
| 8 | a name that changes to 127.0.0.1 after the check | looked up once, never followed | guarded downloads |
| 8 | a private address among public ones | refused, six kinds | guarded downloads |
| 8 | connected to a number: is the name still checked? | yes; wrong name, expired and untrusted refused | guarded downloads |
| 8 | redirects, limits, wrong type, this machine in five spellings | as `guarded.rs` does | guarded downloads |
| 8 | `https://example.com/`, really looked up | a page | program only |
| 9 | 1,000 requests, 750 cancelled at random | none left over; memory grew by 128 to 384 KB in five runs; nothing after a cancel | a thousand requests |

**Step 8.** URLSession looks a name up itself and has no public way to be given the address. A check made beforehand can
be answered differently a moment later, so with URLSession the protection in `guarded.rs` **would be lost**. It is kept
here: one lookup, every address checked against the same table, then a Network.framework connection to that number with
the original name for TLS. The native side refuses anything that isn't a number. The price is our own HTTP/1.1 reader,
`client/http1.blood`, 177 lines for one GET per connection.

**Step 9.** Apple does call after a cancel, about once per cancelled request. The native side drops those calls, and
Blood never sees one. `leaks --atExit -- ./https-cases` found 0 leaks.

**Step 10.** A test that had to fail was reported as failing (`passed=0 failed=1`, exit 1, with both texts) and then
removed. The sanitizers do reach the Objective-C: a use after free, an overflow and a data race planted in `https.m` were
each reported, then taken out. `--tsan` never showed the false report of issue 407 here.

**Tokens.** The made-up token is in none of the program's output, nor in the 192,820 lines macOS logged for it at debug
level. `dbg` and a failed `assert` print `[redacted]`.

## Gaps

1. **URLSession repeats a GET by itself.** When the server hung up without an answer, one GET arrived 3 times on a fresh
   client and 9 times with idle connections open. The POST arrived once. I found no public setting for it. *Way
   around:* use GET only where a repeat is harmless; a guarded download is sent once.
2. **`text/plain` streams are held back** until 512 bytes, because Apple guesses the type. JSON and event streams aren't.
   *Way around:* none needed for the services Clawban uses if they stream those types; not checked with them.
3. **A secret isn't sealed.** Code in any package can read a `priv` field, so `secret.text` compiles and an `assert` on it
   prints the token. Blood's language guide says so. *Way around:* a check in CI that only `https.blood` says `.text` of
   a `Secret`.
4. **The normal client can't tell a wrong name from an untrusted issuer**; Apple gives both the same code. Both are
   refused. *Way around:* ask the certificate check for its reason, some 15 more lines of Objective-C.
5. Two headers of the same name arrive joined with a comma, so several `Set-Cookie` can't be told apart.
6. A lookup that is cancelled finishes by itself in the background, as `getaddrinfo` can't be stopped.

## Not tried

- Real GitHub, Linear, Grafana or T3 Code; T3's messages and its reconnect waits; proxies; storing tokens (all out of scope).
- A certificate macOS trusts but that has expired or has the wrong name, by the normal client. That needs a changed keychain.
- Sleep and wake, changing networks, HTTP/3, IPv6 connections, Intel Macs, iPhone.
- C calling into Blood. Nothing here needed it.
- A signed app. The program did pass every case from inside an unsigned app bundle, where Apple's transport rules apply.

## Size and time

| | Lines |
|---|---|
| Client in Blood (`client/*.blood`, without tests) | 892 |
| Client in Objective-C (`https.m`, `https.h`) | 878 |
| Test kit (227 Blood, 13 Objective-C, 374 Python) | 614 |
| Cases, their program, tests and manifests | 1,156 |

About half an hour of an AI agent's time, from reading the brief to the pull request, waits for another build included.

## Drafts for the Blood repository (not filed)

**1. `view_escapes` on a cloned result, and the hint is to clone.** The result of a function that may return its argument
stays tied to a slice of a parameter even after `.clone()`. Cloning the slice into a local first works.

```blood
pub fn lowered(line: str, end: u64) -> str {
    std.text.ascii_lower_str(line[0..end]).clone()   // rejected view_escapes: "borrows `line` here"
}
```

**2. A generic callback's failure can't be caught.** `body(1)?` alone passes `blood check`; inside `try` it is refused as
`unsupported closure`, with a hint about storing closures, which this doesn't do. `defer` was enough here.

```blood
pub fn with_thing<E>(body: u64 -> () fails E) fails { E } {
    let result: Result<(), E> = try { .Ok(body(1)?) } catch { e => .Err(e) }
    if move result is .Err(error) { fail error }
}
```
