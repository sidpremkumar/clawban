"""What the made-up engine of `engine.py` remembers of each board in a case with the line "engine flow". It is in files like the journal's and
Workshop's own, so that a look through the whole folder means something. Both boards are on one repository."""
import json, os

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


def of(name, value): return {name: {"0": value}}


class Memory:
    def __init__(self, home, flow, file, ago):
        self.home, self.flow, self.file, self.ago, self.forgotten = home, flow, file, ago, []
        proven = {"Proven": {"when": ago(900), "evidence": "200"}}
        self.learned = {"repo": "/w/garden", "branch": "main", "merged_facts": [{"key": one, "kind": "route", "route": "/" + one, "source_file": f"src/{one}.ts", "status": proven} for one in ("beds", "tides")]}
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
        if read == "Workshop": return of("Own", of("Workshop", {**workshop(), "learn": self.learned}))
        if "Memory" not in read: return None
        entries = next((page["entries"] for page in self.flow["memory"] if page["board"] == read["Memory"]), [])
        # So that a case sees it if some come back later.
        left = self.left_over()
        told = [{"id": "m-0", "kind": "decision", "at": self.ago(0), "text": f"{left} forgotten bytes are back"}] if left else []
        return of("Own", of("Memory", {"board": read["Memory"], "entries": told + entries}))

    def on_repo(self, page):
        if "Board" in page: page["Board"]["0"]["board"]["t3"] = REPO
        return page

    def answer(self, call):
        """What the engine says to a call about memory, and which pages are new after it."""
        if call.get("Workshop") == "CheckLearnStaleness":
            self.learned["merged_facts"][1]["status"] = {"Stale": {"why": "The file changed."}}
            return of("Workshop", "Ok"), ["Workshop"]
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
