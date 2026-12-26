"""What the made-up engine of `engine.py` remembers of each board in a case with the line "engine flow". It is in files like the journal's and
Workshop's own, so that a look through the whole folder means something. Both boards are on one repository."""
import http.server, json, os, threading, time, urllib.request

REPO = {"projectID": "garden", "projectTitle": "garden", "workspaceRoot": "/w/garden"}
PACKS = ["review", "/w/garden:release", "/w/orchard:deploy"]

# On the page of Try it, in the whole window only: what takes Esc for itself. The name is composed as with an input method, the notice keeps
# Esc from its default, and the chart is the browser's own dialog, which closes without a word to anyone.
ESCAPES = """<style>#esc { position: fixed; left: 16px; bottom: 16px; width: 330px } #esc button { height: 44px; margin-top: 10px } @media (max-height: 700px) { #esc { display: none } }
#notice { position: fixed; inset: 0; background: #7a2e1d; color: #fff; padding: 120px 40% } #notice[hidden] { display: none }</style>
<div id="esc"><p id="said">Nothing was taken back</p><input id="name" placeholder="Name of the ferry"><button onclick="compose()">Write a name</button>
<button onclick="notice.hidden = false">Read the notice</button><button onclick="chart.showModal()">Open the chart</button></div>
<div id="notice" hidden><h1>Storm at noon</h1></div><dialog id="chart" onclose="said.textContent = 'The chart is closed'"><h1>Depth nine</h1></dialog><script>
const field = document.getElementById("name"), tells = (kind) => field.dispatchEvent(new CompositionEvent(kind, { bubbles: true })); let composes = false
function compose() { field.focus(); composes = true; tells("compositionstart"); field.value = "minato"; said.textContent = "The name is half written" }
document.addEventListener("keydown", (e) => {
  if (e.key !== "Escape") return
  if (composes) { composes = false; field.value = ""; tells("compositionend"); said.textContent = "The name is taken back" }
  else if (!notice.hidden) { e.preventDefault(); notice.hidden = true; said.textContent = "The notice is closed" }
})</script>"""


DIRECT = urllib.request.build_opener(urllib.request.ProxyHandler({}))


class Versions:
    """The other versions of the app that runs in a case with the line "trial BRANCH[:SECONDS] ...": Workshop compares them with it. Each has a server
    of its own that shows the app's page under its branch's name, and answers only that many seconds after it is asked. The first one stands before the app."""
    def __init__(self, words): self.asked, self.rows = [word.partition(":") for word in words], []

    def beside(self, worlds):
        if worlds and not self.rows: self.rows = [self.start(worlds[0], i, branch, float(late or 0)) for i, (branch, _, late) in enumerate(self.asked)]
        return self.rows[:1] + worlds + self.rows[1:]

    def start(self, world, i, branch, late):
        class Page(http.server.BaseHTTPRequestHandler):
            def log_message(self, *said): pass

            def do_GET(self):
                time.sleep(late)
                self.send_response(200 if self.path == "/" else 404)
                self.send_header("Content-Type", "text/html; charset=utf-8")
                self.end_headers()
                if self.path == "/": self.wfile.write(DIRECT.open(world["url"]).read().replace(b"Harbour ferry", f"Harbour ferry, {branch}".encode()))
        server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Page)
        threading.Thread(target=server.serve_forever, daemon=True).start()
        port = server.server_address[1]
        return {**world, "id": {"id": f"w-card-0000000{i + 1}"}, "branch": branch, "url": f"http://127.0.0.1:{port}/", "port": port, "front_door_port": port}


def of(name, value): return {name: {"0": value}}


class Memory:
    def __init__(self, home, flow, file, ago):
        self.home, self.flow, self.file, self.ago, self.forgotten, self.hex_tries = home, flow, file, ago, [], 0
        proven = {"Proven": {"when": ago(900), "evidence": "200"}}
        self.learned = {"repo": "/w/garden", "branch": "main", "merged_facts": [{"key": one, "kind": "route", "route": "/" + one, "source_file": f"src/{one}.ts", "status": proven} for one in ("beds", "tides")]}
        trial = os.path.join(home, "trial")
        self.versions = Versions(open(trial).read().split() if os.path.exists(trial) else [])
        self.write()

    def write(self):
        """Writes all of it anew, as Workshop does after something is forgotten."""
        for page in self.flow["memory"]:
            rows = [row["entry"] for row in self.flow["journal"]["rows"] if row["entry"]["board"] == page["board"]]
            journal, store = os.path.join(self.home, "journal"), os.path.join(self.home, "workshop-graph", "memory", page["board"])
            for folder in (journal, store): os.makedirs(folder, exist_ok=True)
            for path, lines in [(os.path.join(journal, page["board"] + ".jsonl"), rows), (os.path.join(store, "world-graph.jsonl"), page["entries"]), (os.path.join(store, "world-graph.1.jsonl"), page["entries"])]:
                with open(path, "w") as file: file.writelines(json.dumps(line, ensure_ascii=False) + "\n" for line in lines)

    def left_over(self):
        """How many bytes of forgotten words are anywhere in the folder, the app's own files too."""
        found = 0
        for folder, _, names in os.walk(self.home):
            for path in (os.path.join(folder, name) for name in names):
                if not os.path.isfile(path): continue
                try:
                    with open(path, "rb") as file: held = file.read()
                except OSError: continue  # The app writes its files by renaming them.
                found += sum(len(words) * held.count(words) for words in self.forgotten)
        return found

    def page(self, read, workshop):
        """A board's memory, or Workshop, as `workshop` has it, with what it learned of the repository."""
        if read == "Workshop":
            here = workshop()
            return of("Own", of("Workshop", {**here, "worlds": self.versions.beside(here["worlds"]), "learn": self.learned}))
        if "Memory" not in read: return None
        entries = next((page["entries"] for page in self.flow["memory"] if page["board"] == read["Memory"]), [])
        # So that a case sees it if some come back later.
        left = self.left_over()
        told = [{"id": "m-0", "kind": "decision", "at": self.ago(0), "text": f"{left} forgotten bytes are back"}] if left else []
        return of("Own", of("Memory", {"board": read["Memory"], "entries": told + entries}))

    def on_repo(self, page):
        if "Board" in page: page["Board"]["0"]["board"]["t3"] = REPO
        return page

    def install_hex(self):
        """Installs nothing. It takes a while, so that there is a picture of the wait; the first time it fails, the second time it works."""
        time.sleep(2)
        self.hex_tries += 1
        if self.hex_tries == 1: return of("Refused", {"why": "Homebrew couldn't install Hex. Error: Download failed on Cask 'hex'", "kind": "Other"})
        return of("Did", {"made": [], "notes": ["Hex is installed. Open Hex.app to finish mic permissions."]})

    def answer(self, call):
        """What the engine says to a call about memory, and which pages are new after it."""
        if call.get("Workshop") == "CheckLearnStaleness":
            self.learned["merged_facts"][1]["status"] = {"Stale": {"why": "The file changed."}}
            return of("Workshop", "Ok"), ["Workshop"]
        if call.get("Act", {}).get("command", {}).get("App") == "InstallHex": return self.install_hex(), []
        if "Memory" not in call: return None
        (name, what), = call["Memory"].items()
        page = next(page for page in self.flow["memory"] if page["board"] == what["board_id"])
        one = next((one for one in page["entries"] if one["id"] == what["id"]), None)
        if not one: return of("Refused", {"why": "This project doesn't remember that any more.", "kind": "Gone"}), []
        rows = self.flow["journal"]["rows"]
        if name == "Edit":
            one["text"] = what["text"]
            for row in rows:
                if "m-%d" % row["entry"]["seq"] == one["id"]: row["entry"]["text"] = what["text"]
        else:
            self.forgotten.append(one["text"].encode())
            page["entries"].remove(one)
            rows[:] = [row for row in rows if "m-%d" % row["entry"]["seq"] != one["id"]]
            # The case's own file was read at the start, and has all of it too.
            if os.path.exists(self.file): os.unlink(self.file)
        self.write()
        if left := self.left_over(): return of("Refused", {"why": f"{left} bytes of it are still there.", "kind": "Other"}), []
        return of("Workshop", "Ok"), [of("Memory", page["board"]), "Journal"]
