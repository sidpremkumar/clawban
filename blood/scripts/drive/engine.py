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


# A case with the line "engine full" has a board with cards and missions, any other an empty one.
FULL = os.path.join(HOME, "missions.json")
MISSIONS = json.load(open(FULL)) if os.path.exists(FULL) else {}


def moving(colours, side=16):
    """A GIF of a picture in each colour, half a second each."""
    out = b"GIF89a" + bytes([side, 0, side, 0, 0x91, 0, 0]) + b"".join(bytes.fromhex(c) for c in (colours + ["000000"] * 4)[:4]) + b"\x21\xff\x0bNETSCAPE2.0\x03\x01\0\0\0"
    for i in range(len(colours)):
        # Codes of 3 bits, with a new table (4) after two pixels, so that they never get longer. 5 is the end.
        codes = [4, i, i] * (side * side // 2) + [5]
        bits = sum(code << 3 * at for at, code in enumerate(codes)).to_bytes(len(codes) * 3 // 8 + 1, "little")
        blocks = b"".join(bytes([len(bits[at:at + 255])]) + bits[at:at + 255] for at in range(0, len(bits), 255))
        out += b"\x21\xf9\x04\0\x32\0\0\0\x2c\0\0\0\0" + bytes([side, 0, side, 0, 0, 2]) + blocks + b"\0"
    return out + b";"


if MISSIONS:
    os.makedirs(os.path.join(HOME, "icons"), exist_ok=True)
    with open(os.path.join(HOME, "icons", "lamp.gif"), "wb") as lamp: lamp.write(moving(["d03030", "3050d0"]))


def column_id(n): return f"00000000-0000-4000-8000-0000000000C{n}"
def card_id(n): return f"00000000-0000-4000-8000-0000000000{n:02X}"
def ago(minutes): return time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime(time.time() - minutes * 60))


# A case with the line "engine pulls" has a review board and pull requests. `{"ago": 5}` in that file is five minutes before now.
PULLS = os.path.join(HOME, "pulls.json")
def dated(what): return ago(what["ago"]) if "ago" in what else what
pulls = json.load(open(PULLS), object_hook=dated) if os.path.exists(PULLS) else {}
if pulls: talks["review-37"] = [entry(by, text) for by, text in pulls["talk"]]
# How often the list was read, and whether GitHub answers. The first press on Refresh finds that it doesn't, and the next one that it does.
reads, away = [0], [False]
DOWN = "GitHub can't be reached. Clawban tries again by itself."


COLUMNS = [("To Do", "todo", {}), ("Doing", "inProgress", {}), ("Review", "review", {}), ("Done", "done", {})]
ROPES = "00000000-0000-4000-8000-000000000002"
PULL = {"checks": "passing", "number": 12, "state": "open", "review": "none", "title": "Count the ropes", "url": "https://example.com/harbour/pull/12"}
CARDS = [
    (0, "Splice the long ones", {"mission": ROPES, "priority": 2, "labels": ["ropes"]}), (0, "Label the hooks", {"mission": ROPES, "priority": 3}),
    (0, "Order white paint for the crane and for both of the small sheds behind it", {"due": ago(60 * 30), "labels": ["paint", "harbour"], "priority": 1}),
    (0, "Oil the gate", {"due": ago(-60 * 24)}), (0, "Grease the winch", {}), (0, "Read the tide tables", {}), (0, "Fix the third ladder", {}), (0, "Hang a new bell", {}),
    (0, "Paint the bench", {}), (0, "Mend the net", {}), (0, "Rake the slip", {}),
    (1, "Rotate the lamps", {"agent": "running", "agent_since": ago(12), "thread": "agent-1", "can_chat": True, "runtime": "t3", "says": "Turning the lamp at berth 4", "branch": "lamps"}),
    (1, "Moor the ferry", {"agent": "waiting", "agent_since": ago(50), "thread": "agent-2", "can_chat": True, "runtime": "t3", "needs": "answer", "waiting_since": ago(8), "says": "Which of the two bollards?"}),
    (2, "Count the ropes", {"mission": ROPES, "agent": "completed", "agent_since": ago(300), "thread": "agent-3", "can_chat": True, "runtime": "t3", "needs": "review", "pulls": [PULL], "to_review": True}),
    (3, "Sweep the pier", {}), (3, "Weed the path", {"mission": ROPES}),
]
# The cards of the stages in missions.json. drive_tests.blood compares them.
STAGES = {"Count the ropes": 30, "Splice the long ones": 31, "Label the hooks": 32}
cards = [{"board": board_id(1), "column": column_id(c), "id": card_id(STAGES.get(title, 40 + i)), "order": i + 1, "title": title, **more} for i, (c, title, more) in enumerate(CARDS if MISSIONS else [])]


def moved(what):
    """Whether a command did something to the cards."""
    if "Together" in what: return any([moved(one) for one in what["Together"]])
    if "Move" in what:
        go = what["Move"]
        one = next(c for c in cards if c["id"] == go["card"])
        cards.remove(one)
        one["column"] = go["column"]
        cards.insert(next((i for i, c in enumerate(cards) if c["id"] == go.get("before")), len(cards)), one)
        for i, c in enumerate(cards): c["order"] = i + 1
        return True
    if "Add" in what:
        for one in what["Add"]["cards"]: cards.append({"board": board_id(1), "column": one.get("column") or column_id(0), "id": card_id(60 + len(cards)), "order": len(cards) + 1, "title": one["title"]})
        return True
    return False


def pull_page(read):
    """What a case about pull requests reads besides the boards."""
    if read == "Boards": return page(read, [{"id": pulls["board"]["id"], "name": pulls["board"]["name"], "symbol": "eye", "review": pulls["board"]["review"]["preset"]}])
    if read == "AllPulls":
        reads[0] += 1
        # So that there is a picture of the wait.
        if reads[0] == 1: time.sleep(pulls["wait"])
        return of("AllPulls", {**pulls["all"], "trouble": DOWN if away[0] else None})
    if read == "Settings": return of("Settings", {"settings": pulls["settings"]})
    if "Board" in read and read["Board"] == pulls["board"]["id"]: return of("Board", {"board": pulls["board"], "cards": []})
    if "Pulls" in read:
        repo = pulls["all"]["repos"][0]
        return of("Pulls", {"rest": [{**row, "group": repo["repo"]} for row in repo["pulls"]], "trouble": DOWN if away[0] else None})
    if "Pull" in read: return next((of("Pull", one) for one in pulls["pages"] if one["pull"]["url"] == read["Pull"]), None)
    if "Sources" in read and "Reviewers" in read["Sources"]: return of("Named", pulls["people"])
    if "Sources" in read and "PullLabels" in read["Sources"]: return of("Named", pulls["labels"])
    return page(read)


def page(read, more=()):
    if read == "Boards":
        return of("Boards", {"boards": [{"id": board_id(n), "name": name, "symbol": "tray", "open": n, **({"icon": {"image": {"fileName": "lamp.gif"}}} if MISSIONS and n == 2 else {})} for name, n in BOARDS] + list(more)})
    if "Board" in read:
        for name, n in BOARDS:
            if read["Board"] == board_id(n):
                captain = {"startedAt": "2026-03-01T09:00:00Z", "threadID": f"captain-{n}"}
                return of("Board", {"board": {"id": board_id(n), "name": name, "createdAt": "2026-03-01T09:00:00Z", "sortOrder": n, "columns": [{"id": column_id(i), "name": c, "role": role, **more} for i, (c, role, more) in enumerate(COLUMNS)] if MISSIONS and n == 1 else [], "captain": captain}, "cards": cards if n == 1 else []})
    if "Chat" in read and read["Chat"]["thread"] in talks:
        what = read["Chat"]
        items = talks[what["thread"]]
        if what.get("before"):
            items = items[:[i["id"] for i in items].index(what["before"])]
        thread = {"id": what["thread"], "runtime": "t3", "status": "idle", "title": "Captain" if what["thread"].startswith("captain") else "Review"}
        return of("Chat", {"items": items[-what["most"]:], "more": len(items) > what["most"], "thread": thread})
    if "Inbox" in read: return of("Inbox", [])
    if "Missions" in read: return of("Missions", MISSIONS if read["Missions"] == board_id(1) else {})
    if read == "Connections": return of("Connections", {"rows": []})
    if read == "Before": return of("Own", of("Before", {}))
    # The menu has Dark and Light only for a theme with both.
    if read == "Settings": return of("Settings", {"settings": {"appearance": {"theme": "t3-default", "mode": "system"}}})
    return of("Bridge", []) if read == "Bridge" else None


def says(thread, by, text):
    with news:
        talks[thread].append(entry(by, text))
        events.append(of("Changed", of("Chat", thread)))
        news.notify_all()


def answer(call, gone):
    if "Read" in call:
        found = pull_page(call["Read"]) if pulls else page(call["Read"])
        return of("Page", found) if found else of("Refused", {"why": "The made-up engine doesn't have " + json.dumps(call["Read"])[:200]})
    if "News" in call:
        what, until = call["News"], time.monotonic() + call["News"]["wait_ms"] / 1000
        with news:
            missed = what["engine"] != NAME
            while not missed and len(events) <= what["after"] and time.monotonic() < until and not gone():
                alone[0] = time.monotonic()
                news.wait(0.5)
            return of("News", {"engine": NAME, "last": len(events), "missed": missed, "events": [] if missed else events[what["after"]:]})
    if "Act" in call:
        command, change = call["Act"]["command"], call["Act"]["change"]
        sent = command.get("Agent", {})
        # The same change once more gets its answer, and does nothing.
        if change in seen: return DID
        seen.add(change)
        if "Reread" in command.get("App", {}): away[0] = not away[0]
        on_pull = command.get("Pull", {}).get("Act", {}).get("act", {})
        if "Run" in on_pull: return of("Did", {"made": [], "notes": ["Staged at https://stage.example.com/37"]})
        # GitHub takes nothing here, so what a page says then can be seen.
        if on_pull: return of("Refused", {"why": "GitHub didn't take it: your sign-in may only read acme/garden."})
        with news:
            if "Card" in command and moved(command["Card"]):
                events.append(of("Changed", of("Board", board_id(1))))
                news.notify_all()
        if "Send" in sent:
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
