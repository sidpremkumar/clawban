#!/usr/bin/env python3
"""The engine in a case with a line "engine": play.sh puts it beside the app as its `clawban-engine`. It has two made-up boards with a captain
each. What the user sends is in the chat at once, and the captain answers. It saves nothing, asks nobody, and ends with its app or ten seconds
after it. `mac/drive_tests.blood` holds it to the words that the app speaks."""
import json, os, socket, socketserver, threading, time

HOME = os.environ["CLAWBAN_HOME"]
PATH = os.path.join(HOME, "engine.sock")
BUILD, NAME = "dev", "made-up"
CODE = "```sh\nharbour check --lamp 9\nharbour light --berth 9\n```"
LAST = f"The pier is ready. See the [harbour notes](https://example.com/notes) first.\n\nThen comes the lamp.\n\n{CODE}\n\nOnly the lamp at berth 9 is left."
BOARDS = [("Harbour", 1), ("Garden", 2)]
news, seen, talks, alone = threading.Condition(), set(), {}, [time.monotonic()]
events = []


def of(name, value): return {name: {"0": value}}  # As Blood writes a case with one value and no name for it.


def plain(what):
    if isinstance(what, dict): return plain(what["0"]) if list(what) == ["0"] else {k: plain(v) for k, v in what.items()}
    return [plain(w) for w in what] if isinstance(what, list) else what


DID = of("Did", {"made": [], "notes": []})
def board_id(n): return f"00000000-0000-4000-8000-0000000000B{n}"
def entry(by, text): return {"id": f"m{time.monotonic_ns()}", "by": by, "text": text}


for name, n in BOARDS:
    talk = talks[f"captain-{n}"] = []
    for i in range(1, 31):
        talk.append(entry("user", f"How far is berth {i} of the {name}?"))
        talk.append(entry("agent", f"Berth {i} has new boards, and **{i} of 30** ropes are mended.\n\n- the ladder is painted\n- the ring holds"))
    talk.append(entry("agent", LAST))


def page(read):
    if read == "Boards":
        return of("Boards", {"boards": [{"id": board_id(n), "name": name, "symbol": "tray", "open": n} for name, n in BOARDS]})
    if "Board" in read:
        for name, n in BOARDS:
            if read["Board"] == board_id(n):
                captain = {"startedAt": "2026-03-01T09:00:00Z", "threadID": f"captain-{n}"}
                return of("Board", {"board": {"id": board_id(n), "name": name, "createdAt": "2026-03-01T09:00:00Z", "sortOrder": n, "columns": [], "captain": captain}})
    if "Chat" in read and read["Chat"]["thread"] in talks:
        what = read["Chat"]
        items = talks[what["thread"]]
        if what.get("before"):
            items = items[:[i["id"] for i in items].index(what["before"])]
        thread = {"id": what["thread"], "runtime": "t3", "status": "idle", "title": "Captain"}
        return of("Chat", {"items": items[-what["most"]:], "more": len(items) > what["most"], "thread": thread})
    if "Inbox" in read: return of("Inbox", [])
    if "Missions" in read: return of("Missions", {})
    if read == "Connections": return of("Connections", {"rows": []})
    if read == "Settings": return of("Settings", {"settings": {}})
    return of("Bridge", []) if read == "Bridge" else None


def says(thread, by, text):
    with news:
        talks[thread].append(entry(by, text))
        events.append(of("Changed", of("Chat", thread)))
        news.notify_all()


def answer(call, gone):
    if "Read" in call:
        found = page(call["Read"])
        return of("Page", found) if found else of("Refused", {"why": "The made-up engine doesn't have that."})
    if "News" in call:
        what, until = call["News"], time.monotonic() + call["News"]["wait_ms"] / 1000
        with news:
            missed = what["engine"] != NAME
            while not missed and len(events) <= what["after"] and time.monotonic() < until and not gone():
                alone[0] = time.monotonic()
                news.wait(0.5)
            return of("News", {"engine": NAME, "last": len(events), "missed": missed, "events": [] if missed else events[what["after"]:]})
    if "Act" in call:
        sent = call["Act"]["command"].get("Agent", {})
        # The same change once more gets its answer, and does nothing.
        if "Send" in sent and call["Act"]["change"] not in seen:
            seen.add(call["Act"]["change"])
            thread, text = sent["Send"]["thread"], sent["Send"]["text"]
            says(thread, "user", text)
            threading.Timer(1, says, (thread, "agent", f"I read {len(text.split())} words.")).start()
    return DID


def is_ours():
    """The next play of a case begins with a new folder and an engine of its own."""
    try: return os.stat(PATH).st_ino == mine
    except FileNotFoundError: return False


class Caller(socketserver.StreamRequestHandler):
    def say(self, reply): self.wfile.write(json.dumps({"v": 1, "reply": reply}).encode() + b"\n")

    def gone(self):
        try: return self.request.recv(1, socket.MSG_PEEK | socket.MSG_DONTWAIT) == b""
        except BlockingIOError: return False

    def handle(self):
        alone[0] = time.monotonic()
        self.say({"Hello": {"build": BUILD, "engine": NAME}})
        for line in self.rfile:
            call = plain(json.loads(line)["call"])
            if call == "Quit":
                if is_ours(): os.unlink(PATH)
                self.say(DID)
                os._exit(0)
            self.say({"Hello": {"build": BUILD, "engine": NAME}} if "Hello" in call else answer(call, self.gone))


class Engine(socketserver.ThreadingUnixStreamServer):
    daemon_threads = True

    def handle_error(self, request, address): pass  # An app that died hangs up in the middle of a line.

    def service_actions(self):
        if not is_ours(): os._exit(0)
        if time.monotonic() - alone[0] > 10:
            os.unlink(PATH)
            os._exit(0)


if "/Library/" in HOME:
    raise SystemExit("not in an app's own folder")
if os.path.exists(PATH):
    os.unlink(PATH)
server = Engine(PATH, Caller)
mine = os.stat(PATH).st_ino
server.serve_forever()
