#!/usr/bin/env python3
"""The engine in a case with a line "engine": play.sh puts it beside the app as its `clawban-engine`. It has two made-up boards with a captain
each. What the user sends is in the chat at once, and the captain answers. It saves nothing, asks nobody, and ends with its app or ten seconds
after it. `mac/drive_tests.blood` holds it to the words that the app speaks."""
import calendar, http.server, json, os, re, socket, socketserver, sys, threading, time, zlib
sys.dont_write_bytecode = True
import remembered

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
# There while T3 Code doesn't run, in a case with the line "engine closed".
CLOSED = os.path.join(HOME, "t3-closed")
# A case with the line "graph" seeds a rich multi-tier topology (Captain -> Minion/Mission Mate -> Workers -> child T3 thread) plus unlinked T3 threads and a calm idle board.
GRAPH = os.path.exists(os.path.join(HOME, "graph"))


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


def still(width, height, paint):
    """A PNG of made-up pixels: `paint(x, y)` gives each one's red, green and blue."""
    rows = b"".join(b"\0" + bytes(c for x in range(width) for c in paint(x, y)) for y in range(height))
    def chunk(kind, data): return len(data).to_bytes(4, "big") + kind + data + zlib.crc32(kind + data).to_bytes(4, "big")
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", width.to_bytes(4, "big") + height.to_bytes(4, "big") + bytes([8, 2, 0, 0, 0])) + chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b"")


# The photos of "Grease the winch" in such a case: a sunset over the water, and a sketch of where the cable runs.
PHOTOS = [
    ("winch-1.png", "Winch at dusk.png", lambda x, y: (min(255, 120 + y // 2), 70 + y // 4, 110 - y // 4) if y < 150 else (20, 40 + x % 40, 90 + (x + y) % 60)),
    ("winch-2.png", "Cable route.png", lambda x, y: (40, 40, 48) if abs(y - 60 - x // 3) < 3 or abs(x - 200) < 2 else (238, 236, 228)),
]


# The Garden of such a case: its captain drew a page and a canvas and has little room left, and its mission asks. Who sits in a seat can change,
# and a board can go.
seats, gone = {n: f"captain-{n}" for _, n in BOARDS}, set()
# How each captain is, as the user's message "Be failed" to it says: see `stands`.
stances = {}
# Who works on a board, as "Crew of 4" says, and the boards whose captain went at "Go home".
def hand(i, title, **more): return {"agent": "running", "board": board_id(1), "column": "00000000-0000-4000-8000-0000000000C9", "id": f"00000000-0000-4000-8000-0000000000D{i}", "order": i, "title": title, "thread": f"captain-{1 + i % 2}", **more}
def torn(i, **more): return {"checks": "passing", "number": i, "review": "none", "state": "open", "title": "A pull request", "url": f"https://github.com/acme/harbour/pull/{i}", **more}
HANDS = [
    hand(1, "Lay the new planks"), hand(2, "Lamp nine goes out at noon", labels=["bug"]), hand(3, "Tide tables", pulls=[torn(3, checks="failing")]), hand(4, "Where the ferry could moor", labels=["research"]),
    hand(5, "Paint the ladder", pulls=[torn(5, checks="failing")]), hand(6, "Oil the crane"),
]
crews, home = {}, set()
PLAN = "<html><body><h1>The beds</h1><p>Beans in the south, kale in the north.</p></body></html>"
def drew(title, what): return {**entry("agent", title), "body": {"Call": {"tool": "mcp", "input": "", "output": "", "drawn": what}}}
ASKS = [
    {"id": "00000000-0000-4000-8000-0000000000E1", "question": "Which beds first?", "context": "The south ones get the sun earlier.", "options": ["The south beds (Recommended)", "The north beds"]},
    {"id": "00000000-0000-4000-8000-0000000000E2", "question": "Who waters them?", "options": ["The crew", "A timer"]},
]
BEDS = {
    "id": "00000000-0000-4000-8000-0000000000E0", "title": "Plant the beds", "goal": "Something grows in each bed by June.", "phase": "planning", "autonomy": "pause_each_stage",
    "canvasID": "berths", "questions": ASKS, "decisions": [], "mate": {"startedAt": "2026-03-01T09:00:00Z", "threadID": "mate-2"},
}
if MISSIONS:
    talks["captain-2"] += [
        drew("Drew the plan of the beds", {"Page": {"height": 160, "path": "/made-up/beds.html", "title": "The plan of the beds"}}), entry("agent", "That is the plan. The berths beside the garden are on a canvas."),
        drew("Drew a canvas", {"Canvas": {"canvas": "berths"}}), entry("agent", "Both are up to date."),
    ]
    talks["mate-2"] = [entry("user", "Plan the beds."), entry("agent", "I ask for one decision at a time.")]
    if not GRAPH:
        os.makedirs(os.path.join(HOME, "icons"), exist_ok=True)
        with open(os.path.join(HOME, "icons", "lamp.gif"), "wb") as lamp: lamp.write(moving(["d03030", "3050d0"]))
    os.makedirs(os.path.join(HOME, "photos"), exist_ok=True)
    for name, _, paint in PHOTOS:
        with open(os.path.join(HOME, "photos", name), "wb") as photo: photo.write(still(400, 260, paint))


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
# With the line "engine reviews" there is no review board: the Harbour has a folder, where a chat about any of them can run, GitHub takes the
# user's review and comments, and Refresh finds a push to the first of them.
BARE = bool(pulls) and os.path.exists(os.path.join(HOME, "bare"))
bare_chats, waiting = {}, [one["pull"] for one in pulls["pages"]] if BARE else []
AT = {"projectID": "harbour", "projectTitle": "harbour", "workspaceRoot": "/src/harbour"}


def asked_for(pull): return {"id": {"subject": pull["url"], "generation": "1"}, "verb": "Review", "subject_id": pull["url"], "blocking": False, "what": of_review(pull)}
def of_review(pull): return {"Review": {"url": pull["url"], "title": pull["title"]}}


def bare_changes(command):
    """What the user's chat, their review and Refresh change without a review board, and the pages that are new after it."""
    first = pulls["pages"][0]
    if "Reread" in command.get("App", {}):
        first["pull"]["head"] = "9f8e7d6c5b4a39281706f5e4d3c2b1a098765432"
        first["files"][0]["patch"] = first["files"][0]["patch"].replace("thirty days", "sixty days").replace("gone: Option<Time>", "gone_at: Option<Time>")
        return [of("Pull", first["pull"]["url"]), "AllPulls"]
    if "Review" in command.get("Crew", {}):
        asked = command["Crew"]["Review"]
        name = "/".join(asked["with"]["Pull"]["pull"].split("/")[3:5]) + "#" + asked["with"]["Pull"]["pull"].split("/")[-1]
        talks["bare-chat"] = [entry("user", asked["text"]["text"]), entry("agent", "Look at `src/trip.rs:3` first: an old copy of the app reads `gone` as yes or no.")]
        bare_chats["github.com/" + name] = {"startedAt": ago(0), "threadID": "bare-chat"}
        return [of("Board", board_id(1)), "Boards"]
    on_pull = command.get("Pull", {}).get("Act", {})
    if "Review" in on_pull.get("act", {}):
        waiting[:] = [one for one in waiting if one["url"] != on_pull["pull"]]
        return ["Boards", "AllPulls"]
    return []
DOWN = "GitHub can't be reached. Clawban tries again by itself."


COLUMNS = [("To Do", "todo", {}), ("Doing", "inProgress", {}), ("Review", "review", {}), ("Done", "done", {})]
ROPES = "00000000-0000-4000-8000-000000000002"
PULL = {"checks": "passing", "number": 12, "state": "open", "review": "none", "title": "Count the ropes", "url": "https://example.com/harbour/pull/12"}
CARDS = [
    (0, "Splice the long ones", {"mission": ROPES, "priority": 2, "labels": ["ropes"]}), (0, "Label the hooks", {"mission": ROPES, "priority": 3}),
    (0, "Order white paint for the crane and for both of the small sheds behind it", {"due": ago(60 * 30), "labels": ["paint", "harbour"], "priority": 1}),
    (0, "Oil the gate", {"due": ago(-60 * 24)}), (0, "Grease the winch", {"photos": True}), (0, "Read the tide tables", {}), (0, "Fix the third ladder", {}), (0, "Hang a new bell", {}),
    (0, "Paint the bench", {}), (0, "Mend the net", {}), (0, "Rake the slip", {}),
    (1, "Rotate the lamps", {"agent": "running", "agent_since": ago(12), "thread": "agent-1", "can_chat": True, "runtime": "t3", "says": "Turning the lamp at berth 4", "branch": "lamps"}),
    (1, "Moor the ferry", {"agent": "waiting", "agent_since": ago(50), "thread": "agent-2", "can_chat": True, "runtime": "t3", "needs": "answer", "waiting_since": ago(8), "says": "Which of the two bollards?"}),
    (2, "Count the ropes", {"mission": ROPES, "agent": "completed", "agent_since": ago(300), "thread": "agent-3", "can_chat": True, "runtime": "t3", "needs": "review", "pulls": [PULL], "to_review": True}),
    (3, "Sweep the pier", {}), (3, "Weed the path", {"mission": ROPES}),
]
# The cards of the stages in missions.json. drive_tests.blood compares them.
STAGES = {"Count the ropes": 30, "Splice the long ones": 31, "Label the hooks": 32}
GRAPH_CARDS = [
    (0, "Order white paint for the crane", {"due": ago(60 * 30), "labels": ["paint", "harbour"], "priority": 1}),
    (0, "Oil the gate", {"due": ago(-60 * 24)}),
    (1, "Splice the long ones", {"mission": ROPES, "priority": 2, "agent": "running", "agent_since": ago(12), "thread": "agent-4", "can_chat": True, "runtime": "t3", "says": "Splicing hawser at berth 4", "branch": "ropes/splice"}),
    (2, "Count the ropes", {"mission": ROPES, "agent": "completed", "agent_since": ago(180), "thread": "agent-3", "can_chat": True, "runtime": "t3", "needs": "review", "pulls": [PULL], "to_review": True}),
    (1, "Moor the ferry", {"agent": "waiting", "agent_since": ago(50), "thread": "agent-2", "can_chat": True, "runtime": "t3", "needs": "answer", "waiting_since": ago(8), "says": "Which of the two bollards?"}),
    (3, "Sweep the pier", {"agent": "completed", "agent_since": ago(320), "thread": "agent-9", "can_chat": True, "runtime": "t3"}),
]
GRAPH_THREADS = [
    {"id": "sub-1", "title": "Verify knot tension tests", "parent": "agent-4", "project": "harbour", "runtime": "t3", "status": "running", "pulls": []},
    {"id": "unlinked-1", "title": "Audit tide sensor firmware", "project": "harbour", "runtime": "t3", "status": "running", "pulls": [{"number": 27, "url": "https://example.com/harbour/pull/27", "state": "open"}]},
    {"id": "unlinked-2", "title": "Draft winter drydock checklist", "project": "garden", "runtime": "t3", "status": "idle", "pulls": []},
]
GRAPH_IMPORTABLE = [
    {"what": of("Thread", t), "project": t.get("project", "")}
    for t in GRAPH_THREADS
]
GRAPH_MODELS = {
    1: {"captain": {"model": "claude-opus-4-6", "provider": "anthropic"}, "minion": {"model": "claude-sonnet-4-6", "provider": "anthropic"}, "agent": {"model": "gpt-5.4", "provider": "openai"}},
    2: {"captain": {"model": "claude-sonnet-4-6", "provider": "anthropic"}, "agent": {"model": "claude-sonnet-4-6", "provider": "anthropic"}},
}
GRAPH_SEATS = {
    1: [{"seat": "Captain", "status": "running"}, {"seat": "Minion", "status": "running"}, {"seat": of("MissionMate", ROPES), "status": "running"}],
    2: [{"seat": "Captain", "status": "idle"}, {"seat": of("MissionMate", BEDS["id"]), "status": "idle"}],
}
if GRAPH:
    talks["minion-1"] = [entry("user", "Watch the harbour."), entry("agent", "Checking the berth tests.")]
    talks["mate-1"] = [entry("user", "Coordinate the ropes."), entry("agent", "Splicing is in progress.")]
    talks["agent-4"] = [entry("user", "Splice the long ones."), entry("agent", "Working through hawser #4.")]
    talks["agent-9"] = [entry("user", "Sweep the pier."), entry("agent", "Done.")]
    if MISSIONS:
        ropes_row = next(m for m in MISSIONS["missions"] if m["mission"]["id"] == ROPES)
        ropes_row["mission"]["mate"] = {"startedAt": ago(35), "threadID": "mate-1"}
        MISSIONS = {"missions": [ropes_row]}
cards = [{"board": board_id(1), "column": column_id(c), "id": card_id(STAGES.get(title, 40 + i)), "order": i + 1, "title": title, **more} for i, (c, title, more) in enumerate((GRAPH_CARDS if GRAPH else CARDS) if MISSIONS else [])]


# A case with the line "engine flow" has what Home shows after three hours away: `samples.flow()` as JSON, with its times moved to now.
FLOW = os.path.join(HOME, "flow.json")
FLOW_NOW, STAMP = 1_800_000_000, re.compile(r"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ")
def aged(found): return ago((FLOW_NOW - calendar.timegm(time.strptime(found[0], "%Y-%m-%dT%H:%M:%SZ"))) / 60)
flow = json.loads(STAMP.sub(aged, open(FLOW).read())) if os.path.exists(FLOW) else {}
if flow: cards, memory = flow["boards"]["agents"], remembered.Memory(HOME, flow, FLOW, ago)
for one in flow and cards: talks[one["thread"]] = [entry("user", "Please begin."), entry("agent", one["says"] or "The first lamp is turned.")]
# The user deleted the last board of such a case, so it ends, and Home is without an engine.
OVER = os.path.join(HOME, "flow-over")
if os.path.exists(OVER): raise SystemExit("the case is over")


def settled(name):
    """An item needs the user no more, and all counts say so."""
    needs = flow["needs"]
    needs["items"] = [one for one in needs["items"] if not one["id"]["subject"].startswith(name)]
    needs["by_board"] = {}
    for one in needs["items"]: needs["by_board"][one["board_id"]] = needs["by_board"].get(one["board_id"], 0) + 1
    needs["unlinked_reviews"], needs["total"] = needs["by_board"].pop(None, 0), len(needs["items"])
    for b in flow["boards"]["boards"]: b["needs_user"] = needs["by_board"].get(b["id"], 0)


def flowed(command):
    """What a command does to Home's pages, and the pages that are new after it. The rules' own work, in small."""
    (area, act), = command.items()
    (name, what), = act.items() if isinstance(act, dict) else [(act, {})]
    mission, items = flow["missions"]["missions"][0]["mission"], {row["item"]["id"]: row["item"] for row in flow["inbox"]}
    done = {"resolvedAt": ago(0), "resolvedBy": "user", "resolvedOnOwn": False}
    if (area, name) == ("Journal", "MarkSeen"):
        flow["journal"]["seen"]["through_seq"] = what["through_seq"]
        for row in flow["journal"]["rows"]: row["is_seen"] = row["entry"]["seq"] <= what["through_seq"]
        # Somebody else reviews theirs meanwhile.
        settled("https:")
        return ["Journal", "Boards"]
    if area == "Inbox" and name in ("Answer", "ReviseDecision"):
        item = what.get("item") or what["item_id"]
        items[item].update(done, resolution=what.get("answer") or what["replacement"])
        settled("inbox-" + item)
        return [of("Inbox", what["board"]), "Boards"]
    if (area, name) == ("Mission", "ReviseDefault"):
        for one in mission["defaultRecords"]: one["status"] = "Revised" if one["id"] == what["default_id"] else one["status"]
        return [of("Missions", board_id(2))]
    if area == "Mission" and name in ("Approve", "SendBack"):
        mission["phase"] = "build" if name == "Approve" else "planning"
        settled("mission-")
        return [of("Missions", board_id(2)), "Boards"]
    if (area, name) == ("Agent", "Answer"):
        settled("card-")
        cards[0].update(agent="running", needs=None, asks_for=None, waiting_since=None, says="Tying the ropes", agent_since=ago(0))
        return ["Boards"]
    if (area, name) == ("Board", "Delete") and len(gone) == len(BOARDS):
        open(OVER, "w").close()
        threading.Timer(4, os._exit, (0,)).start()
    return []


# What the bar is asked about in such a case: a pull request to merge.
RINSE = {"checks": "passing", "number": 84, "review": "approved", "state": "open", "title": "Rinse the cans", "url": "https://github.com/acme/garden/pull/84", "branch": "work/84", "by": "ada", "added": 12, "removed": 3, "head": "c0ffee00c0ffee00c0ffee00c0ffee00c0ffee00"}
# The engine's own words for what was only heard.
HEARD = "Only your own press merges a pull request. Nothing was done."


def flow_page(read):
    if read == "Boards": return of("Boards", {**flow["boards"], "boards": [b for b in flow["boards"]["boards"] if b["id"] not in gone], "agents": [c for c in cards if c["board"] not in gone]})
    if read == "AllPulls": return of("AllPulls", {"repos": [{"repo": "acme/garden", "pulls": [{"pull": RINSE}]}]})
    if own := memory.page(read, workshop) or "Board" in read and page(read): return memory.on_repo(own)
    if read in ("NeedsYou", "Journal"): return of("Own", of(read, flow["needs" if read == "NeedsYou" else "journal"] if not gone else {}))
    if "Inbox" in read: return of("Inbox", [row for row in flow["inbox"] if read["Inbox"] in (None, row["board"]) and row["board"] not in gone])
    if "Missions" in read: return of("Missions", flow["missions"] if read["Missions"] == board_id(2) else {})
    return page(read)


def inbox_item(n, kind, summary, detail, **more): return {"board": board_id(1), "needs_user": True, "item": {"id": f"note-{n}", "kind": kind, "summary": summary, "detail": detail, "createdAt": ago(20 * n), **more}}
INBOX = [
    inbox_item(1, "decision", "Which paint for the crane?", "The old tin is empty. **White** is there today, blue comes on Friday.", options=[{"label": "White", "detail": "There today"}, {"label": "Blue", "detail": "On Friday"}], pick=0),
    inbox_item(2, "action", "Sign the order for the new bell", "The foundry waits for it until the evening. See the [order](https://example.com/order)."),
    inbox_item(3, "fyi", "The ferry is moored", "It lies at berth 4 for the night."),
]
CREW = [{"id": f"00000000-0000-4000-8000-0000000000{0xD0 + i:X}", "createdAt": ago(60 - 9 * i), "from": who, "text": text} for i, (who, text) in enumerate([
    ("captain", "The crane comes first today."), ("minion", "All eleven cards of the first column have a size now."),
    ("captain", "Then the ropes, and after them the lamps along the whole of the long pier up to the lighthouse."), ("minion", "Noted.")])]
DRAWN = {"id": "tides", "title": "Tides this week", "description": "High and low water", "updatedAt": ago(30), "favorite": True}
CANVASES = [DRAWN, {"id": "plan", "title": "Plan of the ropes", "updatedAt": ago(200)}, {"id": "berths", "title": "Berths", "updatedAt": ago(400)}]
HTML = "<html><body><h1>Tides this week</h1><p>High water at 6:12 and 18:40.</p><table><tr><th>Day</th><th>High</th></tr><tr><td>Monday</td><td>4.1 m</td></tr><tr><td>Tuesday</td><td>4.3 m</td></tr></table></body></html>"
BERTHS = "<html><body><h1>Berths</h1><ul><li>Berth 1 is free</li><li>Berth 4 has the ferry</li><li>Berth 9 waits for its lamp</li></ul></body></html>"
# Its nodes stand for cards, but for the last one: their status is the board's, also of one that a filter hides.
PLAN = """<html><body><h1>Plan of the ropes</h1><div id="plan"></div><script>clawban.diagram(document.getElementById('plan'), {
  nodes: [{id: 'count', label: 'Count the ropes', card: 'CARD30'}, {id: 'splice', label: 'Splice the long ones', card: 'CARD31'}, {id: 'label', label: 'Label the hooks', card: 'CARD32'},
          {id: 'lamps', label: 'Rotate the lamps', card: 'CARD51'}, {id: 'ferry', label: 'Moor the ferry', card: 'CARD52'}, {id: 'path', label: 'Weed the path', card: 'CARD55'}, {id: 'crane', label: 'The crane', sub: 'no card', status: 'blocked'}],
  edges: [['count', 'splice'], ['count', 'label'], ['splice', 'ferry'], ['label', 'lamps'], ['ferry', 'crane'], ['lamps', 'path']]})</script></body></html>"""
for i in (30, 31, 32, 51, 52, 55): PLAN = PLAN.replace(f"CARD{i}", card_id(i))
# For New Session.
SOURCES = {
    "Projects": [{"id": "harbour", "name": "harbour", "more": "/src/harbour"}, {"id": "garden", "name": "garden", "more": "/src/garden"}], "Branches": [{"id": "main", "name": "main"}, {"id": "lamps", "name": "lamps"}],
    "Models": [{"id": "large", "name": "The large one"}, {"id": "small", "name": "The small one"}],
}
NOTES = "Three lamps stand the wrong way round.\n\n- [x] Berth 1\n- [ ] Berth 4\n- [ ] Berth 9\n\nThe ladder is in the shed. `harbour light --berth 4` tries one."
SERVICES = [{"service": "t3", "state": "works"}, {"service": "rex", "state": "off"}, {"service": "linear", "state": "needsSetup", "says": "Sign in"}, {"service": "grafana", "state": "off"}]
PACKS = {f"pack:{one}": True for one in ["handoff", "review", "write-tests", "/w/garden:release", "/w/garden:seed-data", "/w/orchard:deploy"]}


def needs_page():
    """All that waits on the user on the first board, as the rules count it: a plan to approve, the minion's decisions and actions, and the
    cards whose agent waits. The Inbox has an item for each, and its tab says how many."""
    def one(subject, verb, since, what, blocking=True):
        return {"id": {"subject": subject, "generation": "1"}, "verb": verb, "board_id": board_id(1), "board_name": "Harbour", "subject_id": subject, "blocking": blocking, "waiting_since": since, "what": what}
    items = []
    for row in MISSIONS.get("missions", []):
        m = row["mission"]
        if m["phase"] == "approve": items.append(one("plan:" + m["id"], "Approve", ago(45), {"Approve": {"mission": m["id"], "title": m["title"], "revision": m.get("planRevision") or 0, "amendment": None}}))
    for row in INBOX:
        if row["item"]["kind"] != "fyi" and not row["item"].get("resolvedAt"): items.append(one("inbox:" + row["item"]["id"], "Decide" if row["item"]["kind"] == "decision" else "Unblock", row["item"]["createdAt"], {"Inbox": {"item": row["item"]}}))
    for c in cards:
        if c["board"] == board_id(1) and c.get("needs"):
            items.append(one("card:" + c["id"], {"answer": "Unblock", "review": "Review", "look": "TryIt", "failed": "Fix"}[c["needs"]], c.get("waiting_since") or c.get("agent_since"), {"Card": {"row": c, "requests": []}}, c["needs"] == "answer"))
    return {"items": items, "by_board": {board_id(1): len(items)} if items else {}, "unlinked_reviews": 0, "total": len(items)}


def card_page(row):
    card = {"boardID": row["board"], "columnID": row["column"], "id": row["id"], "createdAt": ago(4000), "updatedAt": ago(12), "title": row["title"], "sortOrder": row["order"], "notes": NOTES, "labels": row.get("labels", []), "priority": row.get("priority", 0)}
    asks = []
    if row.get("photos"): card["photos"] = [{"addedAt": ago(30), "fileName": name, "name": said} for name, said, _ in PHOTOS]
    if row.get("agent"):
        card["agent"] = {"startedAt": row["agent_since"], "status": row["agent"], "threadID": row["thread"], "pullRequests": [], "runtime": "t3", "threadTitle": row["title"]}
    if row.get("agent") == "waiting": asks = [{"id": "q1", "kind": "question", "text": "Which of the two bollards?", "choices": [{"label": "The left one"}, {"label": "The right one", "detail": "It was painted in May"}]}]
    return {"card": card, "requests": asks, "row": row}


for n in range(1, 4): talks[f"agent-{n}"] = [entry("user", "Please begin."), entry("agent", LAST)]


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
    if "Delete" in what:
        cards[:] = [c for c in cards if c["id"] != what["Delete"]["card"]]
        return True
    return False


def reviewed(edit):
    """What the user does with the queue of the review board."""
    review = pulls["board"]["review"]
    for name, key in [("Selected", "selected"), ("ShowsKanban", "showsKanban"), ("ChatHidden", "chatHidden"), ("CollapsedRepos", "collapsedRepos")]:
        if name in edit: review[key] = edit[name]
    if "Seen" in edit: review.setdefault("seen", {}).update({one: ago(0) for one in edit["Seen"]["pulls"]})


def changes(command):
    """What else a command changes, and the pages that are new after it."""
    on_board = command.get("Board", {})
    if "Delete" in on_board:
        gone.add(on_board["Delete"]["board"])
        return ["Boards"]
    if "Review" in on_board and pulls:
        reviewed(on_board["Review"]["edit"])
        return [of("Board", pulls["board"]["id"])]
    if "Replace" in command.get("Crew", {}):
        n = next(n for _, n in BOARDS if board_id(n) == command["Crew"]["Replace"]["board"])
        seats[n] = f"captain-{n}-next"
        talks[seats[n]] = [entry("agent", "I have the notes of the captain before me.")]
        return [of("Board", board_id(n)), "Boards"]
    if "Answer" in command.get("Mission", {}):
        said = command["Mission"]["Answer"]
        one = next(q for q in ASKS if q["id"] == said["question"])
        ASKS.remove(one)
        BEDS["decisions"].append({"answer": said["answer"], "answeredAt": ago(0), "number": len(BEDS["decisions"]) + 1, "question": one["question"]})
        return [of("Missions", board_id(2))]
    return []


# As the user has them. The menu has Dark and Light only for a theme with both: not while it follows T3 Code's, and not for Clawban Classic.
settings = {"appearance": {"theme": "t3-default", "mode": "system"}, "skills": {"trustedRepos": ["/w/garden"], "selectedPacks": remembered.PACKS if flow else []}}


def pull_page(read):
    """What a case about pull requests reads besides the boards."""
    if BARE and read in ("Boards", "NeedsYou") or BARE and read == of_board(1): return bare_page(read)
    if read == "Boards": return page(read, [{"id": pulls["board"]["id"], "name": pulls["board"]["name"], "symbol": "eye", "review": pulls["board"]["review"]["preset"]}])
    if read == "AllPulls":
        reads[0] += 1
        # So that there is a picture of the wait.
        if reads[0] == 1: time.sleep(pulls["wait"])
        return of("AllPulls", {**pulls["all"], "trouble": DOWN if away[0] else None})
    if read == "Settings": return of("Settings", {"settings": {**pulls["settings"], **settings}})
    if "Board" in read and read["Board"] == pulls["board"]["id"]: return of("Board", {"board": pulls["board"], "cards": []})
    if "Pulls" in read:
        repo = pulls["all"]["repos"][0]
        return of("Pulls", {"rest": [{**row, "group": repo["repo"]} for row in repo["pulls"]], "trouble": DOWN if away[0] else None})
    if "Pull" in read: return next((of("Pull", one) for one in pulls["pages"] if one["pull"]["url"] == read["Pull"]), None)
    if "Sources" in read and "Reviewers" in read["Sources"]: return of("Named", pulls["people"])
    if "Sources" in read and "PullLabels" in read["Sources"]: return of("Named", pulls["labels"])
    return page(read)


def of_board(n): return {"Board": board_id(n)}


def bare_page(read):
    if read == "NeedsYou": return of("Own", of("NeedsYou", {"items": [asked_for(one) for one in waiting], "unlinked_reviews": len(waiting), "total": len(waiting)}))
    found = page(read)
    if read == "Boards": found["Boards"]["0"]["boards"][0].update(hosts_chats=True, pull_chats=list(bare_chats))
    else: found["Board"]["0"]["board"].update(t3=AT, pullChats=bare_chats)
    return found


# With a line "trial" the app of the first task, or of the first pull request, runs: a page on this Mac that counts how often it was opened, and
# in itself how often its button was pressed. Its folder is a made-up checkout of the commit that it says.
TRIAL, opened = os.path.exists(os.path.join(HOME, "trial")), [0]
AT_COMMIT = pulls["pages"][0]["pull"]["head"] if pulls else "4f2a9c81d0b7e6355a1c2d3e4f5061728394a5b6"
FERRY = """<!doctype html><meta name="color-scheme" content="light dark"><title>Harbour</title><style>
body { font: 15px -apple-system; margin: 0; background: light-dark(#f6f4ef, #14181d); color: light-dark(#23272d, #e6e8ea) } main { max-width: 640px; margin: 0 auto; padding: 24px }
h1 { font-size: 22px; margin: 0 0 14px } button { font: 600 16px -apple-system; width: 100%; height: 56px; border: 0; border-radius: 10px; background: #1f6f8b; color: #fff }
p { font-size: 17px } li { padding: 10px 0; border-top: 1px solid light-dark(#dcd8ce, #2a3038); list-style: none } ul { padding: 0 } main { min-height: 1600px } input { font: 17px -apple-system; padding: 8px; width: 300px } #at { position: fixed; right: 16px; bottom: 0 }</style>
<main><h1>Harbour ferry</h1><button onclick="n.textContent = ++count, fetch('http://localhost:' + location.port + '/berths/' + count)">Moor the ferry</button><p>Moored <b id="n">0</b> times. Opened OPENED time.</p>
<ul><li>6:12 to the lighthouse, berth 4</li><li>9:30 to the long pier, berth 9</li><li>18:40 back to the harbour, berth 1</li></ul><input placeholder="Name of the boat"></main><p id="at">Scrolled 0</p><script>let count = 0; onscroll = () => at.textContent = "Scrolled " + Math.round(scrollY)</script>"""


class Ferry(http.server.BaseHTTPRequestHandler):
    def log_message(self, *said): pass

    def do_GET(self):
        opened[0] += self.path == "/"
        self.send_response(200 if self.path == "/" or "berths" in self.path else 404)
        self.send_header("Content-Type", "text/html; charset=utf-8"); self.send_header("Access-Control-Allow-Origin", "*")
        self.end_headers()
        if self.path == "/": self.wfile.write((FERRY.replace("OPENED", str(opened[0])) + remembered.ESCAPES).encode())


if TRIAL:
    ferry, folder = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Ferry), os.path.join(HOME, "ferry")
    threading.Thread(target=ferry.serve_forever, daemon=True).start()
    os.makedirs(os.path.join(folder, ".git"), exist_ok=True)
    with open(os.path.join(folder, ".git", "HEAD"), "w") as head: head.write(AT_COMMIT)
    # So long a talk that it has a place to come back to.
    if flow: talks[cards[0]["thread"]][1:1] = [entry("agent", f"Rope {i} of 40 is checked.") for i in range(1, 41)]
    # Without it the pull requests of such a case are on no task.
elif BARE:
    for repo in pulls["all"]["repos"]:
        for row in repo.get("pulls", []): row.pop("card", None)


def workshop():
    port = ferry.server_address[1] if TRIAL else 0
    ferries = [{"id": {"id": "w-card-00000000"}, "repo": folder, "worktree": folder, "branch": "ferry", "commit": AT_COMMIT, "generation": 1, "state": "Live", "url": f"http://127.0.0.1:{port}/", "port": port, "front_door_port": port, "auth_token": "ab" * 32}] if TRIAL else []
    return {"health": {"Running": {"pid": 1, "restarts": 0}}, "worlds": ferries}


# T3 Code knows the quotas in a case with the line "quotas": one window after another with less left, and one that is nearly used up.
QUOTAS = [("Claude", "5-hour", 27, 130), ("Claude", "Weekly", 59, 5800), ("Codex", "5-hour", 88, 47), ("Codex", "Weekly", 34, 7300), ("Gemini", "Daily", 6, 610), ("Cursor", "Monthly", 52, 17000)]


def usage():
    if not os.path.exists(os.path.join(HOME, "quotas")): return {"looked_at": ago(1), "troubles": [{"source": "T3Code", "why": "T3 Code isn't running."}]}
    return {"looked_at": ago(1), "quotas": [{"provider": who, "window_label": window, "used_pct": used, "remaining_pct": 100 - used, "resets_at": ago(-left), "source": "T3Code", "fetched_at": ago(1)} for who, window, used, left in QUOTAS]}


def used(*millions):
    return [{"input": int(m * 960_000), "cached": int(m * 900_000), "output": int(m * 40_000), "turns": int(m * 3) + 1} for m in millions]


# What each board and mission used today, in 7 and in 30 days, in millions of tokens.
def spent():
    one = lambda id, name, spans, *missions: {"board": id, "name": name, "spans": used(*spans), "missions": [{"mission": m, "title": title, "spans": used(*s)} for m, title, s in missions]}
    if not os.path.exists(os.path.join(HOME, "quotas")): return {"trouble": "T3 Code has kept nothing on this Mac that says what was used."}
    id = lambda n: f"00000000-0000-4000-8000-0000000005{n:02}"
    return {"read_at": ago(1), "boards": [
        one(id(1), "Garden", (31, 240, 610), (id(11), "Water the beds by themselves", (22, 151, 380)), (id(12), "A pond for the frogs", (0, 48, 120)), (None, "Without a mission", (9, 41, 110))),
        one(id(2), "Kitchen", (12, 96, 350), (id(21), "One list for all recipes", (12, 70, 300)), (None, "Without a mission", (0, 26, 50))),
        one(id(3), "Boat", (0, 18, 44), (None, "Without a mission", (0, 18, 44))),
        one(None, "Other", (3, 22, 75))]}


def page(read, more=()):
    if read == "Spent": return of("Own", of("Spent", spent()))
    if read == "Usage": return of("Own", of("Usage", usage()))
    if read == "Workshop": return of("Own", of("Workshop", workshop()))
    if isinstance(read, dict) and "Hooks" in read: return of("Own", of("Hooks", {}))
    if read == "Boards":
        def board_row(name, n):
            sym = ("tray" if n == 1 else "leaf") if GRAPH else "tray"
            extra = {} if GRAPH else ({"icon": {"image": {"fileName": "lamp.gif"}}} if MISSIONS and n == 2 else {})
            return {"id": board_id(n), "name": name, "symbol": sym, "open": n, **extra}
        return of("Boards", {"boards": [board_row(name, n) for name, n in BOARDS if board_id(n) not in gone] + list(more)})
    if "Board" in read:
        for name, n in BOARDS:
            if read["Board"] == board_id(n) and read["Board"] not in gone:
                captain = {"startedAt": "2026-03-01T09:00:00Z", "threadID": seats[n]}
                graph_board = {"models": GRAPH_MODELS[n], "t3": {"projectID": name.lower(), "projectTitle": name.lower(), "workspaceRoot": f"/src/{name.lower()}"}, **({"minion": {"startedAt": ago(40), "threadID": "minion-1"}} if n == 1 else {})} if GRAPH else {}
                graph_page = {"seats": GRAPH_SEATS[n]} if GRAPH else {}
                return of("Board", {"board": {"id": board_id(n), "name": name, "createdAt": "2026-03-01T09:00:00Z", "sortOrder": n, "columns": [{"id": column_id(i), "name": c, "role": role, **more} for i, (c, role, more) in enumerate(COLUMNS)] if (MISSIONS or flow) and n == 1 else [], **({} if n in home else {"captain": captain}), "localCanvases": CANVASES[2:] if MISSIONS and n == 2 else [], "crewMessages": CREW if MISSIONS and n == 1 else [], **graph_board}, "seats": stances.get(n, []), "cards": crews.get(n, cards if n == 1 else []), **graph_page})
    if "Chat" in read and read["Chat"]["thread"] in talks:
        what = read["Chat"]
        items = talks[what["thread"]]
        if what.get("before"):
            items = items[:[i["id"] for i in items].index(what["before"])]
        thread = {"id": what["thread"], "runtime": "t3", "status": "idle", "title": "Captain" if what["thread"].startswith("captain") else "Review"}
        full = {"filled": {"tokens": 172_000, "limit": 200_000, "exact": True}} if MISSIONS and what["thread"] == "captain-2" else {}
        return of("Chat", {"items": items[-what["most"]:], "more": len(items) > what["most"], "thread": thread, **full})
    if "Card" in read:
        row = next((c for c in cards if c["id"] == read["Card"]), None)
        return row and of("Card", card_page(row))
    if isinstance(read, dict) and "Search" in read:
        q = (read["Search"] or "").lower()
        return of("Search", {"boards": [], "cards": [c for c in cards if c.get("agent") and (not q or q in c["title"].lower())], "plain": []})
    if "Canvases" in read: return of("Canvases", {"canvases": [{"canvas": c} for c in (CANVASES if read["Canvases"]["board"] == board_id(1) else CANVASES[2:])] if MISSIONS else []})
    if "Canvas" in read:
        one = next((c for c in CANVASES if c["id"] == read["Canvas"]["canvas"]), None)
        return one and of("Canvas", {"canvas": one, "html": {"tides": HTML, "plan": PLAN}.get(one["id"], BERTHS)})
    if "Sources" in read:
        what = read["Sources"]
        if isinstance(what, dict) and "Threads" in what: return of("Threads", GRAPH_THREADS if GRAPH else [])
        return of("Named", SOURCES.get(what if isinstance(what, str) else next(iter(what)), []) if MISSIONS else [])
    if "Importable" in read: return of("Own", of("Importable", GRAPH_IMPORTABLE if GRAPH else []))
    if "Names" in read: return of("Own", of("Names", {}))
    if "Sessions" in read: return of("Own", of("Sessions", {}))
    if "Inbox" in read: return of("Inbox", INBOX if MISSIONS and read["Inbox"] in (None, board_id(1)) else [])
    if "Missions" in read: return of("Missions", MISSIONS if read["Missions"] == board_id(1) else {"missions": [{"done": 0, "mission": {**BEDS, "questions": []} if GRAPH else BEDS}]} if MISSIONS else {})
    if "Drawn" in read: return of("Own", of("Drawn", PLAN))
    if read == "Connections": return of("Connections", {"rows": SERVICES if MISSIONS else [], "t3": "Closed" if os.path.exists(CLOSED) else "Fine"})
    if read == "Settings": return of("Settings", {"settings": settings, "services": SERVICES if MISSIONS else [], "ready": PACKS})
    if read == "Before": return of("Own", of("Before", {}))
    if read == "NeedsYou": return of("Own", of(read, needs_page() if MISSIONS else {}))
    if read == "Journal": return of("Own", of(read, {}))
    if read == "Health": return of("Health", [])
    return of("Bridge", []) if read == "Bridge" else None


def says(thread, by, text):
    with news:
        talks[thread].append(entry(by, text))
        events.append(of("Changed", of("Chat", thread)))
        news.notify_all()


def stands(thread, text):
    """For the captain's avatar and its crew: the user's "Be working", "Crew of 4" and their like say how things are from now on."""
    how = {"ready": ("idle", False), "working": ("running", False), "asking": ("waiting", True), "failed": ("failed", False), "unseen": (None, False)}.get(text.removeprefix("Be "))
    crew = re.fullmatch(r"Crew of (\d)", text)
    if not (text.startswith("Be ") and how or crew or text == "Go home"): return
    n = next(n for n in seats if seats[n] == thread)
    with news:
        if crew: crews[n] = [{**one, "board": board_id(n)} for one in HANDS[:int(crew[1])]]
        elif not how: home.add(n)
        else: stances[n] = [{"seat": "Captain", "needs_user": how[1], **({"status": how[0]} if how[0] else {})}]
        events.append(of("Changed", of("Board", board_id(n))))
        news.notify_all()


def answer(call, gone):
    if "Read" in call:
        found = (pull_page if pulls else flow_page if flow else page)(call["Read"])
        if not found and "Card" in call["Read"]: return of("Refused", {"why": "That card no longer exists.", "kind": "Gone"})
        return of("Page", found) if found else of("Refused", {"why": "The made-up engine doesn't have " + json.dumps(call["Read"])[:200], "kind": "Other"})
    if "News" in call:
        what, until = call["News"], time.monotonic() + call["News"]["wait_ms"] / 1000
        with news:
            missed = what["engine"] != NAME
            while not missed and len(events) <= what["after"] and time.monotonic() < until and not gone():
                alone[0] = time.monotonic()
                news.wait(0.5)
            return of("News", {"engine": NAME, "last": len(events), "missed": missed, "events": [] if missed else events[what["after"]:]})
    if flow and (said := memory.answer(call)):
        with news: events.extend(of("Changed", one) for one in said[1]); news.notify_all()
        return said[0]
    if "Act" in call:
        command, change = call["Act"]["command"], call["Act"]["change"]
        sent = command.get("Agent", {})
        if flow and "Pull" in command:
            if call["Act"].get("origin") == "VoiceProposed": return of("Refused", {"why": HEARD, "kind": "Other"})
            RINSE["state"] = "merged"
            with news:
                events.append(of("Changed", "AllPulls"))
                news.notify_all()
            return DID
        # The same change once more gets its answer, and does nothing.
        if change in seen: return DID
        seen.add(change)
        if "Reread" in command.get("App", {}) and not BARE: away[0] = not away[0]
        if command.get("App", {}).get("T3", {}).get("opens") and os.path.exists(CLOSED):
            # Nothing opens for real. It takes a moment, so that there is a picture of the wait.
            time.sleep(1)
            os.unlink(CLOSED)
            with news:
                events.append(of("Changed", "Connections"))
                news.notify_all()
        # The user's own program takes seconds to write a recording down, so there is a picture of that wait too.
        if "Hear" in str(command.get("App", {}).get("Voice", "")): time.sleep(4)
        on_pull = command.get("Pull", {}).get("Act", {}).get("act", {})
        if "Run" in on_pull: return of("Did", {"made": [], "notes": ["Staged at https://stage.example.com/37"]})
        # GitHub takes nothing here, so what a page says then can be seen.
        if on_pull and not (BARE and ("Review" in on_pull or "Comment" in on_pull)): return of("Refused", {"why": "GitHub didn't take it: your sign-in may only read acme/garden."})
        if isinstance(over := command.get("Mission", {}), dict) and MISSIONS and ({"MarkDone", "Reopen"} & set(over)):
            is_done, asked = "MarkDone" in over, next(iter(over.values()))["mission"]
            for one in MISSIONS["missions"]:
                if one["mission"]["id"].lower() == asked.lower(): one["mission"]["phase"], one["next"] = ("done", ["Reopen"]) if is_done else ("checks", ["Rerun", "MarkDone"])
            with news:
                events.append(of("Changed", of("Missions", board_id(1))))
                news.notify_all()
            return DID
        with news:
            if "Set" in command.get("App", {}):
                group, _, key = command["App"]["Set"]["key"].partition(".")
                settings.setdefault(group, {})[key] = json.loads(command["App"]["Set"]["value"])
                events.append(of("Changed", "Settings"))
                news.notify_all()
            if "Card" in command and moved(command["Card"]):
                events.append(of("Changed", of("Board", board_id(1))))
                if "Delete" in command["Card"]: events.append(of("Changed", of("Card", command["Card"]["Delete"]["card"])))
                news.notify_all()
            for topic in changes(command) + (bare_changes(command) if BARE else []) + (flowed(command) if flow else []):
                events.append(of("Changed", topic))
                news.notify_all()
        if "Send" in sent:
            thread, text = sent["Send"]["thread"], sent["Send"]["text"]
            says(thread, "user", text)
            stands(thread, text)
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
