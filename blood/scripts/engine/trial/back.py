#!/usr/bin/env python3
"""The way back to the older Clawban, on made-up folders in /tmp. Usage: back.py [--built]

The trial engine makes a first start on an older folder and kills itself before each single change to the disk, one after the other. Every time the
older Clawban's store reads what is there, and an ordinary start of the engine goes on. Then comes a day's work, and going back after it.
Of the older Clawban only the store's own code runs, from spikes/storage/rust-check: it reads and writes a copy of the folder. No app and no engine
of it is started. Its build goes into build/older, which is removed afterwards unless it was there. Without cargo or that code nothing is tried,
and the last line says so."""
import json, os, re, shutil, subprocess, sys
from concurrent.futures import ThreadPoolExecutor

from check import APP, ROOT, Trial, copies, files, lay_out, left_by_an_older_one, run

BUILD = ROOT / "build/older"
CRATE = "spikes/storage/rust-check/Cargo.toml"
OLDER = BUILD / "release/storage-rust-check"
TEXT = "Unsent, made up"
# What only this Clawban writes. The older one keeps the first without using them, and leaves the others out when it saves: whose word an answer or a
# Continue was. The answer itself stays, and here a missing one means that nobody knows.
OURS = {"before", "asked", "changes", "outbox", "taken"}
LEFT_OUT = {"resolvedBy", "resolvedOnOwn", "answeredBy", "continuedBy"}


def older(t, *args):
    p = subprocess.run([OLDER, *args], env={**t.env(), "CLAWBAN_HOME": str(t.top / "older")}, capture_output=True, text=True, timeout=60)
    assert p.returncode == 0, p.stderr
    return p.stdout


def boards_in(folder):
    return json.loads((folder / "workspace.json").read_text())


def named(boards):
    return {b["id"]: b["name"] for b in boards["boards"]}, {c["id"]: (c["title"], c["boardID"], c["columnID"]) for c in boards["cards"]}


def goes_back(t, writes=False):
    """The older store opens a copy of the folder and has every board and card. With `writes` it also saves, with one card more."""
    copy = t.top / "older"
    shutil.rmtree(copy, ignore_errors=True)
    # Not the socket, which is no file.
    shutil.copytree(t.home, copy, ignore=lambda _, names: {"engine.sock"} & set(names))
    was = boards_in(copy)
    missions = sum(map(len, was.get("missions", {}).values()))
    said = older(t, "open")
    assert f'{len(was["boards"])} boards, {missions} missions, {len(was["cards"])} cards' in said, said
    unknown = set(re.findall(r'"(\w+)"', said.split("unknown", 1)[1]))
    assert unknown <= OURS, f"the older store doesn't know {unknown - OURS}"
    if writes:
        older(t, "grow", str(len(was["cards"]) + 1))
        now = boards_in(copy)
        kept = {c["id"] for c in was["cards"]}
        now["cards"] = [c for c in now["cards"] if c["id"] in kept]
        assert now == was, [k for k in was if now.get(k) != was[k]]
    return was


def places_of_the_message(home):
    left = home / "outbox.json"
    return ["outbox.json"] * (left.exists() and TEXT in left.read_text()) + ["workspace.json"] * (TEXT in json.dumps(boards_in(home).get("outbox", [])))


def with_a_message(t):
    """An older folder with a captain and a message to them that never went out."""
    out = left_by_an_older_one(t)
    shutil.rmtree(t.top / "older", ignore_errors=True)
    (t.top / "older").mkdir()
    older(t, "settings")
    out["settings.json"] = (t.top / "older/settings.json").read_bytes()
    boards = json.loads(out["workspace.json"])
    boards["boards"][0]["captain"] = {"threadID": "made-up-thread", "startedAt": boards["boards"][0]["createdAt"]}
    message = {"version": 2, "pending": {"made-up-thread": [{"text": TEXT}]}, "batches": []}
    return {**out, "workspace.json": json.dumps(boards).encode(), "outbox.json": json.dumps(message).encode(), "tokens/registry.json": b"[]"}


def ends(t, p):
    t.app("say", json.dumps("Quit"))
    p.communicate(timeout=30)
    assert p.returncode == 0


def every_step(t):
    there = with_a_message(t)
    names = named(json.loads(there["workspace.json"]))
    steps, seen, saved = 0, {}, set()
    while True:
        lay_out(t.home, there)
        steps += 1
        t.dies_at = steps
        p = t.start()
        try:
            # Some of its changes come after the hello, and the last ones when it is told to end. A hello it didn't finish is an empty line.
            t.hello(p)
            ends(t, p)
            break
        except (AssertionError, ValueError):
            p.communicate(timeout=30)
            assert p.returncode == -9, f"step {steps}: it ended with {p.returncode} by itself"
        finally:
            t.dies_at = None
        text = (t.home / "workspace.json").read_bytes()
        assert named(goes_back(t, writes=text not in saved)) == names, f"step {steps}"
        saved.add(text)
        count, is_changed = copies(t.home, {k: v for k, v in there.items() if not k.startswith("tokens/")} | {"secrets.json": b""}), text != there["workspace.json"]
        assert count == 1 or not is_changed, f"step {steps}: changed without a copy"
        where = places_of_the_message(t.home)
        assert where, f"step {steps}: the message is gone"
        seen[" and ".join(where)] = seen.get(" and ".join(where), 0) + 1
        p = t.start()
        t.hello(p)
        ends(t, p)
        now = boards_in(t.home)
        lines = [l["text"] for letter in now["outbox"] for l in letter["lines"]]
        assert named(now) == names and lines == [TEXT] and places_of_the_message(t.home) == ["workspace.json"], f"after step {steps}: {lines}"
        assert now["outbox"][0]["givenUp"] and now["before"]["since"], f"after step {steps}"
    print(f"      killed before each of {steps - 1} changes. Where the unsent message was then: {seen}")
    assert steps > 20 and len(saved) > 1


def leaves(x, at=""):
    """Every value with its place, a list's things by their id."""
    if isinstance(x, dict):
        for k, v in x.items():
            yield from leaves(v, f"{at}.{k}")
    elif isinstance(x, list):
        for n, v in enumerate(x):
            yield from leaves(v, f"{at}.{v['id'] if isinstance(v, dict) and 'id' in v else n}")
    else:
        yield at, x


def work(t, boards):
    """What the user and the agents of a day do. The words that have to be there afterwards, and the card that may not."""
    board, card = boards["boards"][0], next(c for c in boards["cards"] if c["boardID"] == boards["boards"][0]["id"])
    column = board["columns"][-1]["id"]
    draft = lambda title, edits: {"title": title, "column": None, "local_only": True, "edits": edits}
    for n, command in enumerate([
        {"Board": {"0": {"Create": {"name": "Blood day ✅", "columns": [{"id": None, "name": "To Do", "role": "todo"}, {"id": None, "name": "Done", "role": "done"}], "edits": []}}}},
        {"Board": {"0": {"Edit": {"board": board["id"], "edits": [{"Name": {"0": "Renamed that day"}}, {"CaptainInstructions": {"0": "Water at noon."}}, {"PrLabels": {"0": ["beta", "ops"]}}]}}}},
        {"Board": {"0": {"AddSection": {"name": "New section"}}}},
        {"Board": {"0": {"EditColumn": {"board": board["id"], "column": column, "edit": {"Color": {"0": "#3366FF"}}}}}},
        {"Card": {"0": {"Add": {"board": board["id"], "cards": [draft("Added that day", [{"Notes": {"0": "Two\nlines 👩🏽‍💻"}}, {"Priority": {"0": 2}}, {"Labels": {"0": ["dry", "wet"]}}]), draft("Goes again", [])]}}}},
        {"Card": {"0": {"Edit": {"card": card["id"], "edits": [{"Title": {"0": "Retitled that day"}}, {"Notes": {"0": "New notes."}}]}}}},
        {"Card": {"0": {"Move": {"card": card["id"], "column": column, "before": None}}}},
        {"Card": {"0": {"SetHandsOff": {"card": card["id"], "on": True}}}},
        {"Inbox": {"0": {"Add": {"board": board["id"], "item": {"detail": "Which of the two?", "id": "ib-day", "kind": "decision", "summary": "Seeds or bulbs"}}}}},
        {"Mission": {"0": {"Propose": {"board": board["id"], "goal": "Dig the pond", "title": "Pond", "autonomy": None, "milestone": None}}}},
        {"App": {"0": {"Set": {"key": "app.perfTimings", "value": "true"}}}},
    ]):
        answer = t.act(f"day {n}", command)
        assert "Did" in answer, (command, answer)
    again = next(c["id"] for c in boards_in(t.home)["cards"] if c["title"] == "Goes again")
    assert "Did" in t.act("last", {"Card": {"0": {"Delete": {"card": again}}}})
    return {"Blood day ✅", "Renamed that day", "Water at noon.", "New section", "#3366FF", "Added that day", "Two\nlines 👩🏽‍💻", "Retitled that day", "New notes.", "Seeds or bulbs", "Dig the pond"}, again


def a_days_work(t):
    """The older store reads the boards and the settings after it and writes them again, and then this Clawban comes back."""
    there = with_a_message(t)
    lay_out(t.home, there)
    p = t.start()
    t.hello(p)
    words, gone = work(t, boards_in(t.home))
    ends(t, p)
    goes_back(t, writes=True)
    copy = t.top / "older"
    left, now = dict(leaves(boards_in(t.home))), dict(leaves(boards_in(copy)))
    # The outbox is this Clawban's own, and all that `goes_back` leaves out.
    lost = [at for at, value in left.items() if not at.startswith(".outbox") and (at not in now or now[at] != value)]
    assert not lost, lost
    assert words <= {v for v in now.values() if isinstance(v, str)} and gone not in {v for v in now.values() if isinstance(v, str)}
    older(t, "settings")
    was, now = (dict(leaves(json.loads((folder / "settings.json").read_text()))) for folder in (t.home, copy))
    assert was.items() <= now.items(), was.items() - now.items()
    print(f"      after the day the older store has all of {len(left)} values")
    # And here again, with what the older one wrote meanwhile: another copy first, and all is there.
    before = named(boards_in(copy))
    shutil.rmtree(t.home)
    shutil.copytree(copy, t.home)
    p = t.start()
    t.hello(p)
    ends(t, p)
    assert named(boards_in(t.home)) == before and len(list(t.home.glob("older-clawban-*"))) == 2
    assert (t.home / "secrets.json").read_bytes() == there["secrets.json"]


def what_only_ours_has(t):
    """Every value that only this Clawban writes, in a file that has them all: the older store keeps each or leaves it out as said above, and refuses none."""
    there = with_a_message(t)
    lay_out(t.home, there)
    p = t.start()
    t.hello(p)
    work(t, boards_in(t.home))
    ends(t, p)
    boards = boards_in(t.home)
    at, id = boards["before"]["since"], "11111111-2222-4333-8444-555555555555"
    board = next(b for b in boards["boards"] if b.get("inbox"))
    board["inbox"][0] |= {"resolvedAt": at, "resolution": "Bulbs", "resolvedBy": "captain", "resolvedOnOwn": True}
    mission = next(m for list in boards["missions"].values() for m in list)
    mission.setdefault("decisions", []).append({"number": 1, "question": "Deep?", "answer": "Yes", "answeredAt": at, "answeredBy": "captain"})
    mission["stages"] = [{"id": id, "title": "Dig", "brief": "Dig it", "continuedAt": at, "continuedBy": "user"}]
    boards["asked"] = [{"at": at, "board": board["id"], "card": boards["cards"][0]["id"], "seat": "Captain", "thread": "made-up-thread"}]
    boards["before"] |= {"cards": [boards["cards"][0]["id"]], "pulls": ["o/r#1"], "missions": [mission["id"]], "seats": ["made-up-thread"], "unsent": [boards["cards"][0]["id"]]}
    boards.setdefault("linearSync", {}).setdefault(board["id"], {})[f"new:{boards['cards'][0]['id']}:{id}"] = {"title": "2026-01-01T00:00:00Z", "description": "", "priority": 0}
    (t.home / "workspace.json").write_text(json.dumps(boards))
    p = t.start()
    t.hello(p)
    ends(t, p)
    # As this Clawban writes them, so that none of the names above is made up.
    was = boards_in(t.home)
    missing = {at for at, _ in leaves(boards)} - {at for at, _ in leaves(was)}
    assert not {at for at in missing if at.split(".")[-1] in LEFT_OUT}, missing
    # A start that isn't cut off takes this one out again by itself.
    was["taken"] = ["made-up-batch"]
    (t.home / "workspace.json").write_text(json.dumps(was))
    goes_back_with(t, was)
    print(f"      the older store keeps {len(OURS)} records of ours and leaves out {', '.join(sorted(LEFT_OUT))}")


def goes_back_with(t, was):
    copy = t.top / "older"
    shutil.rmtree(copy, ignore_errors=True)
    shutil.copytree(t.home, copy, ignore=lambda _, names: {"engine.sock"} & set(names))
    older(t, "grow", str(len(was["cards"]) + 1))
    before, now = dict(leaves(was)), dict(leaves(boards_in(copy)))
    lost = {at for at, value in before.items() if at not in now or now[at] != value}
    assert {at.split(".")[-1] for at in lost} == LEFT_OUT, lost


CASES = {
    "a first start that is killed before any of its changes: the older store has every board, and the next start goes on": every_step,
    "after a day's work the older store has every board, and so has this Clawban when it comes again": a_days_work,
    "of what only this Clawban writes the older store refuses nothing": what_only_ours_has,
}


def main():
    was_there = BUILD.exists()
    if "--built" not in sys.argv:
        for what in "trial", "rounds":
            subprocess.run(["nice", "blood", "--db", "build/db/build", "build", f"engine.{what}.main", "-o", f"build/engine-{what}"], cwd=ROOT, check=True, stdin=subprocess.DEVNULL)
    failed = 0
    try:
        if not OLDER.exists():
            lacks = "cargo" if not shutil.which("cargo") else "the older store's code" if not (ROOT.parent / "rust/crates/clawban-store").exists() else None
            if lacks:
                print(f"NOT RUN  the way back to the older Clawban: {lacks} isn't here")
                return
            env = {**os.environ, "CARGO_TARGET_DIR": str(BUILD)}
            subprocess.run(["nice", "cargo", "build", "--release", "--locked", "--quiet", "--manifest-path", CRATE], cwd=ROOT, env=env, check=True)
        with ThreadPoolExecutor() as pool:
            for name, done in [(name, pool.submit(run, case)) for name, case in CASES.items()]:
                why = done.exception()
                failed += why is not None
                print(f"FAIL  {name}: {why!r}" if why else f"ok    {name}")
    finally:
        if not was_there:
            shutil.rmtree(BUILD, ignore_errors=True)
    sys.exit(failed > 0)


if __name__ == "__main__":
    main()
