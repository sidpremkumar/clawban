#!/usr/bin/env python3
"""Writes the made-up board and chat every measured app shows: data.py OUT_DIR

OUT/board.json  {"columns": [{"id", "title", "color", "cards": [{"id", "title", "issue", "priority", "label"}]}]}, 2,000 cards
OUT/chat.json   {"messages": [{"id", "who": "you" | "captain" | "tool", "text", "output"}]}, 2,000 of them, text in markdown
OUT/whole/      the same cards and messages as the whole older app 0.1.514 stores them: whole/board, whole/chat, whole/spinner
                and whole/both (the board beside the captain's chat) each hold `home` (for $HOME, with a T3 database) and `clawban` (for $CLAWBAN_HOME)
Nothing is random: every run writes the same words.
"""
import json
import sqlite3
import sys
import uuid
from pathlib import Path

TITLES = [
    "Light the lamps before the tide turns", "Retry a failed signal with a longer wait each time", "Show which boat is waiting",
    "Keep the pier's place when switching harbours", "Rename a berth in place", "Tint boats by status, off by default",
    "Import a fleet and match its berths to columns, keeping the order people gave them", "Close the chart on Escape",
    "Say why a crossing is blocked", "Measure a harbour switch on 300 boats",
]
SAYINGS = [
    "The harbour board is ready for a look.",
    "I moved the lantern card to Done and left a note on it for whoever picks up the pier.",
    "Two of the seven checks are still running, so nothing has been merged.",
    "The minion on the bridge asked whether the rope ladder should be longer. I said no: the drawing already allows for the tide.",
    "Here is what I found.",
    "That took longer than I expected: the first try used the old map, so I threw it away and began again from the new one.",
    "Nothing else is waiting on you.",
    "The picture looks right in both light and dark, and the words still fit when they are made larger.",
    "I would start with the smallest card. It has no open questions, and what it teaches us makes the other two quicker.",
    "All green 🎉 and the kettle is on ☕️.",
    "Café, naïve and façade came through whole, and so did 港の灯り.",
    "One thing I could not check is how it feels with a real trackpad.",
]
CODE = ["fn light(lamps: &[Lamp]) -> usize {\n    lamps.iter().filter(|l| l.on).count()\n}",
        "$ harbour check\nok   pier\nok   lantern\nfail rope: 2 m short", "tide: high\nwind: 4"]
TOOLS = [("harbour check", "ok   pier\nok   lantern"), ("cat harbour.txt", "tide: high"), ("ls pier", "ladder\nrope"), ("wc -l pier.txt", "14")]
COLUMNS = [("Backlog", "backlog", "#5E5E63", 12), ("To do", "todo", "#919196", 1968), ("In progress", "inProgress", "#B27AFA", 6),
           ("In review", "review", "#5C85FF", 5), ("Done", "done", "#4DCC85", 9)]


def ident(kind, n):
    return str(uuid.uuid5(uuid.NAMESPACE_URL, f"clawban-measure/{kind}/{n}")).upper()


def board():
    columns, number = [], 0
    for at, (title, role, color, count) in enumerate(COLUMNS):
        cards = []
        for i in range(count):
            number += 1
            cards.append({"id": ident("card", number), "title": TITLES[(at * 3 + i) % len(TITLES)], "issue": f"HRB-{number}",
                          "priority": i % 5, "label": ["pier", "bridge", "lamps"][i % 3] if i % 2 else None})
        columns.append({"id": ident("column", at), "title": title, "role": role, "color": color, "cards": cards})
    return {"columns": columns}


def chat(count=2000):
    messages = []
    for i in range(1, count + 1):
        n = (i * 2_654_435_761 + 12_345) % 4_294_967_296 // 1024
        one = {"id": f"m{i}", "who": "captain", "text": "", "output": None}
        if n % 5 == 0 and i < count:
            one["who"], (one["text"], one["output"]) = "tool", TOOLS[n // 5 % 4]
        elif n % 5 == 1 and i < count:
            one["who"], one["text"] = "you", SAYINGS[n // 5 % 12]
        else:
            parts = [" ".join(SAYINGS[(n // 13 + k * 5) % 12] for k in range(1 + n // 11 % 5))]
            if n // 17 % 3 == 0 or i == count:
                parts.append(f"**Next:** {SAYINGS[n // 19 % 12]} The details are in [the harbour notes](https://example.com/notes), "
                             f"and the rope length is set by `rope.metres`. {SAYINGS[n // 29 % 12]}")
            if n // 23 % 4 == 0 or i == count:
                parts.append(f"```\n{CODE[n // 29 % 3]}\n```")
            one["text"] = "\n\n".join(parts)
        messages.append(one)
    return {"messages": messages}


SCHEMA = """
CREATE TABLE projection_projects (project_id TEXT PRIMARY KEY, title TEXT, workspace_root TEXT, default_model_selection_json TEXT, updated_at TEXT, archived_at TEXT, deleted_at TEXT);
CREATE TABLE orchestration_v2_projection_threads (thread_id TEXT PRIMARY KEY, project_id TEXT, active_provider_thread_id TEXT, updated_at TEXT, archived_at TEXT, deleted_at TEXT, payload_json TEXT);
CREATE TABLE orchestration_v2_projection_runs (run_id TEXT PRIMARY KEY, thread_id TEXT, ordinal INTEGER, status TEXT, completed_at TEXT, payload_json TEXT);
CREATE TABLE orchestration_v2_projection_messages (message_id TEXT PRIMARY KEY, payload_json TEXT);
CREATE TABLE orchestration_v2_projection_turn_items (turn_item_id TEXT PRIMARY KEY, thread_id TEXT, run_id TEXT, ordinal INTEGER, type TEXT, status TEXT, updated_at TEXT, payload_json TEXT);
CREATE TABLE orchestration_v2_projection_runtime_requests (request_id TEXT PRIMARY KEY, thread_id TEXT, status TEXT);
CREATE TABLE orchestration_v2_projection_provider_threads (provider_thread_id TEXT PRIMARY KEY, thread_id TEXT, payload_json TEXT);
CREATE TABLE orchestration_v2_projection_provider_sessions (provider_session_id TEXT PRIMARY KEY, thread_id TEXT, status TEXT);
CREATE TABLE orchestration_v2_projection_subagents (subagent_id TEXT PRIMARY KEY, thread_id TEXT, status TEXT, started_at TEXT, updated_at TEXT, payload_json TEXT);
"""
THEN, THREAD = "2026-12-01T12:00:00.000Z", "measure-captain"


def whole(folder, scene, the_board, the_chat):
    """What 0.1.514 reads: its three files, and the captain's thread in T3's database."""
    home, clawban, own = folder / "home", folder / "clawban", ident("board", 0)
    clawban.mkdir(parents=True, exist_ok=True)
    (home / ".t3/userdata").mkdir(parents=True, exist_ok=True)
    save = lambda name, value: (clawban / name).write_text(json.dumps(value))
    cards = [{"id": c["id"], "boardID": own, "columnID": column["id"], "title": c["title"], "sortOrder": at, "createdAt": THEN,
              "updatedAt": THEN, "priority": c["priority"], "labels": [c["label"]] if c["label"] else [],
              "linear": {"issueID": c["issue"], "identifier": c["issue"], "url": f"https://example.com/{c['issue']}"}}
             for column in the_board["columns"] for at, c in enumerate(column["cards"])]
    columns = [{"id": c["id"], "name": c["title"], "role": c["role"]} for c in the_board["columns"]]
    save("workspace.json", {"schema": 3, "minor": 0, "cards": cards, "boards": [
        {"id": own, "name": "Harbour", "createdAt": THEN, "sortOrder": 0, "columns": columns,
         "captain": {"threadID": THREAD, "startedAt": THEN}}]})
    save("settings.json", {"schema": 1, "minor": 0, "app": {"tourSeen": True}, "appearance": {"theme": "clawban-classic", "mode": "dark"}})
    panel = {"open": scene != "board", "tab": "chat", "shippingYard": scene in ("chat", "spinner")}
    save("ui-state.json", {"schema": 1, "minor": 0, "boards": {"captainPanels": {own: panel}}})
    path = home / ".t3/userdata/statev2.sqlite"
    path.unlink(missing_ok=True)
    db = sqlite3.connect(path)
    db.executescript(SCHEMA)
    db.execute("INSERT INTO orchestration_v2_projection_threads VALUES (?, 'p', NULL, ?, NULL, NULL, ?)",
               (THREAD, THEN, json.dumps({"title": "Captain", "updatedAt": THEN, "pullRequests": [],
                                          "modelSelection": {"instanceId": "claudeAgent", "model": "claude-opus-5-5"}})))
    runs = ("running", None) if scene == "spinner" else ("completed", THEN)
    db.execute("INSERT INTO orchestration_v2_projection_runs VALUES ('r', ?, 1, ?, ?, '{}')", (THREAD, *runs))
    kinds = {"you": "user_message", "captain": "assistant_message", "tool": "command_execution"}
    for at, m in enumerate(the_chat["messages"]):
        said = {"input": m["text"], "output": m["output"]} if m["who"] == "tool" else {"text": m["text"], "createdBy": "user"}
        db.execute("INSERT INTO orchestration_v2_projection_turn_items VALUES (?, ?, 'r', ?, ?, 'completed', ?, ?)",
                   (m["id"], THREAD, at, kinds[m["who"]], THEN, json.dumps(said)))
    db.commit()
    db.close()


if __name__ == "__main__":
    if len(sys.argv) != 2 or sys.argv[1].startswith("-"):
        sys.exit(__doc__)
    out = Path(sys.argv[1])
    out.mkdir(parents=True, exist_ok=True)
    the_board, the_chat = board(), chat()
    (out / "board.json").write_text(json.dumps(the_board, ensure_ascii=False))
    (out / "chat.json").write_text(json.dumps(the_chat, ensure_ascii=False))
    for name in ("board", "chat", "spinner", "both"):
        whole(out / "whole" / name, name, the_board, the_chat)
